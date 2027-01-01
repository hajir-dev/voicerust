//! The effects of custom voices. The numbers in `set` are the controls of
//! `voice::Kind::spec`, in the same order. Nothing allocates after `make`.
use super::{
    parts::*,
    speaker::{self, Listener, Speaker, Style},
};
use crate::{
    filter::{Filter, Shape},
    voice::Kind,
};
use nnnoiseless::DenoiseState;
use std::f32::consts::{PI, TAU};

pub trait Effect: Send {
    fn set(&mut self, v: &[f32]);
    fn tick(&mut self, x: f32) -> f32;
    fn clear(&mut self);
}
pub fn make(kind: Kind, rate: f32) -> Box<dyn Effect> {
    match kind {
        Kind::Denoise => Box::new(Denoise::new()),
        Kind::Gate => Box::new(Gate::new(rate)),
        Kind::DeEsser => Box::new(DeEsser::new(rate)),
        Kind::Compressor => Box::new(Compressor::new(rate)),
        Kind::Equalizer => Box::new(Equalizer::new(rate)),
        Kind::Filter => Box::new(Moving::new(rate)),
        Kind::Pitch => Box::new(Pitch::new(rate)),
        Kind::Harmony => Box::new(Harmony::new(rate)),
        Kind::Distortion => Box::new(Distortion::new(rate)),
        Kind::Crusher => Box::new(Crusher::new(rate)),
        Kind::Ring => Box::new(Ring::new(rate)),
        Kind::Vocoder => Box::new(Vocoder::new(rate)),
        Kind::Chorus => Box::new(Chorus::new(rate)),
        Kind::Flanger => Box::new(Flanger::new(rate)),
        Kind::Phaser => Box::new(Phaser::new(rate)),
        Kind::Tremolo => Box::new(Tremolo::new(rate)),
        Kind::Vibrato => Box::new(Vibrato::new(rate)),
        Kind::Noise => Box::new(Noise::new(rate)),
        Kind::Delay => Box::new(Echo::new(rate)),
        Kind::Reverb => Box::new(Reverb::new(rate)),
    }
}
fn part(v: f32) -> f32 {
    v / 100.
}
fn blend(dry: f32, wet: f32, mix: f32) -> f32 {
    dry + (wet - dry) * mix
}

const FRAME: usize = DenoiseState::FRAME_SIZE;
struct Denoise {
    model: Box<DenoiseState<'static>>,
    input: [f32; FRAME],
    output: [f32; FRAME],
    pos: usize,
    /// The model answers two frames late.
    dry: [f32; FRAME * 2],
    at: usize,
    hold: usize,
    door: f32,
    amount: f32,
    pause: f32,
}
impl Denoise {
    fn new() -> Self {
        Self {
            model: DenoiseState::new(),
            input: [0.; FRAME],
            output: [0.; FRAME],
            pos: 0,
            dry: [0.; FRAME * 2],
            at: 0,
            hold: 0,
            door: 0.,
            amount: 1.,
            pause: 0.,
        }
    }
}
impl Effect for Denoise {
    fn set(&mut self, v: &[f32]) {
        self.amount = part(v[0]);
        self.pause = part(v[1]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.input[self.pos] = x * 32767.;
        let quiet = self.output[self.pos] / 32767.;
        self.pos += 1;
        if self.pos == FRAME {
            self.pos = 0;
            let chance = self.model.process_frame(&mut self.output, &self.input);
            self.hold = if chance > 0.4 { 40 } else { self.hold.saturating_sub(1) };
        }
        let dry = std::mem::replace(&mut self.dry[self.at], x);
        self.at = (self.at + 1) % self.dry.len();
        // Opens fast and closes gently, so no word is cut.
        let (aim, pace) = if self.hold > 0 { (1., 0.005) } else { (0., 0.0003) };
        self.door += (aim - self.door) * pace;
        blend(dry, quiet, self.amount) * (1. - self.pause * (1. - self.door))
    }
    fn clear(&mut self) {
        // Pushes earlier sound out of the model without allocating.
        self.input.fill(0.);
        for _ in 0..3 {
            self.model.process_frame(&mut self.output, &self.input);
        }
        self.output.fill(0.);
        self.dry.fill(0.);
        self.pos = 0;
        self.hold = 0;
        self.door = 0.;
    }
}

struct Gate {
    rate: f32,
    sense: Follower,
    threshold: f32,
    hold: usize,
    rest: usize,
    up: f32,
    down: f32,
    floor: f32,
    door: f32,
}
impl Gate {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            sense: Follower::new(rate, 0.0005, 0.02),
            threshold: 0.,
            hold: 0,
            rest: 0,
            up: 1.,
            down: 1.,
            floor: 0.,
            door: 0.,
        }
    }
}
impl Effect for Gate {
    fn set(&mut self, v: &[f32]) {
        self.threshold = gain(v[0]);
        self.up = pace(self.rate, v[1] / 1000.);
        self.hold = (v[2] / 1000. * self.rate) as usize;
        self.down = pace(self.rate, v[3] / 1000.);
        self.floor = gain(-v[4]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let level = self.sense.tick(x);
        // Closes a little lower than it opens, otherwise it would chatter.
        let need = if self.rest > 0 { 0.7 } else { 1. };
        if level > self.threshold * need {
            self.rest = self.hold.max(1);
        } else {
            self.rest = self.rest.saturating_sub(1);
        }
        let (aim, pace) = if self.rest > 0 { (1., self.up) } else { (self.floor, self.down) };
        self.door += (aim - self.door) * pace;
        x * self.door
    }
    fn clear(&mut self) {
        self.sense.level = 0.;
        self.rest = 0;
        self.door = 0.;
    }
}

struct DeEsser {
    rate: f32,
    split: Filter,
    sense: Follower,
    threshold: f32,
    most: f32,
}
impl DeEsser {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            split: Filter::default(),
            sense: Follower::new(rate, 0.001, 0.04),
            threshold: 0.,
            most: 0.,
        }
    }
}
impl Effect for DeEsser {
    fn set(&mut self, v: &[f32]) {
        self.split.set(self.rate, v[0], 0.6, Shape::HighPass);
        self.threshold = v[1];
        self.most = v[2];
    }
    fn tick(&mut self, x: f32) -> f32 {
        let sharp = self.split.run(x);
        let over = (db(self.sense.tick(sharp)) - self.threshold).max(0.);
        // Takes away only the sharp part, the rest of the voice stays.
        x - sharp * (1. - gain(-over.min(self.most)))
    }
    fn clear(&mut self) {
        self.split.clear();
        self.sense.level = 0.;
    }
}

