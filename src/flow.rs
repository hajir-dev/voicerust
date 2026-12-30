//! Carries audio between two devices whose clocks never agree exactly.
//! The reader resamples very slightly, so the backlog stays small and steady
//! instead of running dry (a gap) or growing (a delay).
use std::f64::consts::PI;
const TAPS: usize = 32;
const PHASES: usize = 256;
pub struct Flow {
    rx: rtrb::Consumer<f32>,
    /// Input samples per output sample when both clocks are perfect.
    base: f64,
    from: f64,
    table: Vec<f32>,
    past: [f32; TAPS * 2],
    at: usize,
    frac: f64,
    average: f64,
    target: f64,
    primed: bool,
    fade: f32,
    pub gaps: usize,
}
impl Flow {
    pub fn new(rx: rtrb::Consumer<f32>, from: u32, to: u32) -> Self {
        let base = from as f64 / to as f64;
        // Going down in rate, everything above the new limit has to be removed.
        let cut = (1. / base).min(1.) * 0.94;
        let mut table = Vec::with_capacity((PHASES + 1) * TAPS);
        for p in 0..=PHASES {
            let row = (0..TAPS).map(|t| {
                let x = t as f64 - (TAPS / 2 - 1) as f64 - p as f64 / PHASES as f64;
                let sinc = if x.abs() < 1e-9 {
                    cut
                } else {
                    (PI * x * cut).sin() / (PI * x)
                };
                let w = (x / (TAPS / 2) as f64).clamp(-1., 1.);
                sinc * (0.42 + 0.5 * (PI * w).cos() + 0.08 * (2. * PI * w).cos())
            });
            let row: Vec<_> = row.collect();
            let sum: f64 = row.iter().sum();
            table.extend(row.iter().map(|v| (v / sum) as f32));
        }
        let target = from as f64 * 0.025;
        Self {
            rx,
            base,
            from: from as f64,
            table,
            past: [0.; TAPS * 2],
            at: 0,
            frac: 0.,
            average: target,
            target,
            primed: false,
            fade: 0.,
            gaps: 0,
        }
    }
    fn push(&mut self, x: f32) {
        // Written twice, so the newest samples are always one straight slice.
        self.past[self.at] = x;
        self.past[self.at + TAPS] = x;
        self.at = (self.at + 1) % TAPS;
    }
    pub fn next(&mut self) -> f32 {
        let ready = self.rx.slots() as f64;
        if !self.primed {
            if ready < self.target {
                // Lets the last sound die away softly after a gap.
                self.push(0.);
                self.fade *= 0.99;
                return self.read(0.) * self.fade;
            }
            self.primed = true;
            self.average = ready;
        }
        if ready > self.target + self.from * 0.08 {
            let skip = (ready - self.target) as usize;
            if let Ok(old) = self.rx.read_chunk(skip) {
                old.commit_all();
            }
            self.average = self.target;
            self.fade = 0.;
        }
        // Packets arrive in bursts, so only the slow average counts.
        self.average += (self.rx.slots() as f64 - self.average) / (self.from * 0.7);
        let drift = (self.average - self.target) / self.target;
        self.frac += self.base * (1. + (drift * 0.004).clamp(-0.003, 0.003));
        while self.frac >= 1. {
            self.frac -= 1.;
            match self.rx.pop() {
                Ok(x) => self.push(x),
                Err(_) => {
                    // This pair of devices needs more reserve.
                    self.gaps += 1;
                    self.target = (self.target * 1.3).min(self.from * 0.07);
                    self.primed = false;
                    self.push(0.);
                }
            }
        }
        self.fade += (1. - self.fade) * 0.01;
        self.read(self.frac) * self.fade
    }
    fn read(&self, frac: f64) -> f32 {
        let place = frac * PHASES as f64;
        let phase = (place as usize).min(PHASES - 1);
        let mix = (place - phase as f64) as f32;
        let past = &self.past[self.at..self.at + TAPS];
        let rows = &self.table[phase * TAPS..(phase + 2) * TAPS];
        let (a, b) = rows.split_at(TAPS);
        past.iter()
            .zip(a.iter().zip(b))
            .map(|(x, (a, b))| x * (a + (b - a) * mix))
            .sum()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Runs two devices with packets of 10 ms and returns output, gaps and backlog.
    fn simulate(from: u32, to: u32, error: f64, seconds: usize) -> (Vec<f32>, usize, usize) {
        let (mut tx, rx) = rtrb::RingBuffer::new(from as usize / 4);
        let mut flow = Flow::new(rx, from, to);
        let (packet, block) = (from as usize / 100, to as usize / 100);
        let mut out = vec![];
        let (mut sent, mut noise) = (0usize, 7u32);
        for step in 0..seconds * 100 {
            let now = step as f64 * packet as f64 * (1. + error);
            // Windows delivers packets up to a few milliseconds late.
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let late = (noise >> 16) as f64 / 65536. * packet as f64 * 0.6;
            while (sent + packet) as f64 <= now - late + packet as f64 * 2. {
                for i in sent..sent + packet {
                    let t = i as f64 / (from as f64 * (1. + error));
                    let _ = tx.push((2. * PI * 997. * t).sin() as f32 * 0.5);
                }
                sent += packet;
            }
            out.extend((0..block).map(|_| flow.next()));
        }
        (out, flow.gaps, flow.rx.slots())
    }
    #[test]
    fn different_clocks_never_run_dry() {
        for error in [-0.0004, 0., 0.0004] {
            let (out, gaps, backlog) = simulate(48000, 48000, error, 300);
            assert_eq!(gaps, 0, "{error}");
            assert!(backlog < 48000 * 6 / 100, "{error} {backlog}");
            let late = &out[48000 * 5..];
            assert!(late.chunks(480).all(|c| c.iter().any(|v| v.abs() > 0.4)));
        }
    }
    #[test]
    fn tone_stays_clean() {
        for (from, to) in [(48000, 48000), (44100, 48000), (16000, 48000), (96000, 48000)] {
            let (out, ..) = simulate(from, to, 0.0001, 20);
            // Whatever a freely fitted sine cannot explain within 20 ms is distortion.
            let mut worst = 0f64;
            for part in out[to as usize * 10..].chunks_exact(to as usize / 50).step_by(60) {
                let mut best = f64::MAX;
                for k in -350..=350 {
                    let w = 2. * PI * 997. * (1. + k as f64 * 1e-5) / to as f64;
                    let (mut ss, mut sc, mut cc, mut xs, mut xc, mut xx) = (0., 0., 0., 0., 0., 0.);
                    for (i, &x) in part.iter().enumerate() {
                        let (s, c) = (w * i as f64).sin_cos();
                        let x = x as f64;
                        ss += s * s;
                        sc += s * c;
                        cc += c * c;
                        xs += x * s;
                        xc += x * c;
                        xx += x * x;
                    }
                    let d = ss * cc - sc * sc;
                    let (a, b) = ((xs * cc - xc * sc) / d, (xc * ss - xs * sc) / d);
                    best = best.min((xx - a * xs - b * xc).max(0.) / xx);
                }
                worst = worst.max(best);
            }
            let db = 10. * worst.max(1e-12).log10();
            assert!(db < -65., "{from} to {to}: {db:.1} dB");
        }
    }
    #[test]
    fn silence_after_the_source_stops() {
        let (mut tx, rx) = rtrb::RingBuffer::new(12000);
        let mut flow = Flow::new(rx, 48000, 48000);
        for _ in 0..4800 {
            let _ = tx.push(0.5);
        }
        let mut last = 0.;
        for _ in 0..9600 {
            last = flow.next();
        }
        assert!(last.abs() < 1e-6 && flow.gaps == 1);
    }
}
