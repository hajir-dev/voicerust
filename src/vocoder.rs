//! Reverb and vocoder used by the voice effects. Nothing allocates while audio runs.
use std::f32::consts::TAU;
struct Line {
    buf: Vec<f32>,
    pos: usize,
    low: f32,
}
impl Line {
    fn new(rate: f32, seconds: f32) -> Self {
        Self {
            buf: vec![0.; (rate * seconds) as usize + 1],
            pos: 0,
            low: 0.,
        }
    }
    fn push(&mut self, x: f32) {
        self.buf[self.pos] = x;
        self.pos = (self.pos + 1) % self.buf.len();
    }
}
/// Schroeder reverb with damped feedback, so the tail gets darker as it fades.
pub struct Reverb {
    combs: [Line; 4],
    spread: [Line; 2],
    damp: f32,
}
impl Reverb {
    pub fn new(rate: f32) -> Self {
        Self {
            combs: [0.0297, 0.0371, 0.0411, 0.0437].map(|s| Line::new(rate, s)),
            spread: [0.005, 0.0017].map(|s| Line::new(rate, s)),
            damp: 1. - (-TAU * 3200. / rate).exp(),
        }
    }
    pub fn clear(&mut self) {
        for l in self.combs.iter_mut().chain(&mut self.spread) {
            l.buf.fill(0.);
            l.low = 0.;
        }
    }
    pub fn tick(&mut self, x: f32) -> f32 {
        let mut sum = 0.;
        for c in &mut self.combs {
            let out = c.buf[c.pos];
            c.low += (out - c.low) * self.damp;
            c.push(x + c.low * 0.84);
            sum += out;
        }
        self.spread.iter_mut().fold(sum / 4., |x, l| {
            let old = l.buf[l.pos];
            let v = x + 0.7 * old;
            l.push(v);
            old - 0.7 * v
        })
    }
}
const BANDS: usize = 12;
#[derive(Clone, Copy, Default)]
struct Band {
    b: f32,
    a1: f32,
    a2: f32,
    voice: [f32; 2],
    carrier: [f32; 2],
    level: f32,
    reference: f32,
}
/// Imposes the spectrum of the voice on another sound.
pub struct Vocoder {
    bands: [Band; BANDS],
    follow: f32,
}
fn band_pass(b: f32, a1: f32, a2: f32, x: f32, z: &mut [f32; 2]) -> f32 {
    let y = b * x + z[0];
    z[0] = z[1] - a1 * y;
    z[1] = -b * x - a2 * y;
    y
}
impl Vocoder {
    pub fn new(rate: f32) -> Self {
        let top = 7000f32.min(rate * 0.42);
        let mut bands = [Band::default(); BANDS];
        for (i, b) in bands.iter_mut().enumerate() {
            let hz = 150. * (top / 150.).powf(i as f32 / (BANDS - 1) as f32);
            let (sin, cos) = (TAU * hz / rate).sin_cos();
            let alpha = sin / (2. * 3.2);
            b.b = alpha / (1. + alpha);
            b.a1 = -2. * cos / (1. + alpha);
            b.a2 = (1. - alpha) / (1. + alpha);
        }
        Self {
            bands,
            follow: 1. - (-1. / (rate * 0.009)).exp(),
        }
    }
    pub fn clear(&mut self) {
        for b in &mut self.bands {
            b.voice = [0.; 2];
            b.carrier = [0.; 2];
            b.level = 0.;
            b.reference = 0.;
        }
    }
    pub fn tick(&mut self, voice: f32, carrier: f32) -> f32 {
        let mut sum = 0.;
        for b in &mut self.bands {
            let v = band_pass(b.b, b.a1, b.a2, voice, &mut b.voice);
            let c = band_pass(b.b, b.a1, b.a2, carrier, &mut b.carrier);
            b.level += (v.abs() - b.level) * self.follow;
            b.reference += (c.abs() - b.reference) * self.follow;
            // Dividing by the carrier's own level keeps every band equally audible.
            sum += c * b.level / (b.reference + 1e-3);
        }
        sum
    }
}