/// Decibels that a compressor adds to a level.
pub fn squeeze(level: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
    let over = level - threshold;
    let slope = 1. / ratio - 1.;
    if over * 2. <= -knee {
        0.
    } else if over * 2. < knee {
        slope * (over + knee / 2.).powi(2) / (2. * knee)
    } else {
        slope * over
    }
}
struct Compressor {
    rate: f32,
    sense: Follower,
    threshold: f32,
    ratio: f32,
    knee: f32,
    makeup: f32,
    mix: f32,
}
impl Compressor {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            sense: Follower::default(),
            threshold: 0.,
            ratio: 1.,
            knee: 0.,
            makeup: 0.,
            mix: 1.,
        }
    }
}
impl Effect for Compressor {
    fn set(&mut self, v: &[f32]) {
        [self.threshold, self.ratio, self.knee] = [v[0], v[1], v[2]];
        self.sense.up = pace(self.rate, v[3] / 1000.);
        self.sense.down = pace(self.rate, v[4] / 1000.);
        self.makeup = v[5];
        self.mix = part(v[6]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let level = db(self.sense.tick(x));
        let change = squeeze(level, self.threshold, self.ratio, self.knee) + self.makeup;
        blend(x, x * gain(change), self.mix)
    }
    fn clear(&mut self) {
        self.sense.level = 0.;
    }
}

pub fn bands(rate: f32, v: &[f32]) -> [Filter; 8] {
    let f = |hz, q, shape| Filter::new(rate, hz, q, shape);
    [
        f(v[0], 0.707, Shape::HighPass),
        f(v[1], 0.707, Shape::LowShelf(v[2])),
        f(v[3], v[5], Shape::Peak(v[4])),
        f(v[6], v[8], Shape::Peak(v[7])),
        f(v[9], v[11], Shape::Peak(v[10])),
        f(v[12], v[14], Shape::Peak(v[13])),
        f(v[15], 0.707, Shape::HighShelf(v[16])),
        f(v[17], 0.707, Shape::LowPass),
    ]
}
struct Equalizer {
    rate: f32,
    bands: [Filter; 8],
}
impl Equalizer {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            bands: [Filter::default(); 8],
        }
    }
}
impl Effect for Equalizer {
    fn set(&mut self, v: &[f32]) {
        for (old, new) in self.bands.iter_mut().zip(bands(self.rate, v)) {
            old.take(&new);
        }
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.bands.iter_mut().fold(x, |x, f| f.run(x))
    }
    fn clear(&mut self) {
        self.bands.iter_mut().for_each(Filter::clear);
    }
}

