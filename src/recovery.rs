//! Brings the voice back after a device disappears and returns.
//! It waits for the very same devices. Moving on its own could send a voice
//! into loudspeakers or open a microphone that nobody chose.
use crate::devices::same_stereo_line;
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        mpsc::{channel, Receiver, TryRecvError},
        Arc,
    },
    time::{Duration, Instant},
};
type Names = (Vec<String>, Vec<String>);
/// Seconds between attempts. The last one repeats.
const WAITS: [u64; 5] = [1, 2, 4, 8, 15];
/// Checks without any audio before a device counts as gone, about 1.2 seconds.
const STILL: u8 = 4;
/// A device that fails again this soon continues with the longer waits.
const CALM: Duration = Duration::from_secs(30);

/// Notices a device that stopped asking for audio without reporting an error.
#[derive(Default)]
pub struct Beat {
    pub count: Arc<AtomicUsize>,
    last: usize,
    still: u8,
}
impl Beat {
    /// Call at a steady pace. Slow devices get all the time they need to start.
    pub fn stopped(&mut self) -> bool {
        let now = self.count.load(Relaxed);
        if now != self.last || now == 0 {
            self.last = now;
            self.still = 0;
        } else {
            self.still = self.still.saturating_add(1);
        }
        self.still >= STILL
    }
}
/// The devices in use when something disappeared, by their real names.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub input: String,
    pub main: String,
    pub monitor: Option<String>,
}
#[derive(Debug, PartialEq)]
pub enum Step {
    Wait,
    Start { monitor: bool },
}
impl Route {
    /// `live` means that the voice still runs and only the monitor is missing.
    pub fn step(&self, inputs: &[String], outputs: &[String], live: bool) -> Step {
        let output = |name: &str| outputs.iter().any(|n| n == name || same_stereo_line(name, n));
        let monitor = self.monitor.as_deref().is_some_and(output);
        if inputs.contains(&self.input) && output(&self.main) && (monitor || !live) {
            Step::Start { monitor }
        } else {
            Step::Wait
        }
    }
}
pub struct Retry {
    pub route: Route,
    tries: usize,
    due: Instant,
    search: Option<Receiver<Names>>,
}
impl Retry {
    /// `before` is the time and the number of tries of the last recovery.
    pub fn new(route: Route, now: Instant, before: Option<(Instant, usize)>) -> Self {
        let tries = before
            .filter(|(at, _)| now.saturating_duration_since(*at) < CALM)
            .map_or(0, |(_, tries)| tries);
        let mut retry = Self {
            route,
            tries,
            due: now,
            search: None,
        };
        retry.again(now);
        retry
    }
    pub fn tries(&self) -> usize {
        self.tries
    }
    fn again(&mut self, now: Instant) {
        self.due = now + Duration::from_secs(WAITS[self.tries.min(WAITS.len() - 1)]);
        self.tries += 1;
    }
    /// Lists the devices away from the window, because drivers can be slow.
    pub fn poll(&mut self, now: Instant, list: fn() -> Names) -> Option<Names> {
        if let Some(search) = &self.search {
            let found = match search.try_recv() {
                Err(TryRecvError::Empty) => return None,
                found => found.ok(),
            };
            self.search = None;
            self.again(now);
            return found;
        }
        if now >= self.due {
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(list()));
            self.search = Some(rx);
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const CABLE: &str = "CABLE Input (VB-Audio Virtual Cable)";
    fn names(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }
    fn route() -> Route {
        Route {
            input: "USB Mic".into(),
            main: CABLE.into(),
            monitor: Some("Headphones".into()),
        }
    }
    #[test]
    fn waits_for_the_same_microphone_and_cable() {
        let r = route();
        let all = names(&[CABLE, "Headphones", "Speakers"]);
        assert_eq!(r.step(&names(&["Webcam"]), &all, false), Step::Wait);
        let speakers = names(&["Headphones", "Speakers"]);
        assert_eq!(r.step(&names(&["USB Mic"]), &speakers, false), Step::Wait);
        let found = r.step(&names(&["Webcam", "USB Mic"]), &all, false);
        assert_eq!(found, Step::Start { monitor: true });
    }
    #[test]
    fn a_missing_monitor_never_holds_the_voice_back() {
        let r = route();
        let mic = names(&["USB Mic"]);
        let bare = names(&[CABLE, "Speakers"]);
        assert_eq!(r.step(&mic, &bare, false), Step::Start { monitor: false });
        assert_eq!(r.step(&mic, &bare, true), Step::Wait);
        let all = names(&[CABLE, "Headphones"]);
        assert_eq!(r.step(&mic, &all, true), Step::Start { monitor: true });
    }
    #[test]
    fn a_renamed_cable_is_the_same_cable() {
        let line = names(&["Line VoiceRust (VB-Audio Virtual Cable)"]);
        let found = route().step(&names(&["USB Mic"]), &line, false);
        assert_eq!(found, Step::Start { monitor: false });
    }
    #[test]
    fn attempts_slow_down() {
        let mut now = Instant::now();
        let mut retry = Retry::new(route(), now, None);
        for wait in [1, 2, 4, 8, 15, 15, 15] {
            now += Duration::from_millis(wait * 1000 - 1);
            assert!(retry.poll(now, Default::default).is_none() && retry.search.is_none());
            now += Duration::from_millis(1);
            assert!(retry.poll(now, Default::default).is_none() && retry.search.is_some());
            let found = (0..500).find_map(|_| {
                std::thread::sleep(Duration::from_millis(2));
                retry.poll(now, Default::default)
            });
            assert!(found.is_some());
        }
    }
    #[test]
    fn a_device_that_keeps_failing_is_not_restarted_every_second() {
        let start = Instant::now();
        let soon = start + Duration::from_secs(5);
        let retry = Retry::new(route(), soon, Some((start, 3)));
        assert_eq!(retry.due, soon + Duration::from_secs(8));
        let later = start + Duration::from_secs(60);
        let retry = Retry::new(route(), later, Some((start, 3)));
        assert_eq!(retry.due, later + Duration::from_secs(1));
    }
    #[test]
    fn beat_only_reports_a_device_that_ran_before() {
        let mut beat = Beat::default();
        assert!((0..50).all(|_| !beat.stopped()), "still starting");
        for _ in 0..10 {
            beat.count.fetch_add(1, Relaxed);
            assert!(!beat.stopped());
        }
        assert_eq!((0..4).map(|_| beat.stopped()).collect::<Vec<_>>(), [false, false, false, true]);
    }
}
