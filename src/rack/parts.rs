//! Small building blocks of the effects.
use std::f32::consts::{PI, TAU};
/// The sine of a number of turns. Much faster than the one of the system and exact
/// enough for sound.
pub fn sine(turns: f32) -> f32 {
    let x = turns - turns.round();
    // The outer quarters mirror the inner ones.
    let x = if x.abs() > 0.25 { 0.5f32.copysign(x) - x } else { x };
    let s = x * x;
    x * (TAU - s * (41.341_7 - s * (81.605_25 - s * (76.705_86 - s * 42.058_69))))
}
pub struct Random(u32);
impl Random {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9) | 1)
    }
    /// Evenly spread between -1 and 1.
    pub fn both(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2. - 1.
    }
    pub fn one(&mut self) -> f32 {
        self.both() * 0.5 + 0.5
    }
}
/// The most recent sound. Distances count back from the newest sample.
pub struct Tape {
    buf: Vec<f32>,
    /// The next place to write.
    pos: usize,
}
impl Tape {
    pub fn new(length: usize) -> Self {
        Self {
            buf: vec![0.; (length + 4).next_power_of_two()],
            pos: 0,
        }
    }
    pub fn clear(&mut self) {
        self.buf.fill(0.);
    }
    pub fn push(&mut self, x: f32) {
        self.buf[self.pos] = x;
        self.pos = (self.pos + 1) & (self.buf.len() - 1);
    }
    pub fn whole(&self, back: usize) -> f32 {
        let n = self.buf.len();
        self.buf[(self.pos + 2 * n - 1 - back.min(n - 1)) & (n - 1)]
    }
    pub fn read(&self, back: f32) -> f32 {
        let back = back.max(0.);
        let i = back as usize;
        let (a, b) = (self.whole(i), self.whole(i + 1));
        a + (b - a) * back.fract()
    }
    /// Smoother, for sound that is played at another speed.
    pub fn smooth(&self, back: f32) -> f32 {
        if back < 1. {
            return self.read(back);
        }
        let (i, t) = (back as usize, back.fract());
        let [a, b, c, d] = [i - 1, i, i + 1, i + 2].map(|i| self.whole(i));
        let k1 = 0.5 * (c - a);
        let k2 = a - 2.5 * b + 2. * c - 0.5 * d;
        let k3 = 0.5 * (d - a) + 1.5 * (b - c);
        ((k3 * t + k2) * t + k1) * t + b
    }
}
/// A slow movement between -1 and 1. Waves are numbered like `voice::WAVES`.
pub struct Lfo {
    phase: f32,
    held: f32,
    soft: f32,
    random: Random,
}
impl Lfo {
    pub fn new(seed: u32) -> Self {
        Self {
            phase: 0.,
            held: 0.,
            soft: 0.,
            random: Random::new(seed),
        }
    }
    pub fn clear(&mut self) {
        self.phase = 0.;
        self.held = 0.;
        self.soft = 0.;
    }
    /// `step` is the part of one round that passes.
    pub fn tick(&mut self, step: f32, wave: usize) -> f32 {
        self.phase += step;
        if self.phase >= 1. {
            self.phase = self.phase.fract();
            self.held = self.random.both();
        }
        let p = self.phase;
        match wave {
            0 => sine(p),
            1 => 1. - 4. * ((p + 0.25).fract() - 0.5).abs(),
            2 if p < 0.5 => 1.,
            2 => -1.,
            3 => 2. * p - 1.,
            _ => {
                // Jumps would click, so it walks to the next place.
                self.soft += (self.held - self.soft) * (step * 8.).min(1.);
                self.soft
            }
        }
    }
    pub fn at(&self, shift: f32) -> f32 {
        sine(self.phase + shift)
    }
}
/// How much of the distance is covered per sample to arrive in about `seconds`.
pub fn pace(rate: f32, seconds: f32) -> f32 {
    1. - (-1. / (rate * seconds.max(1e-5))).exp()
}
pub fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.)
}
pub fn db(level: f32) -> f32 {
    20. * level.max(1e-6).log10()
}
/// Follows the loudness, with its own speed in each direction.
#[derive(Clone, Copy, Default)]
pub struct Follower {
    pub up: f32,
    pub down: f32,
    pub level: f32,
}
impl Follower {
    pub fn new(rate: f32, up: f32, down: f32) -> Self {
        Self {
            up: pace(rate, up),
            down: pace(rate, down),
            level: 0.,
        }
    }
    pub fn tick(&mut self, x: f32) -> f32 {
        let size = x.abs();
        let pace = if size > self.level { self.up } else { self.down };
        self.level += (size - self.level) * pace;
        self.level
    }
}
/// First-order low cut and high cut for the inside of echoes and noise.
#[derive(Clone, Copy, Default)]
pub struct Cuts {
    low: f32,
    high: f32,
    a: f32,
    b: f32,
}
impl Cuts {
    pub fn set(&mut self, rate: f32, low: f32, high: f32) {
        self.low = 1. - (-TAU * low / rate).exp();
        self.high = 1. - (-TAU * high.min(rate * 0.49) / rate).exp();
    }
    pub fn clear(&mut self) {
        self.a = 0.;
        self.b = 0.;
    }
    pub fn run(&mut self, x: f32) -> f32 {
        self.a += (x - self.a) * self.high;
        self.b += (self.a - self.b) * self.low;
        self.a - self.b
    }
}
/// Filter that stays stable while its frequency moves.
#[derive(Clone, Copy, Default)]
pub struct Sweep {
    g: f32,
    k: f32,
    a: f32,
    b: f32,
}
impl Sweep {
    pub fn set(&mut self, rate: f32, hz: f32, q: f32) {
        self.g = (PI * hz.clamp(20., rate * 0.45) / rate).tan();
        self.k = 1. / q;
    }
    pub fn clear(&mut self) {
        self.a = 0.;
        self.b = 0.;
    }
    /// Low pass, high pass, band pass, notch.
    pub fn run(&mut self, x: f32, kind: usize) -> f32 {
        let high = (x - (self.k + self.g) * self.a - self.b) / (1. + self.g * (self.g + self.k));
        let band = self.g * high + self.a;
        let low = self.g * band + self.b;
        self.a = self.g * high + band;
        self.b = self.g * band + low;
        match kind {
            0 => low,
            1 => high,
            2 => band * self.k,
            _ => low + high,
        }
    }
}
/// Saw wave without the harsh overtones of a plain jump.
pub fn saw(phase: f32, step: f32) -> f32 {
    let edge = if phase < step {
        let t = phase / step;
        t + t - t * t - 1.
    } else if phase > 1. - step {
        let t = (phase - 1.) / step;
        t * t + t + t + 1.
    } else {
        0.
    };
    2. * phase - 1. - edge
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_sine_is_exact_enough() {
        for i in -3000..3000 {
            let t = i as f32 / 1000.;
            assert!((sine(t) - (t as f64 * std::f64::consts::TAU).sin() as f32).abs() < 1e-5, "{t}");
        }
    }
    #[test]
    fn tape_remembers_by_distance() {
        let mut t = Tape::new(100);
        (0..300).for_each(|i| t.push(i as f32));
        assert_eq!((t.whole(0), t.whole(99)), (299., 200.));
        assert!((t.read(10.25) - 288.75).abs() < 1e-4 && (t.smooth(10.25) - 288.75).abs() < 1e-4);
    }
}
