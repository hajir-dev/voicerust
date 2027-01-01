//! Changes the note and the size of a speaker independently. The voice is cut into
//! short grains, one per vibration of the vocal cords. Their distance sets the new
//! note and their playback speed sets the formants. Nothing allocates while it runs.
use super::parts::{sine, Random, Tape};
use crate::filter::{Filter, Shape};
/// Pitch detection works on every fourth sample.
const DOWN: usize = 4;
const LOWEST: f32 = 60.;
const HIGHEST: f32 = 620.;
/// Seconds between the microphone and the output.
pub const DELAY: f32 = 0.024;
const GRAINS: usize = 32;

/// Remembers the recent voice and knows its note.
pub struct Listener {
    rate: f32,
    full: Tape,
    low: Tape,
    smooth: [Filter; 2],
    /// Samples heard so far.
    heard: u64,
    /// Newest samples last.
    frame: Vec<f32>,
    score: Vec<f32>,
    window: usize,
    hop: usize,
    rest: usize,
    /// Samples per vibration. None for breath, consonants and silence.
    pub period: Option<f32>,
    /// Which side of the wave has the sharper peaks.
    side: f32,
    sides: [f32; 2],
}
impl Listener {
    pub fn new(rate: f32) -> Self {
        let slow = rate / DOWN as f32;
        let window = (slow * 0.025) as usize;
        let longest = (slow / LOWEST) as usize + 2;
        let hop = (slow * 0.005) as usize;
        Self {
            rate,
            full: Tape::new((rate * 0.17) as usize),
            low: Tape::new((slow * 0.17) as usize),
            smooth: [0.54, 1.31].map(|q| Filter::new(rate, 1100., q, Shape::LowPass)),
            heard: 0,
            frame: vec![0.; window + longest],
            score: vec![0.; longest],
            window,
            hop,
            rest: hop,
            period: None,
            side: 1.,
            sides: [0.; 2],
        }
    }
    pub fn clear(&mut self) {
        self.full.clear();
        self.low.clear();
        self.smooth.iter_mut().for_each(Filter::clear);
        self.heard = 0;
        self.rest = self.hop;
        self.period = None;
        self.sides = [0.; 2];
    }
    pub fn hear(&mut self, x: f32) {
        self.full.push(x);
        let low = self.smooth.iter_mut().fold(x, |x, f| f.run(x));
        self.heard += 1;
        if self.heard % DOWN as u64 == 0 {
            self.low.push(low);
            self.rest -= 1;
            if self.rest == 0 {
                self.rest = self.hop;
                self.detect();
            }
        }
    }
    /// Normalised autocorrelation. A value near 1 means that the wave repeats.
    fn detect(&mut self) {
        let n = self.frame.len();
        for (i, v) in self.frame.iter_mut().enumerate() {
            *v = self.low.whole(n - 1 - i);
        }
        let (mut top, mut bottom) = (0f32, 0f32);
        for &v in &self.frame {
            top = top.max(v);
            bottom = bottom.max(-v);
        }
        for (s, v) in self.sides.iter_mut().zip([top, bottom]) {
            *s += (v - *s) * 0.1;
        }
        let [up, down] = self.sides;
        if up > down * 1.25 {
            self.side = 1.;
        } else if down > up * 1.25 {
            self.side = -1.;
        }
        let f = &self.frame;
        let start: f32 = f[..self.window].iter().map(|v| v * v).sum();
        if start / (self.window as f32) < 1e-7 {
            self.period = None;
            return;
        }
        let mut moved = start;
        let shortest = (self.rate / DOWN as f32 / HIGHEST) as usize;
        let mut best = 0f32;
        for lag in 1..self.score.len() {
            let (old, new) = (f[lag - 1], f[lag - 1 + self.window]);
            moved += new * new - old * old;
            self.score[lag] = if lag + 1 < shortest {
                0.
            } else {
                2. * product(&f[..self.window], &f[lag..lag + self.window]) / (start + moved).max(1e-12)
            };
            if lag >= shortest {
                best = best.max(self.score[lag]);
            }
        }
        // Once found, a note is not dropped for a slightly rough moment.
        let need = if self.period.is_some() { 0.5 } else { 0.65 };
        let s = &self.score;
        // The first good repetition. Later ones span several vibrations.
        let found = (shortest.max(2)..s.len() - 1)
            .find(|&i| s[i] > best * 0.88 && s[i] >= s[i - 1] && s[i] >= s[i + 1]);
        self.period = found.filter(|&i| s[i] > need).map(|i| {
            (i as f32 + summit(s[i - 1], s[i], s[i + 1])) * DOWN as f32
        });
    }
    /// Newest sample that was heard, as a position in time.
    fn now(&self) -> f64 {
        self.heard as f64 - 1.
    }
    fn at(&self, time: f64) -> f32 {
        self.full.smooth((self.now() - time) as f32)
    }
    fn low_at(&self, time: f64) -> f32 {
        let newest = (self.heard / DOWN as u64 * DOWN as u64) as f64 - 1.;
        self.low.read(((newest - time) / DOWN as f64) as f32)
    }
    /// The sharpest peak around a moment.
    fn peak(&self, time: f64, period: f64) -> f64 {
        let n = (period / DOWN as f64 / 2.) as i32;
        let mut best = (f32::MIN, 0.);
        for i in -n..=n {
            let v = self.low_at(time + (i * DOWN as i32) as f64) * self.side;
            if v > best.0 {
                best = (v, i as f64 * DOWN as f64);
            }
        }
        time + best.1
    }
    /// Moves `guess` to where the wave looks the same as around `old`.
    fn align(&self, old: f64, guess: f64, period: f64) -> f64 {
        let half = (period / DOWN as f64 / 2.) as i32;
        let reach = (half / 5).max(2);
        let mut score = [0f32; 64];
        let reach = reach.min(31);
        let n = (2 * reach + 1) as usize;
        for (k, out) in score[..n].iter_mut().enumerate() {
            let shift = (k as i32 - reach) * DOWN as i32;
            let (mut both, mut own) = (0., 1e-9);
            for i in -half..=half {
                let t = (i * DOWN as i32) as f64;
                let a = self.low_at(old + t);
                let b = self.low_at(guess + t + shift as f64);
                both += a * b;
                own += b * b;
            }
            *out = both / own.sqrt();
        }
        let best = (0..n).max_by(|&a, &b| score[a].total_cmp(&score[b])).unwrap();
        if best == 0 || best + 1 == n {
            return guess;
        }
        let fine = summit(score[best - 1], score[best], score[best + 1]);
        guess + ((best as i32 - reach) as f64 + fine as f64) * DOWN as f64
    }
}
/// Sum of all products, eight at a time.
fn product(a: &[f32], b: &[f32]) -> f32 {
    let mut sum = [0f32; 8];
    let (a, b) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = a.remainder().iter().zip(b.remainder()).map(|(a, b)| a * b).sum();
    for (a, b) in a.zip(b) {
        for i in 0..8 {
            sum[i] += a[i] * b[i];
        }
    }
    sum.iter().sum::<f32>() + rest
}
/// Where the top of a curve through three points lies, between -0.5 and 0.5.
fn summit(a: f32, b: f32, c: f32) -> f32 {
    let bend = a - 2. * b + c;
    if bend.abs() < 1e-9 {
        0.
    } else {
        (0.5 * (a - c) / bend).clamp(-0.5, 0.5)
    }
}
#[derive(Clone, Copy)]
pub struct Style {
    /// Semitones.
    pub pitch: f32,
    pub formant: f32,
    /// 1 keeps the melody of the speaker and 0 stays on one note.
    pub intonation: f32,
    pub centre: f32,
    /// 0 is off, then the scales of `SCALES`.
    pub scale: usize,
    pub key: usize,
    /// Seconds to reach the right note.
    pub tune: f32,
    pub vibrato: f32,
    /// Semitones.
    pub depth: f32,
    pub rough: f32,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            pitch: 0.,
            formant: 0.,
            intonation: 1.,
            centre: 140.,
            scale: 0,
            key: 0,
            tune: 0.02,
            vibrato: 5.,
            depth: 0.,
            rough: 0.,
        }
    }
}
impl Style {
    /// The distance of the grains only depends on the voice and its pitch.
    fn plain(&self) -> bool {
        self.intonation == 1. && self.scale == 0 && self.depth == 0. && self.rough == 0.
    }
}
const SCALES: [&[i32]; 4] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    &[0, 2, 4, 5, 7, 9, 11],
    &[0, 2, 3, 5, 7, 8, 10],
    &[0, 2, 4, 7, 9],
];
/// The closest note of a scale.
fn snap(note: f32, scale: usize, key: usize) -> f32 {
    let Some(steps) = scale.checked_sub(1).and_then(|i| SCALES.get(i)) else {
        return note;
    };
    let base = note.round() as i32;
    (base - 6..=base + 6)
        .filter(|n| steps.contains(&(n - key as i32).rem_euclid(12)))
        .map(|n| n as f32)
        .min_by(|a, b| (a - note).abs().total_cmp(&(b - note).abs()))
        .unwrap_or(note)
}
#[derive(Clone, Copy, Default)]
struct Grain {
    from: f64,
    centre: f64,
    /// Half of its length in the output. Zero is a free place.
    half: f64,
    speed: f64,
    gain: f32,
}
/// One voice that is put together from grains.
pub struct Speaker {
    rate: f32,
    grains: [Grain; GRAINS],
    /// Middle of the newest grain in the output and in the microphone.
    mark: f64,
    from: Option<f64>,
    fix: f32,
    swing: f32,
    odd: bool,
    random: Random,
}
impl Speaker {
    pub fn new(rate: f32, seed: u32) -> Self {
        Self {
            rate,
            grains: [Grain::default(); GRAINS],
            mark: 0.,
            from: None,
            fix: 0.,
            swing: 0.,
            odd: false,
            random: Random::new(seed),
        }
    }
    pub fn clear(&mut self) {
        self.grains = [Grain::default(); GRAINS];
        self.mark = 0.;
        self.from = None;
        self.fix = 0.;
    }
    /// Distance of the next grain for a voice with this period.
    fn distance(&mut self, period: f32, s: &Style) -> f32 {
        let note = |hz: f32| 69. + 12. * (hz / 440.).log2();
        let centre = note(s.centre);
        let mut n = centre + (note(self.rate / period) - centre) * s.intonation + s.pitch;
        let passed = period / self.rate;
        if s.scale > 0 {
            let want = snap(n, s.scale, s.key) - n;
            self.fix += (want - self.fix) * (1. - (-passed / s.tune.max(1e-3)).exp());
            n += self.fix;
        } else {
            self.fix = 0.;
        }
        self.swing = (self.swing + s.vibrato * passed).fract();
        n += s.depth * sine(self.swing) + self.random.both() * s.rough * 1.2;
        let hz = 440. * 2f32.powf((n - 69.) / 12.);
        self.rate / hz.clamp(35., 1600.)
    }
    pub fn speak(&mut self, l: &Listener, s: &Style) -> f32 {
        let now = l.now();
        let speed = 2f64.powf(s.formant as f64 / 12.);
        loop {
            let (period, step) = match l.period {
                Some(p) => (p as f64, None),
                // Without a note, grains only carry the formants.
                None => (self.rate as f64 * 0.006, Some(self.rate as f64 * 0.006 / speed)),
            };
            let half = period / speed;
            // Grains that start before the next sample are needed now. Choosing the
            // distance moves the vibrato, so it is first compared with the shortest
            // one. Too early is harmless, because a grain waits for its time.
            let soon = step.unwrap_or(if s.plain() {
                period / 2f64.powf(s.pitch as f64 / 12.) * 0.97
            } else {
                self.rate as f64 / 1600.
            });
            if self.mark + soon - half > now + 1. {
                break;
            }
            let step = step.unwrap_or_else(|| self.distance(period as f32, s) as f64);
            let centre = (self.mark + step).max(now + half);
            let want = centre - (DELAY * self.rate) as f64;
            let from;
            let mut gain = 1.;
            if l.period.is_some() {
                from = self.source(l, want, period, now);
                self.from = Some(from);
                gain = ((step / period) as f32 * speed as f32).sqrt().min(2.5);
                self.odd ^= true;
                if self.odd {
                    gain *= 1. - 0.55 * s.rough;
                }
            } else {
                from = want.min(now - period / 2.);
                self.from = None;
            }
            self.mark = centre;
            // The oldest grain is the quietest one that could be lost.
            let free = (0..GRAINS)
                .min_by(|&a, &b| {
                    let end = |i: usize| self.grains[i].centre + self.grains[i].half;
                    end(a).total_cmp(&end(b))
                })
                .unwrap();
            self.grains[free] = Grain {
                from,
                centre,
                half,
                speed,
                gain,
            };
        }
        let mut sum = 0.;
        for g in &mut self.grains {
            if g.half == 0. {
                continue;
            }
            let away = now - g.centre;
            if away >= g.half {
                g.half = 0.;
            } else if away > -g.half {
                let w = 0.5 + 0.5 * sine((away / g.half) as f32 * 0.5 + 0.25);
                sum += l.at(g.from + away * g.speed) * w * g.gain;
            }
        }
        sum
    }
    /// Picks the vibration of the microphone that belongs at this moment.
    fn source(&self, l: &Listener, want: f64, period: f64, now: f64) -> f64 {
        // Later sound has not been heard completely yet.
        let latest = now - period * 0.62 - 12.;
        let old = self.from.filter(|f| (want - f).abs() < period * 5.);
        let Some(old) = old else {
            return l.peak(want.min(latest), period).min(latest);
        };
        let n = ((want - old) / period).round();
        let n = n.min(((latest - old) / period).floor());
        if n == 0. {
            return old;
        }
        let near = l.align(old, old + n * period, period);
        // Slowly moves to the middle of the vibration, where the cut is cleanest.
        let pull = (l.peak(near, period) - near) * 0.05;
        (near + pull.clamp(-period * 0.01, period * 0.01)).min(latest + period * 0.1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    /// A buzz with formants near 700 and 1800 Hz, like an open vowel.
    fn vowel(rate: f32, hz: f32, seconds: f32) -> Vec<f32> {
        let tone = |f: f32| {
            let bump = |c: f32, w: f32| (-((f - c) / w).powi(2)).exp();
            bump(700., 250.) + 0.5 * bump(1800., 300.) + 0.15
        };
        (0..(rate * seconds) as usize)
            .map(|i| {
                let t = i as f32 / rate;
                (1..(5000. / hz) as usize)
                    .map(|h| {
                        let f = hz * h as f32;
                        tone(f) / h as f32 * (TAU * (f * t).fract()).cos()
                    })
                    .sum::<f32>()
                    * 0.25
            })
            .collect()
    }
    fn run(rate: f32, input: &[f32], s: &Style) -> Vec<f32> {
        let (mut l, mut v) = (Listener::new(rate), Speaker::new(rate, 1));
        let mut each = |&x| {
            l.hear(x);
            v.speak(&l, s)
        };
        input.iter().map(&mut each).collect()
    }
    fn note(rate: f32, v: &[f32]) -> Option<f32> {
        let mut l = Listener::new(rate);
        v.iter().for_each(|x| l.hear(*x));
        l.period.map(|p| rate / p)
    }
    fn part(rate: f32, v: &[f32], hz: f32) -> f32 {
        let (mut a, mut b) = (0f64, 0f64);
        for (i, x) in v.iter().enumerate() {
            let w = (TAU as f64 * hz as f64 * i as f64 / rate as f64).sin_cos();
            a += *x as f64 * w.0;
            b += *x as f64 * w.1;
        }
        (a.hypot(b) / v.len() as f64) as f32
    }
    #[test]
    fn hears_notes_of_every_speaker() {
        for rate in [44100., 48000.] {
            for hz in [75., 110., 180., 260., 400., 560.] {
                let got = note(rate, &vowel(rate, hz, 0.3)).expect("voiced");
                assert!((got / hz - 1.).abs() < 0.01, "{hz} {got}");
            }
            let mut r = Random::new(3);
            let hiss: Vec<_> = (0..14400).map(|_| r.both() * 0.2).collect();
            assert_eq!(note(rate, &hiss), None);
            assert_eq!(note(rate, &vec![0.; 14400]), None);
        }
    }
    #[test]
    fn moves_the_note_as_asked() {
        for hz in [95., 130., 220., 330.] {
            let input = vowel(48000., hz, 0.8);
            for pitch in [-12., -5., 0., 4., 9.] {
                for formant in [-5., 0., 6.] {
                    let s = Style {
                        pitch,
                        formant,
                        ..Style::default()
                    };
                    let out = run(48000., &input, &s);
                    let want = hz * 2f32.powf(pitch / 12.);
                    if !(LOWEST + 5. ..HIGHEST - 20.).contains(&want) {
                        continue;
                    }
                    let got = note(48000., &out).unwrap_or(0.);
                    assert!((got / want - 1.).abs() < 0.02, "{hz} {pitch} {formant}: {got}");
                }
            }
        }
    }
    #[test]
    fn neutral_keeps_the_voice() {
        // Without changes the grains add up to the delayed original.
        let input = vowel(48000., 140., 1.);
        let out = run(48000., &input, &Style::default());
        let late = (48000. * DELAY) as usize;
        let (mut wrong, mut all) = (0f32, 0f32);
        // The exact delay follows the vibrations, so look around it.
        let best = (late - 360..late + 360)
            .map(|d| {
                (24000..36000).map(|i| (out[i] - input[i - d]).powi(2)).sum::<f32>()
            })
            .fold(f32::MAX, f32::min);
        for v in &input[24000..36000] {
            all += v * v;
        }
        wrong += best;
        let db = 10. * (wrong / all).log10();
        assert!(db < -25., "{db}");
    }
    #[test]
    fn note_and_formants_are_independent() {
        let rate = 48000.;
        let input = vowel(rate, 120., 1.);
        // Loudest region of the spectrum, in steps of the new note.
        let formant = |out: &[f32], hz: f32| {
            let all: Vec<_> = (2..(1500. / hz) as usize)
                .map(|h| {
                    let f = hz * h as f32;
                    (f, part(rate, &out[24000..43200], f).powi(2))
                })
                .collect();
            let sum: f32 = all.iter().map(|v| v.1).sum();
            all.iter().map(|v| v.0 * v.1).sum::<f32>() / sum
        };
        let base = formant(&input, 120.);
        let style = |pitch, formant| Style {
            pitch,
            formant,
            ..Style::default()
        };
        let up = formant(&run(rate, &input, &style(7., 0.)), 120. * 2f32.powf(7. / 12.));
        assert!((up / base - 1.).abs() < 0.16, "formants moved: {base} {up}");
        let small = formant(&run(rate, &input, &style(0., 6.)), 120.);
        assert!(small / base > 1.2, "formants stayed: {base} {small}");
    }
    #[test]
    fn monotone_and_tuning_reach_their_note() {
        let mono = Style {
            intonation: 0.,
            centre: 200.,
            ..Style::default()
        };
        let got = note(48000., &run(48000., &vowel(48000., 150., 0.8), &mono)).unwrap();
        assert!((got / 200. - 1.).abs() < 0.01, "{got}");
        // 205 Hz lies between G# and G, A minor has only G near it.
        let tuned = Style {
            scale: 3,
            key: 9,
            ..Style::default()
        };
        let got = note(48000., &run(48000., &vowel(48000., 203., 0.8), &tuned)).unwrap();
        assert!((got / 196. - 1.).abs() < 0.01, "{got}");
        assert_eq!(snap(61.4, 2, 0), 62.);
        assert_eq!(snap(61.4, 0, 0), 61.4);
    }
    #[test]
    fn level_stays_usable() {
        let input = vowel(48000., 130., 0.8);
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        for pitch in [-12., -6., 0., 6., 12., 24.] {
            for formant in [-12., 0., 12.] {
                let s = Style {
                    pitch,
                    formant,
                    ..Style::default()
                };
                let db = 20. * (rms(&run(48000., &input, &s)[19200..]) / rms(&input[19200..])).log10();
                // Many long grains partly cancel at the far end.
                let least = if pitch == 24. { -11. } else { -2. };
                assert!((least..2.).contains(&db), "{pitch} {formant}: {db}");
            }
        }
    }
}