/// Resonance of 0 to 100 percent.
pub fn sharpness(percent: f32) -> f32 {
    0.707 * 24f32.powf(part(percent))
}
struct Moving {
    rate: f32,
    parts: [Sweep; 2],
    sense: Follower,
    lfo: Lfo,
    kind: usize,
    hz: f32,
    q: f32,
    steep: bool,
    step: f32,
    depth: f32,
    follow: f32,
    drive: f32,
    mix: f32,
    count: usize,
}
impl Moving {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            parts: [Sweep::default(); 2],
            sense: Follower::new(rate, 0.006, 0.12),
            lfo: Lfo::new(5),
            kind: 0,
            hz: 1000.,
            q: 1.,
            steep: false,
            step: 0.,
            depth: 0.,
            follow: 0.,
            drive: 1.,
            mix: 1.,
            count: 0,
        }
    }
}
impl Effect for Moving {
    fn set(&mut self, v: &[f32]) {
        self.kind = v[0] as usize;
        self.hz = v[1];
        self.q = sharpness(v[2]);
        self.steep = v[3] > 0.5;
        self.step = v[4] / self.rate;
        self.depth = v[5];
        self.follow = v[6];
        self.drive = gain(v[7]);
        self.mix = part(v[8]);
        self.count = 0;
    }
    fn tick(&mut self, x: f32) -> f32 {
        let swing = self.lfo.tick(self.step, 0);
        let level = (self.sense.tick(x) * 5.).min(1.);
        if self.count == 0 {
            self.count = 16;
            let notes = swing * self.depth / 2. + level * self.follow;
            let hz = self.hz * 2f32.powf(notes / 12.);
            self.parts[0].set(self.rate, hz, self.q);
            self.parts[1].set(self.rate, hz, 0.707);
        }
        self.count -= 1;
        let mut y = if self.drive > 1. {
            (x * self.drive).tanh() / self.drive.sqrt()
        } else {
            x
        };
        y = self.parts[0].run(y, self.kind);
        if self.steep {
            y = self.parts[1].run(y, self.kind);
        }
        blend(x, y, self.mix)
    }
    fn clear(&mut self) {
        self.parts.iter_mut().for_each(Sweep::clear);
        self.sense.level = 0.;
        self.lfo.clear();
    }
}

