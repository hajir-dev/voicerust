use crate::clean::Clean;
use crate::vocoder::{Reverb, Vocoder};
use std::f32::consts::TAU;
pub const DISTORTION: usize = 6;
pub const CLEAN: usize = 14;
/// Stands for the chosen custom voice, which has its own player.
pub const CUSTOM: usize = NAMES.len();
/// An effect that is no longer offered. Its place stays, because settings and the
/// pictures of custom voices count by position.
pub const RETIRED: usize = 12;
// Settings store effects by position, so new ones go at the end.
pub const NAMES: [&str; 15] = [
    "Natural",
    "Robot",
    "Radio",
    "Echo",
    "Bass",
    "Helium",
    "Distortion",
    "Monster",
    "Chipmunk",
    "Underwater",
    "Cave",
    "Alien",
    "",
    "Cyborg",
    "Clean",
];
pub fn defaults(i: usize) -> [usize; 4] {
    // Drive, Volume, Intelligible, Mix.
    if i == DISTORTION {
        [100, 100, 55, 100]
    } else if i == CLEAN {
        // Noise, Leveling, Clarity, Mix.
        [100, 85, 50, 100]
    } else {
        [50, 50, 50, 100]
    }
}
pub struct Fx {
    bands: [f32; 2],
    buf: Vec<f32>,
    pos: usize,
    rate: f32,
    phase: f32,
    slow: f32,
    noise: u32,
    reverb: Reverb,
    vocoder: Vocoder,
    clean: Clean,
    lo: f32,
    hi: f32,
    last: usize,
    age: usize,
}
impl Fx {
    pub fn new(rate: u32) -> Self {
        Self {
            bands: [0.; 2],
            buf: vec![0.; rate as usize / 3],
            pos: 0,
            rate: rate as f32,
            phase: 0.,
            slow: 0.,
            noise: 0x9e37_79b9,
            reverb: Reverb::new(rate as f32),
            vocoder: Vocoder::new(rate as f32),
            clean: Clean::new(rate as f32),
            lo: 0.,
            hi: 0.,
            last: 0,
            age: 0,
        }
    }
    fn delay(&self, d: usize) -> f32 {
        if d > self.age {
            return 0.;
        }
        self.buf[(self.pos + self.buf.len() - d) % self.buf.len()]
    }
    fn tap(&self, d: f32) -> f32 {
        let i = d as usize;
        self.delay(i) + (self.delay(i + 1) - self.delay(i)) * d.fract()
    }
    fn pitch(&self, t: f32) -> f32 {
        self.tap(2. + t * self.rate * 0.045)
    }
    fn shift(&mut self, speed: f32) -> f32 {
        self.phase = (self.phase + (1. - speed) / (self.rate * 0.045)).rem_euclid(1.);
        let a = self.phase;
        let b = (a + 0.5).fract();
        let w = 1. - (2. * a - 1.).abs();
        self.pitch(a) * w + self.pitch(b) * (1. - w)
    }
    /// Delay that swings around `centre` milliseconds and bends the pitch.
    fn wobble(&mut self, hz: f32, centre: f32, depth: f32) -> f32 {
        self.slow = (self.slow + hz / self.rate).fract();
        self.tap((centre + depth * (self.slow * TAU).sin()) * self.rate / 1000.)
    }
    fn hiss(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2. - 1.
    }
    pub fn process(&mut self, x: f32, id: usize, [low, mid, high, mix]: [usize; 4]) -> f32 {
        if id == DISTORTION {
            // Our own soft clipper.
            if self.last != id {
                self.bands = [0.; 2];
                self.last = id;
                self.age = 0;
            }
            let gain = 1. + 15. * (low as f32 / 100.).powi(2);
            let clipped = (x * gain).tanh();
            self.bands[0] += (clipped - self.bands[0]) * (1100. / (self.rate + 1100.));
            self.bands[1] += (clipped - self.bands[1]) * (20500. / (self.rate + 20500.));
            let clarity = high as f32 / 100.;
            let wet = ((1. - clarity) * clipped + clarity * (self.bands[1] - self.bands[0]))
                * (mid as f32 / 100.);
            return x + (wet.clamp(-1., 1.) - x) * (mix as f32 / 100.);
        }
        if id == CLEAN {
            if self.last != id {
                self.clean.clear();
                self.last = id;
                self.age = 0;
            }
            return self.clean.tick(x, [low, mid, high, mix]);
        }
        if matches!(self.last, DISTORTION | CLEAN) {
            self.bands = [0.; 2];
        }
        let wet = self.tick(x, id);
        let y = x + (wet - x) * (mix as f32 / 100.);
        // Complementary bands reconstruct the signal at neutral gain.
        self.bands[0] += (y - self.bands[0]) * (1256. / (self.rate + 1256.));
        self.bands[1] += (y - self.bands[1]) * (18850. / (self.rate + 18850.));
        let [a, b] = self.bands;
        y + a * (low as f32 / 50. - 1.)
            + (b - a) * (mid as f32 / 50. - 1.)
            + (y - b) * (high as f32 / 50. - 1.)
    }
    pub fn tick(&mut self, x: f32, id: usize) -> f32 {
        if self.last != id {
            self.phase = 0.;
            self.age = 0;
            self.lo = 0.;
            self.hi = 0.;
            self.slow = 0.;
            self.reverb.clear();
            self.vocoder.clear();
            self.last = id;
        }
        let mut write = x;
        let y = match id {
            1 => {
                self.phase = (self.phase + 68. / self.rate).fract();
                x * (self.phase * std::f32::consts::TAU).sin()
            }
            2 => {
                self.lo += (x - self.lo) * (1700. / self.rate).min(1.);
                self.hi += (x - self.hi) * (15500. / self.rate).min(1.);
                ((self.hi - self.lo) * 4.).tanh() * 0.7
            }
            3 => {
                let z = self.delay((self.rate * 0.23) as usize);
                write = x + 0.38 * z;
                x + 0.5 * z
            }
            4 => self.shift(0.75),
            5 => self.shift(1.35),
            7 => {
                let y = self.shift(0.6);
                (y * 2.2).tanh() * 0.72
            }
            8 => self.shift(1.7),
            9 => {
                let y = self.wobble(1.3, 9., 3.5);
                let k = 1. - (-TAU * 750. / self.rate).exp();
                self.lo += (y - self.lo) * k;
                self.hi += (self.lo - self.hi) * k;
                self.hi * 1.5
            }
            10 => x * 0.6 + self.reverb.tick(x) * 0.75,
            11 => {
                let y = self.wobble(5.5, 6., 2.2);
                self.phase = (self.phase + 180. / self.rate).fract();
                y * (0.28 + 0.77 * (self.phase * TAU).sin()) * 1.05
            }
            13 => {
                self.phase = (self.phase + 105. / self.rate).fract();
                // A little noise keeps consonants readable.
                let carrier = 1. - 2. * self.phase + self.hiss() * 0.12;
                // Pulses line up across bands, so peaks need a soft limit.
                (self.vocoder.tick(x, carrier) * 0.7).tanh()
            }
            _ => x,
        };
        self.buf[self.pos] = write;
        self.pos = (self.pos + 1) % self.buf.len();
        self.age = (self.age + 1).min(self.buf.len());
        y
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distortion_controls() {
        let mut fx = Fx::new(48000);
        assert_eq!(fx.process(0.23, DISTORTION, [100, 100, 55, 0]), 0.23);
        assert_eq!(fx.process(0.23, DISTORTION, [100, 0, 55, 100]), 0.);
        assert!(fx.process(0.1, DISTORTION, defaults(DISTORTION)) > 0.35);
        for rate in [16000, 44100, 48000, 96000] {
            let mut fx = Fx::new(rate);
            for i in 0..rate {
                let y = fx.process((i as f32 * 0.03).sin(), DISTORTION, defaults(DISTORTION));
                assert!(y.is_finite() && y.abs() <= 1.000001);
            }
        }
    }
    #[test]
    fn mix_and_equalizer() {
        let mut fx = Fx::new(48000);
        assert_eq!(fx.process(0.25, 1, [50, 50, 50, 0]), 0.25);
        assert!(fx.process(0.25, 0, [0, 0, 0, 100]).abs() < 1e-6);
        assert!((fx.process(0.25, 0, [100, 100, 100, 100]) - 0.5).abs() < 1e-6);
    }
    #[test]
    fn clean() {
        assert_eq!(Fx::new(48000).tick(0.3, 0), 0.3)
    }
    #[test]
    fn echo() {
        let mut f = Fx::new(48000);
        f.tick(1., 3);
        for _ in 1..11040 {
            assert_eq!(f.tick(0., 3), 0.)
        }
        assert_eq!(f.tick(0., 3), 0.5)
    }
    #[test]
    fn new_effects_stay_quiet_without_voice() {
        for rate in [16000, 44100, 48000, 96000] {
            for id in 7..CLEAN {
                let mut f = Fx::new(rate);
                for i in 0..rate {
                    f.tick((i as f32 * 0.05).sin() * 0.5, id);
                }
                let mut tail = 0f32;
                for i in 0..rate * 3 {
                    let y = f.tick(0., id);
                    if i > rate * 2 {
                        tail = tail.max(y.abs())
                    }
                }
                assert!(tail < 1e-3, "{} {rate} {tail}", NAMES[id]);
            }
        }
    }
    #[test]
    fn new_effects_keep_a_usable_level() {
        for id in 7..CLEAN {
            let mut f = Fx::new(48000);
            let (mut dry, mut wet, mut peak) = (0f32, 0f32, 0f32);
            for i in 0..96000 {
                // Harmonics of 130 Hz with a syllable rhythm.
                let t = i as f32 / 48000.;
                let x = (1..20)
                    .map(|h| (TAU * 130. * h as f32 * t).sin() / h as f32)
                    .sum::<f32>()
                    * 0.2
                    * (TAU * 4. * t).sin().max(0.);
                let y = f.process(x, id, defaults(id));
                dry += x * x;
                wet += y * y;
                peak = peak.max(y.abs());
            }
            let db = 10. * (wet / dry).log10();
            assert!((-8. ..6.).contains(&db) && peak < 1.15, "{} {db} {peak}", NAMES[id]);
        }
    }
    #[test]
    fn switching_leaves_no_old_sound() {
        let mut f = Fx::new(48000);
        for id in [10, 13, 9] {
            for i in 0..9600 {
                f.tick((i as f32 * 0.05).sin(), id);
            }
            f.tick(0., 0);
            assert_eq!(f.tick(0., id), 0., "{}", NAMES[id]);
        }
    }
    #[test]
    fn pitch() {
        for (id, hz) in [(4, 330), (5, 594), (7, 264), (8, 748)] {
            let mut f = Fx::new(48000);
            let mut prev = 0.;
            let mut n = 0;
            for i in 0..96000 {
                let y = f.tick((i as f32 * 440. * std::f32::consts::TAU / 48000.).sin(), id);
                if i >= 48000 && prev <= 0. && y > 0. {
                    n += 1
                }
                prev = y;
            }
            assert!((n - hz as i32).abs() < 15, "{n}")
        }
    }
}
