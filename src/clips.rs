//! Keeps the clips of the current profile decoded in memory, so playing one
//! never waits for a slow disk. Everything else still plays from its file.
use rodio::{Decoder, Source};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::{Duration, SystemTime},
};
const BUDGET: usize = 64 * 1024 * 1024;
/// Longer clips play from their file.
const SECONDS: usize = 60;
/// Changes when the file is replaced or edited.
type Stamp = (Option<SystemTime>, u64);
type Loaded = (PathBuf, Stamp, Option<Clip>);

/// A decoded clip. Copies share the same samples.
#[derive(Clone)]
pub struct Clip {
    data: Arc<[i16]>,
    channels: u16,
    rate: u32,
    at: usize,
}
impl Clip {
    fn decode(path: &Path) -> Option<Self> {
        let source = Decoder::new(BufReader::new(File::open(path).ok()?)).ok()?;
        let (channels, rate) = (source.channels(), source.sample_rate());
        let limit = (SECONDS * rate as usize * channels as usize).min(BUDGET / 2);
        if source.total_duration().is_some_and(|d| d.as_secs() >= SECONDS as u64) {
            return None;
        }
        let mut data: Vec<i16> = source.take(limit + 1).collect();
        // A file cut off in the middle must not swap left and right.
        data.truncate(data.len() / channels.max(1) as usize * channels as usize);
        (!data.is_empty() && data.len() <= limit).then(|| Self {
            data: data.into(),
            channels,
            rate,
            at: 0,
        })
    }
    fn bytes(&self) -> usize {
        self.data.len() * 2
    }
}
impl Iterator for Clip {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        let x = *self.data.get(self.at)?;
        self.at += 1;
        Some(x)
    }
}
impl Source for Clip {
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
}
fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok(), m.len()))
}
/// Reading a file that only exists online would download it without being asked.
#[cfg(windows)]
fn local(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    std::fs::metadata(path).is_ok_and(|m| {
        m.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) == 0
    })
}
#[cfg(not(windows))]
fn local(_: &Path) -> bool {
    true
}
struct Entry {
    stamp: Stamp,
    /// None for a clip that has to play from its file.
    clip: Option<Clip>,
    used: u64,
}
pub struct Clips {
    budget: usize,
    wanted: Vec<Option<PathBuf>>,
    all: HashMap<PathBuf, Entry>,
    waiting: HashSet<PathBuf>,
    clock: u64,
    jobs: Option<Sender<PathBuf>>,
    done: Option<Receiver<Loaded>>,
}
impl Default for Clips {
    fn default() -> Self {
        Self {
            budget: BUDGET,
            wanted: vec![],
            all: HashMap::new(),
            waiting: HashSet::new(),
            clock: 0,
            jobs: None,
            done: None,
        }
    }
}
impl Clips {
    fn load(&mut self, path: &Path) {
        if self.waiting.contains(path) {
            return;
        }
        let jobs = self.jobs.get_or_insert_with(|| {
            let (jobs, list) = channel::<PathBuf>();
            let (tx, done) = channel();
            std::thread::spawn(move || {
                for path in list {
                    let Some(stamp) = stamp(&path).filter(|_| local(&path)) else {
                        if tx.send((path, (None, 0), None)).is_err() {
                            return;
                        }
                        continue;
                    };
                    // A broken file may not take the other clips down with it.
                    let clip = std::panic::catch_unwind(|| Clip::decode(&path)).ok().flatten();
                    if tx.send((path, stamp, clip)).is_err() {
                        return;
                    }
                }
            });
            self.done = Some(done);
            jobs
        });
        if jobs.send(path.to_owned()).is_ok() {
            self.waiting.insert(path.to_owned());
        }
    }
    /// Loads the clips of these slots in the background. Call regularly.
    pub fn keep(&mut self, slots: &[Option<PathBuf>]) {
        if self.wanted != slots {
            self.wanted = slots.to_vec();
            for path in slots.iter().flatten() {
                if !self.all.contains_key(path) {
                    self.load(path)
                }
            }
        }
        while let Some((path, stamp, clip)) = self.done.as_ref().and_then(|d| d.try_recv().ok()) {
            self.waiting.remove(&path);
            self.insert(path, stamp, clip);
        }
    }
    fn wants(&self, path: &Path) -> bool {
        self.wanted.iter().flatten().any(|p| p == path)
    }
    /// Makes room with the clips of other profiles, the longest unused first. The
    /// current profile keeps what it has, otherwise its clips would push each
    /// other out.
    fn insert(&mut self, path: PathBuf, stamp: Stamp, clip: Option<Clip>) {
        self.all.remove(&path);
        let size = |e: &Entry| e.clip.as_ref().map_or(0, Clip::bytes);
        let mut total: usize = self.all.values().map(size).sum();
        total += clip.as_ref().map_or(0, Clip::bytes);
        while total > self.budget {
            let old = self.all.iter().filter(|(p, e)| size(e) > 0 && !self.wants(p));
            let Some(old) = old.min_by_key(|(_, e)| e.used).map(|(p, _)| p.clone()) else {
                return;
            };
            total -= self.all.remove(&old).as_ref().map_or(0, size);
        }
        self.clock += 1;
        let used = self.clock;
        self.all.insert(path, Entry { stamp, clip, used });
    }
    /// The decoded clip, or None while it has to play from its file.
    pub fn get(&mut self, path: &Path) -> Option<Clip> {
        let entry = self.all.get_mut(path)?;
        if stamp(path) != Some(entry.stamp) {
            self.all.remove(path);
            self.load(path);
            return None;
        }
        self.clock += 1;
        entry.used = self.clock;
        entry.clip.clone()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("voicerust-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        /// Writes a stereo clip whose sides differ.
        fn clip(&self, name: &str, frames: u32) -> PathBuf {
            let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x40\x1f\0\0\0\x7d\0\0\x04\0\x10\0data".to_vec();
            wav[4..8].copy_from_slice(&(36 + frames * 4).to_le_bytes());
            wav.extend((frames * 4).to_le_bytes());
            for i in 0..frames {
                wav.extend(((i % 100) as i16).to_le_bytes());
                wav.extend((-((i % 100) as i16)).to_le_bytes());
            }
            let path = self.0.join(name);
            std::fs::write(&path, wav).unwrap();
            path
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn settle(clips: &mut Clips, slots: &[Option<PathBuf>]) {
        clips.keep(slots);
        for _ in 0..2000 {
            if clips.waiting.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
            clips.keep(slots);
        }
        panic!("clips did not load");
    }
    #[test]
    fn a_cached_clip_sounds_like_its_file() {
        let dir = Folder::new("same");
        let path = dir.clip("a.wav", 800);
        let mut clips = Clips::default();
        assert!(clips.get(&path).is_none());
        settle(&mut clips, &[None, Some(path.clone())]);
        let file = Decoder::new(BufReader::new(File::open(&path).unwrap())).unwrap();
        let clip = clips.get(&path).unwrap();
        assert_eq!((clip.channels(), clip.sample_rate()), (2, 8000));
        assert_eq!(clip.collect::<Vec<_>>(), file.collect::<Vec<_>>());
        assert_eq!(clips.get(&path).unwrap().count(), 1600, "starts over every time");
    }
    #[test]
    fn a_changed_file_is_loaded_again() {
        let dir = Folder::new("changed");
        let path = dir.clip("a.wav", 100);
        let slots = [Some(path.clone())];
        let mut clips = Clips::default();
        settle(&mut clips, &slots);
        assert_eq!(clips.get(&path).unwrap().count(), 200);
        dir.clip("a.wav", 300);
        assert!(clips.get(&path).is_none(), "the old sound must not play");
        settle(&mut clips, &slots);
        assert_eq!(clips.get(&path).unwrap().count(), 600);
        std::fs::remove_file(&path).unwrap();
        assert!(clips.get(&path).is_none());
    }
    #[test]
    fn broken_and_long_clips_stay_on_disk() {
        let dir = Folder::new("long");
        let long = dir.clip("long.wav", 8000 * 61);
        let fits = dir.clip("fits.wav", 8000 * 59);
        let broken = dir.0.join("broken.mp3");
        std::fs::write(&broken, [0xff; 3000]).unwrap();
        let gone = dir.0.join("gone.wav");
        let slots = [&broken, &gone, &long, &fits].map(|p| Some(p.clone()));
        let mut clips = Clips::default();
        settle(&mut clips, &slots);
        for path in [&broken, &gone, &long] {
            assert!(clips.get(path).is_none(), "{path:?}");
        }
        assert!(clips.get(&fits).is_some());
    }
    #[test]
    fn the_budget_drops_other_profiles_first() {
        let dir = Folder::new("budget");
        // 4000 bytes each.
        let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(|n| dir.clip(n, 1000));
        let has = |clips: &Clips, p: &PathBuf| clips.all.get(p).is_some_and(|e| e.clip.is_some());
        let mut clips = Clips {
            budget: 12_000,
            ..Default::default()
        };
        settle(&mut clips, &[Some(a.clone()), Some(b.clone())]);
        clips.get(&a).unwrap();
        settle(&mut clips, &[Some(c.clone()), Some(d.clone())]);
        assert!(has(&clips, &a) && !has(&clips, &b), "b was unused for longer");
        assert!(has(&clips, &c) && has(&clips, &d));
        let all = [&a, &c, &d, &e].map(|p| Some(p.clone()));
        settle(&mut clips, &all);
        assert!(has(&clips, &a) && has(&clips, &c) && has(&clips, &d));
        assert!(!has(&clips, &e), "one that does not fit plays from its file");
        let total: usize = clips.all.values().filter_map(|e| e.clip.as_ref()).map(Clip::bytes).sum();
        assert_eq!(total, 12_000);
    }
}