struct Pitch {
    listener: Listener,
    speaker: Speaker,
    style: Style,
    dry: Tape,
    late: usize,
    mix: f32,
}
impl Pitch {
    fn new(rate: f32) -> Self {
        let late = (rate * speaker::DELAY) as usize;
        Self {
            listener: Listener::new(rate),
            speaker: Speaker::new(rate, 7),
            style: Style::default(),
            dry: Tape::new(late),
            late,
            mix: 1.,
        }
    }
}
impl Effect for Pitch {
    fn set(&mut self, v: &[f32]) {
        self.style = Style {
            pitch: v[0] + v[1] / 100.,
            formant: v[2],
            intonation: part(v[3]),
            centre: v[4],
            scale: v[5] as usize,
            key: v[6] as usize,
            tune: v[7] / 1000.,
            vibrato: v[8],
            depth: v[9] / 100.,
            rough: part(v[10]),
        };
        self.mix = part(v[11]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.listener.hear(x);
        self.dry.push(x);
        let y = self.speaker.speak(&self.listener, &self.style);
        blend(self.dry.whole(self.late), y, self.mix)
    }
    fn clear(&mut self) {
        self.listener.clear();
        self.speaker.clear();
        self.dry.clear();
    }
}

struct Harmony {
    listener: Listener,
    speakers: [(Speaker, Style, f32); 3],
    lfo: [Lfo; 3],
    rate: f32,
    drift: f32,
    dry: Tape,
    late: usize,
    own: f32,
}
impl Harmony {
    fn new(rate: f32) -> Self {
        let late = (rate * speaker::DELAY) as usize;
        Self {
            listener: Listener::new(rate),
            speakers: [11, 12, 13].map(|s| (Speaker::new(rate, s), Style::default(), 0.)),
            lfo: [21, 22, 23].map(Lfo::new),
            rate,
            drift: 0.,
            dry: Tape::new(late),
            late,
            own: 1.,
        }
    }
}
impl Effect for Harmony {
    fn set(&mut self, v: &[f32]) {
        for (i, (_, style, level)) in self.speakers.iter_mut().enumerate() {
            style.pitch = v[i * 3];
            style.formant = v[i * 3 + 1];
            *level = part(v[i * 3 + 2]);
        }
        self.drift = v[9] / 100.;
        self.own = part(v[10]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.listener.hear(x);
        self.dry.push(x);
        let mut sum = self.dry.whole(self.late) * self.own;
        for (i, (speaker, style, level)) in self.speakers.iter_mut().enumerate() {
            let drift = self.lfo[i].tick((2.1 + i as f32 * 0.7) / self.rate, 4);
            if *level > 0. {
                let mut style = *style;
                style.pitch += drift * self.drift;
                sum += speaker.speak(&self.listener, &style) * *level;
            }
        }
        sum
    }
    fn clear(&mut self) {
        self.listener.clear();
        self.dry.clear();
        self.speakers.iter_mut().for_each(|s| s.0.clear());
    }
}

/// The bent wave of a distortion. Numbered like its types.
pub fn bend(x: f32, kind: usize) -> f32 {
    match kind {
        0 => x.tanh(),
        // The two halves of the wave saturate differently.
        1 if x > 0. => 1. - (-x).exp(),
        1 => (x * 0.6).tanh(),
        2 => x.clamp(-1., 1.),
        3 => (x * PI / 2.).sin(),
        _ => x.signum() * (1. - (-x.abs() * 4.).exp()),
    }
}
struct Distortion {
    rate: f32,
    kind: usize,
    drive: f32,
    bias: f32,
    level: f32,
    mix: f32,
    cut: [Filter; 2],
    block: Cuts,
}
impl Distortion {
    fn new(rate: f32) -> Self {
        let mut block = Cuts::default();
        block.set(rate, 12., rate);
        Self {
            rate,
            kind: 0,
            drive: 1.,
            bias: 0.,
            level: 1.,
            mix: 1.,
            cut: [Filter::default(); 2],
            block,
        }
    }
}
impl Effect for Distortion {
    fn set(&mut self, v: &[f32]) {
        self.kind = v[0] as usize;
        self.drive = gain(v[1]);
        self.bias = part(v[2]) * 0.8;
        self.cut[0].set(self.rate, v[3], 0.707, Shape::HighPass);
        self.cut[1].set(self.rate, v[4], 0.707, Shape::LowPass);
        self.level = gain(v[5]);
        self.mix = part(v[6]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let y = self.cut[0].run(x) * self.drive;
        let y = bend(y + self.bias, self.kind) - bend(self.bias, self.kind);
        let y = self.cut[1].run(self.block.run(y));
        blend(x, y * self.level, self.mix)
    }
    fn clear(&mut self) {
        self.cut.iter_mut().for_each(Filter::clear);
        self.block.clear();
    }
}

struct Crusher {
    rate: f32,
    levels: f32,
    step: f32,
    jitter: f32,
    drop: f32,
    mix: f32,
    phase: f32,
    held: f32,
    left: usize,
    open: bool,
    door: f32,
    random: Random,
}
impl Crusher {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            levels: 1.,
            step: 1.,
            jitter: 0.,
            drop: 0.,
            mix: 1.,
            phase: 1.,
            held: 0.,
            left: 0,
            open: true,
            door: 1.,
            random: Random::new(31),
        }
    }
}
impl Effect for Crusher {
    fn set(&mut self, v: &[f32]) {
        self.levels = 2f32.powf(v[0] - 1.);
        self.step = (v[1] / self.rate).min(1.);
        self.jitter = part(v[2]);
        self.drop = part(v[3]);
        self.mix = part(v[4]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.phase += self.step;
        if self.phase >= 1. {
            self.phase = self.phase.fract() + self.random.both() * 0.5 * self.jitter;
            // Silence stays silent, also with very few levels.
            self.held = if x.abs() < 1e-3 {
                0.
            } else {
                x.signum() * (x.abs() * self.levels).ceil() / (self.levels + 1.)
            };
        }
        if self.left == 0 {
            self.left = (self.rate * (0.03 + 0.09 * self.random.one())) as usize;
            self.open = self.random.one() >= self.drop * 0.6;
        }
        self.left -= 1;
        let aim = if self.open { 1. } else { 0. };
        self.door += (aim - self.door) * 0.02;
        blend(x, self.held, self.mix) * self.door
    }
    fn clear(&mut self) {
        self.held = 0.;
        self.phase = 1.;
        self.door = 1.;
        self.open = true;
    }
}

struct Ring {
    rate: f32,
    tone: Lfo,
    lfo: Lfo,
    hz: f32,
    wave: usize,
    step: f32,
    depth: f32,
    mix: f32,
}
impl Ring {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            tone: Lfo::new(41),
            lfo: Lfo::new(42),
            hz: 60.,
            wave: 0,
            step: 0.,
            depth: 0.,
            mix: 1.,
        }
    }
}
impl Effect for Ring {
    fn set(&mut self, v: &[f32]) {
        self.hz = v[0];
        self.wave = v[1] as usize;
        self.step = v[2] / self.rate;
        self.depth = part(v[3]);
        self.mix = part(v[4]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let swing = self.lfo.tick(self.step, 0) * self.depth;
        let hz = if swing == 0. { self.hz } else { self.hz * 2f32.powf(swing) };
        let wave = self.tone.tick(hz / self.rate, self.wave);
        // Waves with flat tops are louder than a sine.
        let even = [1.3, 1.5, 0.9, 1.5][self.wave.min(3)];
        blend(x, x * wave * even, self.mix)
    }
    fn clear(&mut self) {
        self.tone.clear();
        self.lfo.clear();
    }
}

const BANDS: usize = 32;
#[derive(Clone, Copy, Default)]
struct Band {
    voice: Filter,
    carrier: Filter,
    level: Follower,
    reference: Follower,
}
struct Vocoder {
    rate: f32,
    bands: [Band; BANDS],
    used: usize,
    formant: f32,
    kind: usize,
    hz: f32,
    detune: f32,
    breath: f32,
    mix: f32,
    phase: [f32; 6],
    random: Random,
}
impl Vocoder {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            bands: [Band::default(); BANDS],
            used: 0,
            formant: 0.,
            kind: 0,
            hz: 110.,
            detune: 1.,
            breath: 0.,
            mix: 1.,
            phase: [0., 0.37, 0.71, 0.13, 0.53, 0.89],
            random: Random::new(51),
        }
    }
    fn carrier(&mut self) -> f32 {
        let hiss = self.random.both();
        let notes: &[f32] = match self.kind {
            2 => &[1., 1.5, 2.],
            3 => &[1., 1.1892, 1.4983],
            4 => return hiss,
            _ => &[1.],
        };
        let mut sum = 0.;
        for (i, note) in notes.iter().enumerate() {
            for (k, tune) in [1., self.detune].into_iter().enumerate() {
                let step = self.hz * note * tune / self.rate;
                let phase = &mut self.phase[i * 2 + k];
                *phase = (*phase + step).fract();
                sum += if self.kind == 1 {
                    saw(*phase, step) - saw((*phase + 0.2).fract(), step)
                } else {
                    saw(*phase, step)
                };
            }
        }
        // A little noise keeps consonants readable.
        sum / notes.len() as f32 * 0.5 + hiss * self.breath
    }
}
impl Effect for Vocoder {
    fn set(&mut self, v: &[f32]) {
        self.kind = v[0] as usize;
        self.hz = v[1];
        self.detune = 2f32.powf(v[2] / 1200.);
        self.breath = part(v[3]);
        let used = (v[4].round() as usize).clamp(4, BANDS);
        if used != self.used || v[5] != self.formant {
            self.used = used;
            self.formant = v[5];
            let top = 7600f32.min(self.rate * 0.42);
            let ratio = (top / 130.).powf(1. / (used - 1) as f32);
            let q = (ratio.sqrt() / (ratio - 1.)).clamp(0.6, 14.);
            let shift = 2f32.powf(v[5] / 12.);
            for (i, b) in self.bands[..used].iter_mut().enumerate() {
                let hz = 130. * ratio.powi(i as i32);
                b.voice.take(&Filter::new(self.rate, hz, q, Shape::BandPass));
                b.carrier.take(&Filter::new(self.rate, hz * shift, q, Shape::BandPass));
            }
        }
        let (up, down) = (pace(self.rate, v[6] / 1000.), pace(self.rate, v[7] / 1000.));
        let steady = pace(self.rate, 0.02);
        for b in &mut self.bands {
            (b.level.up, b.level.down) = (up, down);
            (b.reference.up, b.reference.down) = (steady, steady);
        }
        self.mix = part(v[8]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let carrier = self.carrier();
        let mut sum = 0.;
        for b in &mut self.bands[..self.used] {
            let level = b.level.tick(b.voice.run(x));
            let tone = b.carrier.run(carrier);
            // Dividing by the carrier's own level keeps every band equally audible.
            sum += tone * level / (b.reference.tick(tone) + 1e-3);
        }
        // Pulses line up across bands, so peaks need a soft limit.
        blend(x, (sum * 0.8).tanh(), self.mix)
    }
    fn clear(&mut self) {
        for b in &mut self.bands {
            b.voice.clear();
            b.carrier.clear();
            b.level.level = 0.;
            b.reference.level = 0.;
        }
    }
}

struct Chorus {
    rate: f32,
    tape: Tape,
    lfo: Lfo,
    voices: usize,
    step: f32,
    depth: f32,
    delay: f32,
    feedback: f32,
    mix: f32,
    last: f32,
}
impl Chorus {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            tape: Tape::new((rate * 0.06) as usize),
            lfo: Lfo::new(61),
            voices: 1,
            step: 0.,
            depth: 0.,
            delay: 0.,
            feedback: 0.,
            mix: 0.,
            last: 0.,
        }
    }
}
impl Effect for Chorus {
    fn set(&mut self, v: &[f32]) {
        self.voices = (v[0].round() as usize).max(1);
        self.step = v[1] / self.rate;
        self.delay = v[3] / 1000. * self.rate;
        // Never reaches into the future.
        self.depth = (v[2] / 1000. * self.rate).min(self.delay - 2.);
        self.feedback = part(v[4]) * 0.85;
        self.mix = part(v[5]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.tape.push(x + self.last * self.feedback);
        self.lfo.tick(self.step, 0);
        let n = self.voices as f32;
        let mut sum = 0.;
        for i in 0..self.voices {
            let i = i as f32;
            let spread = self.delay * (1. + i * 0.13);
            sum += self.tape.smooth(spread + self.depth * self.lfo.at(i / n));
        }
        self.last = sum / n;
        // Different copies do not add up fully.
        blend(x, sum / n.sqrt(), self.mix)
    }
    fn clear(&mut self) {
        self.tape.clear();
        self.lfo.clear();
        self.last = 0.;
    }
}

struct Flanger {
    rate: f32,
    tape: Tape,
    lfo: Lfo,
    step: f32,
    depth: f32,
    delay: f32,
    feedback: f32,
    mix: f32,
    last: f32,
}
impl Flanger {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            tape: Tape::new((rate * 0.03) as usize),
            lfo: Lfo::new(71),
            step: 0.,
            depth: 0.,
            delay: 0.,
            feedback: 0.,
            mix: 0.,
            last: 0.,
        }
    }
}
impl Effect for Flanger {
    fn set(&mut self, v: &[f32]) {
        self.step = v[0] / self.rate;
        self.depth = part(v[1]) * 0.95;
        self.delay = v[2] / 1000. * self.rate;
        self.feedback = part(v[3]);
        self.mix = part(v[4]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let swing = self.lfo.tick(self.step, 0);
        // The sample that is written now has a distance of zero.
        self.tape.push(x + self.last * self.feedback);
        let y = self.tape.smooth(1. + self.delay * (1. + swing * self.depth));
        self.last = y;
        blend(x, y, self.mix) * (1. - 0.35 * self.feedback.abs() * self.mix)
    }
    fn clear(&mut self) {
        self.tape.clear();
        self.lfo.clear();
        self.last = 0.;
    }
}

struct Phaser {
    rate: f32,
    lfo: Lfo,
    z: [f32; 12],
    a: f32,
    step: f32,
    depth: f32,
    hz: f32,
    stages: usize,
    feedback: f32,
    mix: f32,
    last: f32,
    count: usize,
}
impl Phaser {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            lfo: Lfo::new(81),
            z: [0.; 12],
            a: 0.,
            step: 0.,
            depth: 0.,
            hz: 900.,
            stages: 4,
            feedback: 0.,
            mix: 0.,
            last: 0.,
            count: 0,
        }
    }
}
impl Effect for Phaser {
    fn set(&mut self, v: &[f32]) {
        self.step = v[0] / self.rate;
        self.depth = part(v[1]);
        self.hz = v[2];
        self.stages = ((v[3] / 2.).round() as usize * 2).clamp(2, 12);
        self.feedback = part(v[4]);
        self.mix = part(v[5]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let swing = self.lfo.tick(self.step, 0);
        if self.count == 0 {
            self.count = 16;
            let hz = self.hz * 4f32.powf(swing * self.depth);
            let t = (PI * hz.min(self.rate * 0.45) / self.rate).tan();
            self.a = (t - 1.) / (t + 1.);
        }
        self.count -= 1;
        let mut y = x + self.last * self.feedback;
        for z in &mut self.z[..self.stages] {
            let out = self.a * y + *z;
            *z = y - self.a * out;
            y = out;
        }
        self.last = y;
        blend(x, y, self.mix) * (1. - 0.35 * self.feedback.abs() * self.mix)
    }
    fn clear(&mut self) {
        self.z = [0.; 12];
        self.last = 0.;
        self.lfo.clear();
    }
}

struct Tremolo {
    rate: f32,
    lfo: Lfo,
    step: f32,
    depth: f32,
    wave: usize,
    door: f32,
}
impl Tremolo {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            lfo: Lfo::new(91),
            step: 0.,
            depth: 0.,
            wave: 0,
            door: 1.,
        }
    }
}
impl Effect for Tremolo {
    fn set(&mut self, v: &[f32]) {
        self.step = v[0] / self.rate;
        self.depth = part(v[1]);
        self.wave = v[2] as usize;
    }
    fn tick(&mut self, x: f32) -> f32 {
        let swing = self.lfo.tick(self.step, self.wave);
        let aim = 1. - self.depth * (0.5 - 0.5 * swing);
        // Rounds the edges of a square wave, which would click.
        self.door += (aim - self.door) * 0.02;
        x * self.door
    }
    fn clear(&mut self) {
        self.lfo.clear();
        self.door = 1.;
    }
}

