//! Plays the effects of a custom voice and receives changes from the interface.
//! The audio thread never waits, allocates or frees memory here.
mod effects;
mod parts;
mod speaker;
use crate::voice::{Block, Kind, Unit, Voice, MAX_PARAMS};
use effects::Effect;
use std::sync::{
    atomic::{AtomicBool, Ordering::*},
    Mutex,
};
/// Samples between two steps of a control that moves.
const STEP: usize = 16;
/// Seconds to fade an effect, or to change to another chain.
const FADE: f32 = 0.02;

/// What the interface wants to hear.
#[derive(Clone, PartialEq)]
pub struct Patch {
    /// Another voice starts fresh, even with the same effects.
    voice: u32,
    blocks: Vec<Block>,
    gain: f32,
}
impl Patch {
    pub fn new(voice: &Voice) -> Self {
        Self {
            voice: voice.id,
            blocks: voice.blocks(),
            gain: voice.gain,
        }
    }
    /// Only values differ, so the running effects can go on.
    fn same_effects(&self, other: &Self) -> bool {
        self.voice == other.voice
            && self.blocks.len() == other.blocks.len()
            && self.blocks.iter().zip(&other.blocks).all(|(a, b)| a.kind == b.kind)
    }
}
struct Slot {
    kind: Kind,
    effect: Box<dyn Effect>,
    aim: [f32; MAX_PARAMS],
    now: [f32; MAX_PARAMS],
    moving: bool,
    on: bool,
    /// 0 leaves the sound alone.
    wet: f32,
}
impl Slot {
    fn new(block: &Block, rate: f32) -> Self {
        let mut aim = [0.; MAX_PARAMS];
        aim[..block.values.len()].copy_from_slice(&block.values);
        let mut effect = effects::make(block.kind, rate);
        effect.set(&aim);
        effect.clear();
        Self {
            kind: block.kind,
            effect,
            aim,
            now: aim,
            moving: false,
            on: block.on,
            wet: if block.on { 1. } else { 0. },
        }
    }
    fn glide(&mut self) {
        if !self.moving {
            return;
        }
        self.moving = false;
        for ((now, aim), p) in self.now.iter_mut().zip(self.aim).zip(self.kind.params()) {
            let left = aim - *now;
            // Choices have nothing in between.
            if matches!(p.unit, Unit::Pick(_)) || left.abs() <= (p.max - p.min) * 1e-4 {
                *now = aim;
            } else {
                *now += left * 0.05;
                self.moving = true;
            }
        }
        self.effect.set(&self.now);
    }
}
pub struct Rack {
    slots: Vec<Slot>,
    gain: f32,
    aim: f32,
    count: usize,
    fade: f32,
    peak: f32,
    calm: f32,
}
impl Rack {
    pub fn new(patch: &Patch, rate: f32) -> Self {
        Self {
            slots: patch.blocks.iter().map(|b| Slot::new(b, rate)).collect(),
            gain: parts::gain(patch.gain),
            aim: parts::gain(patch.gain),
            count: 0,
            fade: 1. / (FADE * rate),
            peak: 0.,
            calm: (-1. / (0.08 * rate)).exp(),
        }
    }
    fn follow(&mut self, patch: &Patch) {
        self.aim = parts::gain(patch.gain);
        for (slot, block) in self.slots.iter_mut().zip(&patch.blocks) {
            slot.aim[..block.values.len()].copy_from_slice(&block.values);
            slot.moving = true;
            if block.on && !slot.on && slot.wet == 0. {
                slot.effect.clear();
            }
            slot.on = block.on;
        }
    }
    pub fn tick(&mut self, x: f32) -> f32 {
        if self.count == 0 {
            self.count = STEP;
            self.slots.iter_mut().for_each(Slot::glide);
        }
        self.count -= 1;
        self.gain += (self.aim - self.gain) * 0.004;
        let mut y = x;
        for s in &mut self.slots {
            if s.wet == 0. && !s.on {
                continue;
            }
            let wet = s.effect.tick(y);
            s.wet = if s.on {
                (s.wet + self.fade).min(1.)
            } else {
                (s.wet - self.fade).max(0.)
            };
            y = if wet.is_finite() {
                y + (wet - y) * s.wet
            } else {
                // Starts over instead of staying silent forever.
                s.effect.clear();
                0.
            };
        }
        y *= self.gain;
        // Anything that fits passes unchanged.
        self.peak = y.abs().max(self.peak * self.calm);
        if self.peak > 0.98 {
            y *= 0.98 / self.peak;
        }
        y
    }
}
/// The place where interface and audio thread meet.
#[derive(Default)]
pub struct Link {
    news: AtomicBool,
    mail: Mutex<Mail>,
}
#[derive(Default)]
struct Mail {
    /// Of the running voice chain. 0 until the microphone starts.
    rate: f32,
    patch: Option<Patch>,
    fresh: Option<Box<Rack>>,
    /// Waits here so that the interface frees its memory.
    spent: Option<Box<Rack>>,
}
impl Link {
    fn open(&self) -> std::sync::MutexGuard<'_, Mail> {
        self.mail.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// For the interface. None while a built-in effect is chosen.
    pub fn send(&self, patch: Option<Patch>) {
        let mut mail = self.open();
        if mail.patch == patch {
            return;
        }
        mail.spent = None;
        let keep = match (&mail.patch, &patch) {
            (Some(a), Some(b)) => a.same_effects(b),
            _ => false,
        };
        if !keep {
            let rate = mail.rate;
            mail.fresh = patch
                .as_ref()
                .filter(|_| rate > 0.)
                .map(|p| Box::new(Rack::new(p, rate)));
        }
        mail.patch = patch;
        self.news.store(true, Release);
    }
    /// For a microphone that starts with this rate.
    pub fn player(&self, rate: f32) -> Player {
        let mut mail = self.open();
        mail.rate = rate;
        mail.fresh = None;
        mail.spent = None;
        Player {
            rack: mail.patch.as_ref().map(|p| Box::new(Rack::new(p, rate))),
            old: None,
            fade: 0.,
            step: 1. / (FADE * rate),
        }
    }
}
/// The side of the audio thread.
pub struct Player {
    rack: Option<Box<Rack>>,
    /// Fades out and then waits to be freed.
    old: Option<Box<Rack>>,
    fade: f32,
    step: f32,
}
impl Player {
    fn listen(&mut self, link: &Link) {
        // Busy means that the next sample tries again.
        let Ok(mut mail) = link.mail.try_lock() else {
            return;
        };
        if self.fade == 0. && self.old.is_some() {
            if mail.spent.is_some() {
                return;
            }
            mail.spent = self.old.take();
        }
        if mail.fresh.is_some() {
            if self.old.is_some() {
                return;
            }
            self.old = self.rack.take();
            self.rack = mail.fresh.take();
            self.fade = 1.;
        }
        if let (Some(rack), Some(patch)) = (&mut self.rack, &mail.patch) {
            rack.follow(patch);
        }
        link.news.store(false, Relaxed);
    }
    pub fn tick(&mut self, x: f32, link: &Link) -> f32 {
        if link.news.load(Acquire) {
            self.listen(link);
        }
        let Some(rack) = &mut self.rack else { return x };
        let y = rack.tick(x);
        if self.fade == 0. {
            return y;
        }
        let before = self.old.as_mut().map_or(x, |r| r.tick(x));
        self.fade = (self.fade - self.step).max(0.);
        if self.fade == 0. {
            // Gives the old effects back.
            link.news.store(true, Relaxed);
        }
        y + (before - y) * self.fade
    }
}
/// Milliseconds that the effects add on the way to the output.
pub fn delay(blocks: &[Block]) -> f32 {
    let each = |b: &Block| match b.kind {
        Kind::Denoise => 20.,
        Kind::Pitch | Kind::Harmony => speaker::DELAY * 1000.,
        _ => 0.,
    };
    blocks.iter().filter(|b| b.on).map(each).sum()
}
pub enum Curve {
    /// Loudness of every frequency between 30 Hz and 18 kHz. 1 is 24 dB louder.
    Tone,
    /// Output for every input, both from silence to full level.
    Level,
}
/// Lowest and highest frequency that is drawn.
pub const RANGE: [f32; 2] = [30., 18000.];
/// A picture of what an effect does, or None when it moves all the time.
pub fn curve(block: &Block, points: usize) -> Option<(Curve, Vec<f32>)> {
    const RATE: f32 = 48000.;
    let v = &block.values;
    let places = (0..points).map(|i| i as f32 / (points - 1) as f32);
    let hz = |t: f32| RANGE[0] * (RANGE[1] / RANGE[0]).powf(t);
    let tone = |f: &dyn Fn(f32) -> f32| {
        let all = places.clone().map(|t| (parts::db(f(hz(t))) / 24.).clamp(-1., 1.));
        Some((Curve::Tone, all.collect()))
    };
    let level = |f: &dyn Fn(f32) -> f32| {
        // From -72 to 0 dB in both directions.
        let all = places.clone().map(|t| (f(t * 72. - 72.) / 72. + 1.).clamp(0., 1.));
        Some((Curve::Level, all.collect()))
    };
    match block.kind {
        Kind::Equalizer => {
            let bands = effects::bands(RATE, v);
            tone(&|hz| bands.iter().map(|f| f.level(RATE, hz)).product())
        }
        Kind::Filter => {
            use crate::filter::{Filter, Shape::*};
            let shape = [LowPass, HighPass, BandPass, Notch][v[0] as usize];
            let first = Filter::new(RATE, v[1], effects::sharpness(v[2]), shape);
            let second = Filter::new(RATE, v[1], 0.707, shape);
            tone(&|hz| {
                let y = first.level(RATE, hz);
                let y = if v[3] > 0.5 { y * second.level(RATE, hz) } else { y };
                1. + (y - 1.) * v[8] / 100.
            })
        }
        Kind::Gate => level(&|x| if x < v[0] { x - v[4] } else { x }),
        Kind::Compressor => level(&|x| x + effects::squeeze(x, v[0], v[1], v[2]) + v[5]),
        Kind::Distortion => {
            let all = places.map(|t| {
                let x = t * parts::gain(v[1]);
                effects::bend(x, v[0] as usize).abs().min(1.)
            });
            Some((Curve::Level, all.collect()))
        }
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::{Simple, PRESETS};
    use std::f32::consts::TAU;
    /// Harmonics of 130 Hz with a syllable rhythm.
    fn talk(rate: f32, seconds: f32) -> Vec<f32> {
        (0..(rate * seconds) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                let sum: f32 = (1..20).map(|h| (TAU * 130. * h as f32 * t).sin() / h as f32).sum();
                sum * 0.2 * (TAU * 4. * t).sin().max(0.)
            })
            .collect()
    }
    fn patch(blocks: Vec<Block>) -> Patch {
        Patch {
            voice: 1,
            blocks,
            gain: 0.,
        }
    }
    fn power(v: &[f32]) -> f32 {
        v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32
    }
    #[test]
    fn every_effect_is_usable_and_ends() {
        std::thread::scope(|s| {
            for kind in Kind::ALL {
                s.spawn(move || {
                    for rate in [44100., 48000.] {
                        let mut r = Rack::new(&patch(vec![Block::new(kind)]), rate);
                        let input = talk(rate, 1.5);
                        let out: Vec<_> = input.iter().map(|x| r.tick(*x)).collect();
                        let db = 10. * (power(&out) / power(&input)).log10();
                        assert!((-9. ..7.).contains(&db), "{kind:?} {rate}: {db:.1} dB");
                        let rest: Vec<_> = (0..rate as usize * 5).map(|_| r.tick(0.)).collect();
                        let tail = power(&rest[rate as usize * 4..]).sqrt();
                        assert!(tail < 1e-3, "{kind:?} {rate}: {tail}");
                    }
                });
            }
        });
    }
    #[test]
    fn extreme_controls_stay_in_range() {
        std::thread::scope(|s| {
            for kind in Kind::ALL {
                s.spawn(move || {
                    let params = kind.params();
                    let mut seed = parts::Random::new(kind as u32 + 1);
                    let input = talk(48000., 0.25);
                    for round in 0..24 {
                        let mut b = Block::new(kind);
                        for (v, p) in b.values.iter_mut().zip(params) {
                            *v = match round {
                                0 => p.min,
                                1 => p.max,
                                _ if seed.both() > 0. => p.max,
                                _ if seed.both() > 0. => p.min,
                                _ => p.at(seed.one()),
                            };
                        }
                        let mut r = Rack::new(&patch(vec![Block::new(kind)]), 48000.);
                        r.follow(&patch(vec![b.clone()]));
                        for x in &input {
                            let y = r.tick(x * 2.);
                            assert!(y.is_finite() && y.abs() <= 0.981, "{b:?} {y}");
                        }
                        for s in &mut r.slots {
                            let y = s.effect.tick(0.);
                            assert!(y.is_finite() && y.abs() < 60., "{b:?} grows to {y}");
                        }
                    }
                });
            }
        });
    }
    #[test]
    fn presets_sound_different_and_even() {
        let input = talk(48000., 1.5);
        let mut all: Vec<Vec<f32>> = vec![];
        for ((name, _), _, macros) in PRESETS {
            let mut v = Voice::new("A".into(), 1);
            v.simple = Simple {
                macros,
                clean: false,
            };
            let mut r = Rack::new(&Patch::new(&v), 48000.);
            let out: Vec<_> = input.iter().map(|x| r.tick(*x)).collect();
            let db = 10. * (power(&out) / power(&input)).log10();
            assert!((-7. ..6.).contains(&db), "{name}: {db:.1} dB");
            for other in &all {
                let gap: Vec<_> = out.iter().zip(other).map(|(a, b)| a - b).collect();
                assert!(power(&gap) > power(&input) * 0.05, "{name} repeats another voice");
            }
            all.push(out);
        }
        assert_eq!(all[0], input, "neutral has to pass the voice unchanged");
    }
    #[test]
    fn simple_and_advanced_sound_the_same() {
        let input = talk(48000., 0.5);
        let mut v = Voice::new("A".into(), 1);
        v.simple.macros = PRESETS[3].2;
        let play = |v: &Voice| {
            let mut r = Rack::new(&Patch::new(v), 48000.);
            input.iter().map(|x| r.tick(*x)).collect::<Vec<_>>()
        };
        let before = play(&v);
        v.go_advanced();
        assert_eq!(play(&v), before);
    }
    /// A switch may not be louder than the steepest step of the sound itself.
    fn steepest(v: &[f32]) -> f32 {
        v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max)
    }
    #[test]
    fn changes_reach_the_running_voice_without_clicks() {
        let link = Link::default();
        let mut v = Voice::new("A".into(), 1);
        v.advanced = true;
        v.chain = vec![Block::new(Kind::Tremolo)];
        v.chain[0].values[1] = 0.;
        link.send(Some(Patch::new(&v)));
        let mut p = link.player(48000.);
        let mut i = 0;
        let mut run = |p: &mut Player, n: usize| -> Vec<f32> {
            (0..n)
                .map(|_| {
                    i += 1;
                    p.tick((TAU * 200. * i as f32 / 48000.).sin() * 0.5, &link)
                })
                .collect()
        };
        let plain = steepest(&run(&mut p, 4800));
        // Values.
        v.gain = -12.;
        link.send(Some(Patch::new(&v)));
        let quiet = run(&mut p, 9600);
        assert!(steepest(&quiet) < plain * 1.2);
        assert!((power(&quiet[4800..]).sqrt() - 0.5 * 0.7071 * 0.2512).abs() < 0.005);
        v.gain = 0.;
        // Effects that come, go and turn off.
        for step in 0..4 {
            match step {
                0 => v.chain.push(Block::new(Kind::Equalizer)),
                1 => v.chain[1].on = false,
                2 => v.chain[1].on = true,
                _ => v.chain.clear(),
            }
            link.send(Some(Patch::new(&v)));
            let out = run(&mut p, 4800);
            assert!(steepest(&out) < plain * 1.2, "{step}: {}", steepest(&out));
        }
        assert_eq!(p.rack.as_ref().unwrap().slots.len(), 0);
        assert!(p.old.is_none() && link.open().spent.is_some(), "freed by the interface");
        // Many changes at once end with the last one.
        for n in 0..5 {
            v.chain = vec![Block::new(Kind::Gate); n + 1];
            link.send(Some(Patch::new(&v)));
            run(&mut p, 100);
        }
        link.send(Some(Patch::new(&v)));
        run(&mut p, 9600);
        link.open().spent = None;
        run(&mut p, 9600);
        assert_eq!(p.rack.as_ref().unwrap().slots.len(), 5);
    }
    #[test]
    fn built_in_effects_need_no_rack() {
        let link = Link::default();
        link.send(None);
        let mut p = link.player(48000.);
        assert_eq!(p.tick(0.3, &link), 0.3);
        link.send(Some(Patch::new(&Voice::new("A".into(), 1))));
        for _ in 0..4800 {
            p.tick(0.3, &link);
        }
        assert!(p.rack.is_some());
        assert!((p.tick(0.3, &link) - 0.3).abs() < 1e-5);
    }
    #[test]
    fn curves_match_the_controls() {
        let mut b = Block::new(Kind::Equalizer);
        b.values[7] = 12.;
        let (_, points) = curve(&b, 101).unwrap();
        assert!((points.iter().cloned().fold(0., f32::max) - 0.5).abs() < 0.02);
        let (_, points) = curve(&Block::new(Kind::Gate), 73).unwrap();
        assert!(points[10] == 0. && (points[60] - 60. / 72.).abs() < 1e-3);
        for kind in Kind::ALL {
            if let Some((_, points)) = curve(&Block::new(kind), 50) {
                assert!(points.len() == 50 && points.iter().all(|p| p.is_finite()));
            }
        }
    }
    #[test]
    fn delay_counts_active_effects() {
        let mut blocks = vec![Block::new(Kind::Denoise), Block::new(Kind::Pitch)];
        assert_eq!(delay(&blocks), 44.);
        blocks[0].on = false;
        assert_eq!(delay(&blocks), 24.);
    }
}
