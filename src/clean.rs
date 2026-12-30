//! The Clean voice: rumble filter, noise suppression, tone, levelling, limiter.
//! Noise suppression is RNNoise through the open-source nnnoiseless crate.
use nnnoiseless::DenoiseState;
use std::f32::consts::TAU;
const FRAME: usize = DenoiseState::FRAME_SIZE;
/// One frame is collected here and RNNoise itself looks one frame ahead.
const DELAY: usize = FRAME * 2;
#[derive(Clone, Copy, Default)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}
enum Shape {
    HighPass,
    Peak(f32),
    HighShelf(f32),
}
impl Filter {
    fn set(&mut self, rate: f32, hz: f32, q: f32, shape: Shape) {
        let (sin, cos) = (TAU * hz.min(rate * 0.45) / rate).sin_cos();
        let alpha = sin / (2. * q);
        let (b, a) = match shape {
            Shape::HighPass => {
                let k = (1. + cos) / 2.;
                ([k, -2. * k, k], [1. + alpha, -2. * cos, 1. - alpha])
            }
            Shape::Peak(db) => {
                let g = 10f32.powf(db / 40.);
                (
                    [1. + alpha * g, -2. * cos, 1. - alpha * g],
                    [1. + alpha / g, -2. * cos, 1. - alpha / g],
                )
            }
            Shape::HighShelf(db) => {
                let g = 10f32.powf(db / 40.);
                let r = 2. * g.sqrt() * alpha;
                let (p, m) = (g + 1., g - 1.);
                (
                    [
                        g * (p + m * cos + r),
                        -2. * g * (m + p * cos),
                        g * (p + m * cos - r),
                    ],
                    [p - m * cos + r, 2. * (m - p * cos), p - m * cos - r],
                )
            }
        };
        self.b = b.map(|v| v / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
fn db(v: f32) -> f32 {
    20. * v.max(1e-6).log10()
}
fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.)
}
pub struct Clean {
    rate: f32,
    model: Box<DenoiseState<'static>>,
    input: [f32; FRAME],
    output: [f32; FRAME],
    pos: usize,
    talking: bool,
    hold: usize,
    door: f32,
    dry: [[f32; 2]; DELAY],
    at: usize,
    rumble: Filter,
    tone: [Filter; 3],
    clarity: usize,
    loudness: f32,
    lift: f32,
    peak: f32,
}
impl Clean {
    pub fn new(rate: f32) -> Self {
        let mut rumble = Filter::default();
        rumble.set(rate, 80., 0.707, Shape::HighPass);
        Self {
            rate,
            model: DenoiseState::new(),
            input: [0.; FRAME],
            output: [0.; FRAME],
            pos: 0,
            talking: false,
            hold: 0,
            door: 0.,
            dry: [[0.; 2]; DELAY],
            at: 0,
            rumble,
            tone: [Filter::default(); 3],
            clarity: usize::MAX,
            loudness: 0.,
            lift: 0.,
            peak: 0.,
        }
    }
    pub fn clear(&mut self) {
        // Pushes earlier sound out of the model without allocating.
        self.input.fill(0.);
        for _ in 0..3 {
            self.model.process_frame(&mut self.output, &self.input);
        }
        self.output.fill(0.);
        self.dry.fill([0.; 2]);
        self.pos = 0;
        self.talking = false;
        self.hold = 0;
        self.door = 0.;
        self.loudness = 0.;
        self.lift = 0.;
        self.peak = 0.;
        self.rumble.z = [0.; 2];
        self.tone.iter_mut().for_each(|f| f.z = [0.; 2]);
    }
    fn glide(&self, seconds: f32) -> f32 {
        1. / (self.rate * seconds)
    }
    pub fn tick(&mut self, x: f32, [noise, level, clarity, mix]: [usize; 4]) -> f32 {
        if self.clarity != clarity {
            self.clarity = clarity;
            let c = clarity as f32 / 100.;
            self.tone[0].set(self.rate, 280., 0.9, Shape::Peak(-4. * c));
            self.tone[1].set(self.rate, 3600., 0.8, Shape::Peak(5. * c));
            self.tone[2].set(self.rate, 9000., 0.707, Shape::HighShelf(4. * c));
        }
        let voice = self.rumble.run(x);
        self.input[self.pos] = voice * 32767.;
        let quiet = self.output[self.pos] / 32767.;
        self.pos += 1;
        if self.pos == FRAME {
            self.pos = 0;
            let chance = self.model.process_frame(&mut self.output, &self.input);
            let power = |f: &[f32]| f.iter().map(|v| v * v).sum::<f32>() / FRAME as f32;
            let (before, after) = (power(&self.input), power(&self.output));
            // Steady hum can look like speech to the model, but then little survives.
            let real = after > before * 0.1 && after > 100f32.powi(2);
            self.talking = chance > 0.6 && real;
            if chance > 0.35 && real {
                self.hold = 50;
            } else {
                self.hold = self.hold.saturating_sub(1);
            }
        }
        // The untouched voice waits, otherwise mixing both would sound hollow.
        let [raw, voice] = std::mem::replace(&mut self.dry[self.at], [x, voice]);
        self.at = (self.at + 1) % DELAY;
        let mut y = voice + (quiet - voice) * (noise as f32 / 100.);
        for f in &mut self.tone {
            y = f.run(y);
        }
        // Closes gently in pauses. The model hears words a frame early, so the
        // start of a word is not cut.
        let (aim, pace) = if self.hold > 0 { (1., 0.004) } else { (0., 0.09) };
        self.door += (aim - self.door) * self.glide(pace);
        y *= 1. - (1. - self.door) * 0.87 * (noise as f32 / 100.);
        let amount = level as f32 / 100.;
        // The slow part follows the talker and rests in pauses, so noise is not raised.
        if self.talking {
            self.loudness += (y * y - self.loudness) * self.glide(0.35);
            let want = (-18. - db(self.loudness.sqrt())).clamp(-12., 18.);
            let pace = if want > self.lift { 0.45 } else { 0.2 };
            self.lift += (want - self.lift) * self.glide(pace);
        }
        y *= gain(self.lift * amount);
        // The fast part evens out single syllables.
        let speed = if y.abs() > self.peak { 0.004 } else { 0.1 };
        self.peak += (y.abs() - self.peak) * self.glide(speed);
        let over = (db(self.peak) + 20.).max(0.);
        y *= gain((3.5 - over * 0.66) * amount);
        let size = y.abs();
        if size > 0.8 {
            y = y.signum() * (0.8 + 0.19 * ((size - 0.8) / 0.19).tanh());
        }
        raw + (y - raw) * (mix as f32 / 100.)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (*seed >> 8) as f32 / 8388608. - 1.
    }
    #[test]
    fn steady_noise_disappears() {
        // Hiss, a fan, and mains hum with hiss, at levels a microphone picks up.
        for (kind, level) in [(0, 0.005), (1, 0.02), (1, 0.1), (2, 0.02), (2, 0.1)] {
            let mut c = Clean::new(48000.);
            let (mut seed, mut low, mut before, mut after) = (1, 0f32, 0f32, 0f32);
            for i in 0..48000 * 8 {
                let n = noise(&mut seed);
                low += (n - low) * 0.05;
                let hum = (TAU * 50. * i as f32 / 48000.).sin();
                let x = [n, low * 4., hum + n * 0.2][kind] * level;
                let y = c.tick(x, crate::dsp::defaults(crate::dsp::CLEAN));
                if i > 48000 * 2 {
                    before += x * x;
                    after += y * y;
                }
            }
            let change = 10. * (after / before).log10();
            assert!(change < -18., "{kind} {level}: {change:.1} dB");
        }
    }
    #[test]
    fn dry_and_processed_voice_line_up() {
        // With every stage off, mixing both must not cancel anything.
        let mut c = Clean::new(48000.);
        let mut sent = vec![];
        for i in 0..48000 {
            let x = (TAU * 700. * i as f32 / 48000.).sin() * 0.2;
            sent.push(x);
            let y = c.tick(x, [0, 0, 0, 50]);
            if i > 24000 {
                assert!((y - sent[i - DELAY]).abs() < 0.03, "{i} {y}");
            }
        }
    }
    #[test]
    fn never_exceeds_the_limit() {
        for rate in [44100., 48000.] {
            let mut c = Clean::new(rate);
            for i in 0..rate as usize * 3 {
                let y = c.tick((TAU * 220. * i as f32 / rate).sin().signum(), [50, 100, 100, 100]);
                assert!(y.is_finite() && y.abs() < 1.);
            }
        }
    }
}