struct Vibrato {
    rate: f32,
    tape: Tape,
    lfo: Lfo,
    step: f32,
    reach: f32,
    wave: usize,
    mix: f32,
}
impl Vibrato {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            tape: Tape::new((rate * 0.045) as usize),
            lfo: Lfo::new(101),
            step: 0.,
            reach: 0.,
            wave: 0,
            mix: 1.,
        }
    }
}
impl Effect for Vibrato {
    fn set(&mut self, v: &[f32]) {
        self.step = v[0] / self.rate;
        // The speed at which the distance changes is what bends the pitch.
        let bend = 2f32.powf(v[1] / 1200.) - 1.;
        self.reach = (bend / (TAU * v[0])).min(0.02) * self.rate;
        self.wave = if v[2] > 0.5 { 4 } else { 0 };
        self.mix = part(v[3]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.tape.push(x);
        let swing = self.lfo.tick(self.step, self.wave);
        let y = self.tape.smooth(1. + self.reach * (1. + swing));
        blend(x, y, self.mix)
    }
    fn clear(&mut self) {
        self.tape.clear();
        self.lfo.clear();
    }
}

struct Noise {
    rate: f32,
    sense: Follower,
    random: Random,
    cuts: [Cuts; 2],
    pink: [f32; 3],
    brown: f32,
    level: f32,
    follow: f32,
    colour: usize,
    crackle: f32,
    pop: f32,
}
impl Noise {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            sense: Follower::new(rate, 0.004, 0.05),
            random: Random::new(111),
            cuts: [Cuts::default(); 2],
            pink: [0.; 3],
            brown: 0.,
            level: 0.,
            follow: 1.,
            colour: 0,
            crackle: 0.,
            pop: 0.,
        }
    }
}
impl Effect for Noise {
    fn set(&mut self, v: &[f32]) {
        self.level = gain(v[0]);
        self.follow = part(v[1]);
        self.colour = v[2] as usize;
        for c in &mut self.cuts {
            c.set(self.rate, v[3], v[4].max(v[3]));
        }
        self.crackle = part(v[5]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        let white = self.random.both();
        let mut n = match self.colour {
            0 => white,
            1 => {
                let p = &mut self.pink;
                p[0] = 0.99765 * p[0] + white * 0.099046;
                p[1] = 0.963 * p[1] + white * 0.2965164;
                p[2] = 0.57 * p[2] + white * 1.0526913;
                (p[0] + p[1] + p[2] + white * 0.1848) * 0.35
            }
            _ => {
                self.brown = self.brown * 0.995 + white * 0.06;
                self.brown * 1.6
            }
        };
        if self.crackle > 0. {
            if self.random.one() < self.crackle * 40. / self.rate {
                self.pop = self.random.both() * 9.;
            }
            n = n * (1. - self.crackle) + self.pop;
            self.pop *= 0.8;
        }
        let n = self.cuts.iter_mut().fold(n, |n, c| c.run(n));
        let voice = (self.sense.tick(x) * 6.).min(1.5);
        x + n * self.level * (1. - self.follow + self.follow * voice)
    }
    fn clear(&mut self) {
        self.sense.level = 0.;
        self.cuts.iter_mut().for_each(Cuts::clear);
        self.pink = [0.; 3];
        self.brown = 0.;
        self.pop = 0.;
    }
}

struct Echo {
    rate: f32,
    tape: Tape,
    lfo: Lfo,
    sense: Follower,
    cuts: Cuts,
    time: f32,
    aim: f32,
    feedback: f32,
    wobble: f32,
    duck: f32,
    mix: f32,
}
impl Echo {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            tape: Tape::new((rate * 1.52) as usize),
            lfo: Lfo::new(121),
            sense: Follower::new(rate, 0.01, 0.25),
            cuts: Cuts::default(),
            time: 0.,
            aim: 0.,
            feedback: 0.,
            wobble: 0.,
            duck: 0.,
            mix: 0.,
        }
    }
}
impl Effect for Echo {
    fn set(&mut self, v: &[f32]) {
        self.aim = v[0] / 1000. * self.rate;
        if self.time == 0. {
            self.time = self.aim;
        }
        self.feedback = part(v[1]) * 0.95;
        self.cuts.set(self.rate, v[2], v[3]);
        self.wobble = part(v[4]) * 0.003 * self.rate;
        self.duck = part(v[5]);
        self.mix = part(v[6]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        // A new time glides like the speed of a tape.
        self.time += (self.aim - self.time) * 0.0002;
        let swing = self.lfo.tick(0.7 / self.rate, 0);
        let back = (self.time + self.wobble * swing).max(1.) - 1.;
        let y = self.cuts.run(self.tape.smooth(back));
        self.tape.push((x + y * self.feedback).clamp(-4., 4.));
        let talk = (self.sense.tick(x) * 8.).min(1.);
        // The voice stays full until the echo is more than half.
        let dry = (2. - 2. * self.mix).min(1.);
        let wet = (2. * self.mix).min(1.) * (1. - self.duck * talk);
        x * dry + y * wet
    }
    fn clear(&mut self) {
        self.tape.clear();
        self.cuts.clear();
        self.lfo.clear();
        self.sense.level = 0.;
        self.time = self.aim;
    }
}

const LINES: [f32; 8] = [0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0599, 0.0677, 0.0731];
struct Reverb {
    rate: f32,
    before: Tape,
    spread: [(Tape, usize); 3],
    lines: [Tape; 8],
    dark: [f32; 8],
    back: [f32; 8],
    length: [f32; 8],
    aim: [f32; 8],
    cuts: Cuts,
    damp: f32,
    lfo: Lfo,
    wait: f32,
    swing: f32,
    level: f32,
    mix: f32,
}
impl Reverb {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            before: Tape::new((rate * 0.21) as usize),
            spread: [0.0049, 0.0031, 0.0017].map(|s| {
                let n = (s * rate) as usize;
                (Tape::new(n), n)
            }),
            lines: LINES.map(|s| Tape::new((s * 2.1 * rate) as usize)),
            dark: [0.; 8],
            back: [0.; 8],
            length: [0.; 8],
            aim: [0.; 8],
            cuts: Cuts::default(),
            damp: 1.,
            lfo: Lfo::new(131),
            wait: 0.,
            swing: 0.,
            level: 0.,
            mix: 0.,
        }
    }
}
impl Effect for Reverb {
    fn set(&mut self, v: &[f32]) {
        self.wait = v[0] / 1000. * self.rate;
        let mut lost = 0.;
        for i in 0..8 {
            let seconds = LINES[i] * part(v[1]);
            self.aim[i] = seconds * self.rate;
            if self.length[i] == 0. {
                self.length[i] = self.aim[i];
            }
            // Loses 60 dB within the chosen time.
            self.back[i] = 10f32.powf(-3. * seconds / v[2]);
            lost += 1. - self.back[i].powi(2);
        }
        self.damp = 1. - (-TAU * v[3] / self.rate).exp();
        self.cuts.set(self.rate, v[4], self.rate);
        self.swing = part(v[5]) * 0.0007 * self.rate;
        // A long tail collects more sound, so it is turned down.
        self.level = (lost / 64.).sqrt() * 1.5;
        self.mix = part(v[6]);
    }
    fn tick(&mut self, x: f32) -> f32 {
        self.before.push(self.cuts.run(x));
        let mut input = self.before.read(self.wait);
        for (tape, n) in &mut self.spread {
            let old = tape.whole(*n - 1);
            let v = input + 0.6 * old;
            tape.push(v);
            input = old - 0.6 * v;
        }
        self.lfo.tick(0.6 / self.rate, 0);
        let mut out = [0f32; 8];
        for i in 0..8 {
            self.length[i] += (self.aim[i] - self.length[i]) * 0.0002;
            let swing = self.swing * (1. + self.lfo.at(i as f32 / 8.));
            let y = self.lines[i].read((self.length[i] - swing).max(1.) - 1.);
            self.dark[i] += (y - self.dark[i]) * self.damp;
            out[i] = self.dark[i] * self.back[i];
        }
        // Every line feeds all others, without adding energy.
        let share = out.iter().sum::<f32>() / 4.;
        let mut sum = 0.;
        for i in 0..8 {
            self.lines[i].push(input + out[i] - share);
            sum += if i % 2 == 0 { out[i] } else { -out[i] };
        }
        let dry = (2. - 2. * self.mix).min(1.);
        x * dry + sum * self.level * (2. * self.mix).min(1.)
    }
    fn clear(&mut self) {
        self.before.clear();
        self.spread.iter_mut().for_each(|s| s.0.clear());
        self.lines.iter_mut().for_each(Tape::clear);
        self.dark = [0.; 8];
        self.cuts.clear();
        self.lfo.clear();
        self.length = self.aim;
    }
}
