use crate::{
    clips::Clip,
    dsp::{self, Fx},
    flow::Flow,
    limiter::Limiter,
    rack::{Link, Player},
    recovery::{Beat, Route},
};
use cpal::{traits::*, Device, SampleFormat};
use rodio::{
    dynamic_mixer::{mixer, DynamicMixerController},
    Decoder, OutputStream, OutputStreamHandle, Sink, Source,
};
use std::{
    fs::File,
    io::BufReader,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        Arc,
    },
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Default)]
pub struct Controls {
    /// Peak since the last meter refresh, scaled to 0..65535.
    pub peak: AtomicUsize,
    pub tone: [AtomicUsize; 4],
    pub muted: AtomicBool,
    pub bleep: AtomicBool,
    pub ambience: AtomicBool,
    pub bypass: AtomicBool,
    pub effect: AtomicUsize,
    pub gain: AtomicUsize,
    pub failed: AtomicBool,
    /// Lets the user hear their own processed voice on the monitor.
    pub hear: AtomicBool,
    pub monitor: AtomicUsize,
    /// Carries the custom voice. It sounds while `effect` is `dsp::CUSTOM`.
    pub custom: Link,
}
#[cfg(windows)]
fn all_outputs() -> Result<Vec<Device>> {
    Ok(cpal::default_host().output_devices()?.collect())
}
/// cpal 0.15 opens outputs as inputs to read their formats. macOS refuses that
/// for devices without a microphone, such as built-in speakers, so cpal hides
/// them. Devices without any output report an empty list instead of an error.
#[cfg(target_os = "macos")]
fn all_outputs() -> Result<Vec<Device>> {
    let list = cpal::default_host().devices()?;
    Ok(list
        .filter(|d| {
            d.supported_output_configs()
                .map_or(true, |mut c| c.next().is_some())
        })
        .collect())
}
/// Silence that counts how often a device asks for audio. rodio only prints an
/// error when an output disappears, so a count that stands still gives it away.
struct Pulse(Arc<AtomicUsize>);
impl Iterator for Pulse {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.0.fetch_add(1, Relaxed);
        Some(0.)
    }
}
impl Source for Pulse {
    fn channels(&self) -> u16 {
        1
    }
    // Low, because every sample costs a little work.
    fn sample_rate(&self) -> u32 {
        1000
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
}
struct Output {
    /// Everything on this device meets here, in front of its limiter.
    mixer: Arc<DynamicMixerController<f32>>,
    beat: Beat,
    /// The real name, also when the system default was requested.
    name: String,
    _stream: OutputStream,
}
impl Output {
    fn open(d: &Device) -> Result<Self> {
        let (stream, handle) = open_output(d)?;
        // The format of the device, so nothing is converted twice.
        let (channels, rate) = d
            .default_output_config()
            .map_or((2, 48000), |c| (c.channels(), c.sample_rate().0));
        let (mixer, sum) = mixer(channels, rate);
        let beat = Beat::default();
        // Also keeps the mixer alive, which ends without any source.
        mixer.add(Pulse(beat.count.clone()));
        handle.play_raw(Limiter::new(sum))?;
        Ok(Self {
            mixer,
            beat,
            name: d.name()?,
            _stream: stream,
        })
    }
}
impl Output {
    fn sink(&self) -> Sink {
        let (sink, queue) = Sink::new_idle();
        self.mixer.add(queue);
        sink
    }
}
/// More would only be noise. The oldest clip makes room.
const MAX_SOUNDS: usize = 16;
struct Sound {
    /// None is a preview from the library.
    slot: Option<usize>,
    /// True marks the one on the monitor.
    sinks: Vec<(Sink, bool)>,
}
impl Sound {
    fn running(&self) -> bool {
        self.sinks.iter().any(|(s, _)| !s.empty())
    }
}
pub struct Play<'a> {
    pub slot: Option<usize>,
    pub path: &'a Path,
    /// Without it the clip plays from its file.
    pub decoded: Option<Clip>,
    /// Lets other clips go on.
    pub overlap: bool,
    /// Another output for the user to hear clips on.
    pub local: Option<&'a str>,
}
struct Mic {
    beat: Beat,
    name: String,
    _stream: cpal::Stream,
    _sinks: Vec<Sink>,
}
/// The part that lost its device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    Mic,
    Main,
    Monitor,
}
fn open_output(d: &Device) -> Result<(OutputStream, OutputStreamHandle)> {
    // The same devices have no readable format. macOS converts from this one.
    #[cfg(target_os = "macos")]
    if d.default_output_config().is_err() {
        let config = cpal::SupportedStreamConfig::new(
            2,
            cpal::SampleRate(48000),
            cpal::SupportedBufferSize::Unknown,
            SampleFormat::F32,
        );
        return Ok(OutputStream::try_from_device_config(d, config)?);
    }
    Ok(OutputStream::try_from_device(d)?)
}
pub fn devices(input: bool) -> Vec<String> {
    let list: Vec<Device> = if input {
        cpal::default_host()
            .input_devices()
            .map(Iterator::collect)
            .unwrap_or_default()
    } else {
        all_outputs().unwrap_or_default()
    };
    let names = list.into_iter().filter_map(|d| d.name().ok());
    // Debug builds can pretend that a cable is installed or missing.
    #[cfg(debug_assertions)]
    let names = names
        .filter(|n| std::env::var_os("VOICERUST_TEST_BARE").is_none() || !n.contains("VB-Audio"))
        .chain(
            std::env::var(if input {
                "VOICERUST_TEST_IN"
            } else {
                "VOICERUST_TEST_OUT"
            })
            .into_iter()
            .filter(|n| !n.is_empty()),
        );
    names.collect()
}
pub fn default_name(input: bool) -> Option<String> {
    device(input, "").ok()?.name().ok()
}
fn device(input: bool, name: &str) -> Result<Device> {
    let h = cpal::default_host();
    let d = if name.is_empty() {
        if input {
            h.default_input_device()
        } else {
            h.default_output_device()
        }
    } else {
        let ds: Vec<Device> = if input {
            h.input_devices()?.collect()
        } else {
            all_outputs()?
        };
        let mut renamed = None;
        ds.into_iter().find(|d| {
            let Ok(current) = d.name() else { return false };
            if !input && crate::devices::same_stereo_line(name, &current) {
                renamed = Some(d.clone());
            }
            current == name
        })
        .or(renamed)
    };
    d.ok_or_else(|| "Perangkat tidak tersedia. Pilih perangkat lain.".into())
}
struct Voice {
    flow: Flow,
    copy: Option<rtrb::Producer<f32>>,
    ctrl: Arc<Controls>,
    fx: Fx,
    custom: Player,
    room: crate::vocoder::Reverb,
    phase: f32,
    rate: u32,
}
impl Iterator for Voice {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let input = self.flow.next();
        let bleep = self.ctrl.bleep.load(Relaxed);
        let silent = self.ctrl.muted.load(Relaxed) || bleep;
        let x = if silent { 0. } else { input };
        let signal = if self.ctrl.bypass.load(Relaxed) {
            x
        } else {
            match self.ctrl.effect.load(Relaxed) {
                dsp::CUSTOM => self.custom.tick(x, &self.ctrl.custom),
                effect => {
                    let tone = self.ctrl.tone.each_ref().map(|v| v.load(Relaxed));
                    self.fx.process(x, effect, tone)
                }
            }
        };
        let ambience = self.ctrl.ambience.load(Relaxed);
        let tail = self.room.tick(if ambience { signal } else { 0. });
        let signal = if bleep {
            self.phase = (self.phase + 1000. / self.rate as f32).fract();
            0.15 * (self.phase * std::f32::consts::TAU).sin()
        } else if silent {
            0.
        } else if ambience {
            signal + 0.35 * tail
        } else {
            signal
        };
        let y = (signal * self.ctrl.gain.load(Relaxed) as f32 / 100.).clamp(-1., 1.);
        if let Some(copy) = &mut self.copy {
            let _ = copy.push(y);
        }
        Some(y)
    }
}
/// The processed voice on the monitor, which runs on its own clock.
struct Tap {
    flow: Flow,
    ctrl: Arc<Controls>,
    rate: u32,
}
impl Iterator for Tap {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let x = self.flow.next();
        let volume = self.ctrl.monitor.load(Relaxed) as f32 / 100.;
        Some(if self.ctrl.hear.load(Relaxed) {
            x * volume
        } else {
            0.
        })
    }
}
/// Joins the channels of a microphone. Many USB devices report stereo but fill
/// only one side, and a plain average would halve their volume.
struct Mono {
    power: Vec<f32>,
}
impl Mono {
    fn join(&mut self, frame: impl Iterator<Item = f32> + Clone) -> f32 {
        for (x, p) in frame.clone().zip(&mut self.power) {
            *p += (x * x - *p) * 0.0005;
        }
        let (mut sum, mut used) = (0., 0);
        let top = self.power.iter().fold(0f32, |m, p| m.max(*p));
        for (x, p) in frame.zip(&self.power) {
            if *p >= top * 0.001 {
                sum += x;
                used += 1;
            }
        }
        sum / used.max(1) as f32
    }
}
impl Source for Tap {
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
}
impl Source for Voice {
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
}
pub struct Audio {
    mic: Option<Mic>,
    /// The oldest comes first.
    sounds: Vec<Sound>,
    out: Output,
    monitor: Option<Output>,
    // The soundboard can follow the system without moving the live microphone.
    clip_output: Option<Output>,
    /// Rate of the voice chain. RNNoise expects 48 kHz and accepts 44.1.
    rate: u32,
    /// Why the monitor is missing, once.
    pub note: Option<String>,
}
impl Audio {
    /// A missing monitor is reported in `note` and never stops the main output.
    pub fn open(name: &str, monitor: Option<&str>) -> Result<Self> {
        let main = device(false, name)?;
        let out = Output::open(&main)?;
        let rate = main
            .default_output_config()
            .map(|c| c.sample_rate().0)
            .ok()
            .filter(|r| (44100..=48000).contains(r))
            .unwrap_or(48000);
        let mut note = None;
        let monitor = monitor.and_then(|m| {
            let found = device(false, m).and_then(|d| {
                if d.name().ok() == main.name().ok() {
                    return Err("sama dengan Output".into());
                }
                Output::open(&d)
            });
            found
                .map_err(|e| note = Some(format!("Pemantauan tidak aktif   •   {e}")))
                .ok()
        });
        Ok(Self {
            mic: None,
            sounds: vec![],
            out,
            monitor,
            clip_output: None,
            rate,
            note,
        })
    }
    pub fn live(&self) -> bool {
        self.mic.is_some()
    }
    pub fn stop_mic(&mut self) {
        self.mic = None;
    }
    pub fn main(&self) -> &str {
        &self.out.name
    }
    pub fn monitored(&self) -> bool {
        self.monitor.is_some()
    }
    /// The devices that carry the voice, or None while the microphone is off.
    pub fn route(&self) -> Option<Route> {
        Some(Route {
            input: self.mic.as_ref()?.name.clone(),
            main: self.out.name.clone(),
            monitor: self.monitor.as_ref().map(|m| m.name.clone()),
        })
    }
    /// Finds a device that went away. Call at a steady pace.
    pub fn check(&mut self) -> Option<Fault> {
        let main = self.out.beat.stopped();
        let monitor = self.monitor.as_mut().is_some_and(|o| o.beat.stopped());
        let mic = self.mic.as_mut().is_some_and(|m| m.beat.stopped());
        // The next clip opens this one again, so nobody has to wait for it.
        if self.clip_output.as_mut().is_some_and(|o| o.beat.stopped()) {
            self.clip_output = None;
            self.drop_ears();
        }
        if main {
            Some(Fault::Main)
        } else if mic {
            Some(Fault::Mic)
        } else {
            monitor.then_some(Fault::Monitor)
        }
    }
    /// Goes on without the monitor. Its clips would never end by themselves.
    pub fn drop_monitor(&mut self) {
        self.monitor = None;
        if self.clip_output.is_none() {
            self.drop_ears();
        }
    }
    pub fn start(&mut self, name: &str, ctrl: Arc<Controls>) -> Result<()> {
        #[cfg(target_os = "macos")]
        crate::mac::mic::check()?;
        let dev = device(true, name)?;
        let cfg = dev.default_input_config()?;
        let rate = cfg.sample_rate().0;
        let channels = cfg.channels() as usize;
        let (mut tx, rx) = rtrb::RingBuffer::new(rate as usize / 4);
        let mut mono = Mono {
            power: vec![0.; channels],
        };
        ctrl.failed.store(false, Relaxed);
        let on_error = {
            let c = ctrl.clone();
            move |_| c.failed.store(true, Relaxed)
        };
        let gate = ctrl.clone();
        let beat = Beat::default();
        let count = beat.count.clone();
        macro_rules! capture {
            ($ty:ty) => {
                dev.build_input_stream(
                    &cfg.clone().into(),
                    move |samples: &[$ty], _| {
                        count.fetch_add(1, Relaxed);
                        // Also gate before buffering so muted speech cannot play on release.
                        let silent = gate.muted.load(Relaxed) || gate.bleep.load(Relaxed);
                        let mut peak = 0f32;
                        for frame in samples.chunks_exact(channels) {
                            let sample =
                                mono.join(frame.iter().map(|v| cpal::Sample::to_sample(*v)));
                            let sample = if silent { 0. } else { sample };
                            peak = peak.max(sample.abs());
                            let _ = tx.push(sample);
                        }
                        gate.peak
                            .fetch_max((peak.min(1.) * 65535.) as usize, Relaxed);
                    },
                    on_error,
                    None,
                )?
            };
        }
        let stream = match cfg.sample_format() {
            SampleFormat::F32 => capture!(f32),
            SampleFormat::I16 => capture!(i16),
            SampleFormat::I32 => capture!(i32),
            SampleFormat::U16 => capture!(u16),
            _ => return Err("Format mikrofon tidak didukung".into()),
        };
        let sink = self.out.sink();
        let mut sinks = vec![];
        let mut copy = None;
        if let Some(monitor) = &self.monitor {
            let (tx, rx) = rtrb::RingBuffer::new(self.rate as usize / 4);
            let tap = monitor.sink();
            tap.append(Tap {
                flow: Flow::new(rx, self.rate, self.rate),
                ctrl: ctrl.clone(),
                rate: self.rate,
            });
            copy = Some(tx);
            sinks.push(tap);
        }
        sink.append(Voice {
            flow: Flow::new(rx, rate, self.rate),
            copy,
            custom: ctrl.custom.player(self.rate as f32),
            ctrl,
            rate: self.rate,
            fx: Fx::new(self.rate),
            room: crate::vocoder::Reverb::new(self.rate as f32),
            phase: 0.,
        });
        stream.play()?;
        sinks.push(sink);
        self.mic = Some(Mic {
            beat,
            name: dev.name()?,
            _stream: stream,
            _sinks: sinks,
        });
        Ok(())
    }
    /// Moves local clips to another output. Those on the old one stop there,
    /// because without its output a clip would never end.
    fn set_clip_output(&mut self, name: Option<&str>) -> Result<()> {
        if self.clip_output.as_ref().map(|o| o.name.as_str()) == name {
            return Ok(());
        }
        let new = match name {
            Some(name) => Some(Output::open(&device(false, name)?)?),
            None => None,
        };
        if std::mem::replace(&mut self.clip_output, new).is_some() {
            self.drop_ears();
        }
        Ok(())
    }
    fn drop_ears(&mut self) {
        for sound in &mut self.sounds {
            sound.sinks.retain(|(_, ears)| !ears);
        }
    }
    /// `level` gives the volume of a slot and the share of it on the monitor.
    pub fn play(&mut self, clip: Play, level: impl Fn(Option<usize>) -> (f32, usize)) -> Result<()> {
        let monitor = self.monitor.as_ref().map(|m| m.name.as_str());
        let local = clip.local.filter(|n| Some(*n) != monitor);
        self.set_clip_output(local)?;
        let ears = self.clip_output.as_ref().or(self.monitor.as_ref());
        // A preview stays on the monitor when there is one, so callers do not
        // hear it.
        let preview = clip.slot.is_none();
        let mut sinks = vec![];
        for (output, side) in [(Some(&self.out), false), (ears, true)] {
            let Some(output) = output else { continue };
            if preview && !side && ears.is_some() {
                continue;
            }
            let sink = output.sink();
            sink.pause();
            match &clip.decoded {
                Some(clip) => sink.append(clip.clone()),
                None => sink.append(Decoder::new(BufReader::new(File::open(clip.path)?))?),
            }
            sinks.push((sink, side));
        }
        if preview || !clip.overlap {
            self.sounds.clear();
        }
        self.sounds.retain(|s| s.slot.is_some());
        if self.sounds.len() >= MAX_SOUNDS {
            self.sounds.remove(0);
        }
        self.sounds.push(Sound {
            slot: clip.slot,
            sinks,
        });
        self.volumes(level);
        self.sounds.last().unwrap().sinks.iter().for_each(|(s, _)| s.play());
        Ok(())
    }
    pub fn volumes(&self, level: impl Fn(Option<usize>) -> (f32, usize)) {
        for sound in &self.sounds {
            let (volume, monitor) = level(sound.slot);
            for (sink, side) in &sound.sinks {
                let own = if *side { monitor as f32 / 100. } else { 1. };
                sink.set_volume(volume / 100. * own)
            }
        }
    }
    pub fn paused(&self) -> bool {
        let mut all = self.sounds.iter().flat_map(|s| &s.sinks).peekable();
        all.peek().is_some() && all.all(|(s, _)| s.is_paused())
    }
    /// Pauses everything, or resumes everything once all of it is paused.
    pub fn toggle_pause(&self) {
        let resume = self.paused();
        for (sink, _) in self.sounds.iter().flat_map(|s| &s.sinks) {
            if resume {
                sink.play()
            } else {
                sink.pause()
            }
        }
    }
    pub fn stop(&mut self) {
        self.sounds.clear()
    }
    pub fn stop_slot(&mut self, slot: usize) {
        self.sounds.retain(|s| s.slot != Some(slot))
    }
    /// Forgets clips that ended. Returns true when there were any.
    pub fn sweep(&mut self) -> bool {
        let before = self.sounds.len();
        self.sounds.retain(Sound::running);
        self.sounds.len() != before
    }
    pub fn playing(&self) -> bool {
        self.sounds.iter().any(Sound::running)
    }
    /// None asks for the library preview.
    pub fn sounding(&self, slot: Option<usize>) -> bool {
        self.sounds.iter().any(|s| s.slot == slot && s.running())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn voice(rx: rtrb::Consumer<f32>, ctrl: &Arc<Controls>) -> Voice {
        Voice {
            flow: Flow::new(rx, 48000, 48000),
            copy: None,
            ctrl: ctrl.clone(),
            fx: Fx::new(48000),
            custom: ctrl.custom.player(48000.),
            room: crate::vocoder::Reverb::new(48000.0),
            phase: 0.,
            rate: 48000,
        }
    }
    #[test]
    fn synthetic_mic_gain_and_recovery() {
        let (mut tx, rx) = rtrb::RingBuffer::new(12000);
        let ctrl = Arc::new(Controls::default());
        ctrl.bypass.store(true, Relaxed);
        ctrl.gain.store(50, Relaxed);
        let mut voice = voice(rx, &ctrl);
        let mut run = |x: f32, n: usize| {
            let mut last = 0.;
            for _ in 0..n / 480 {
                for _ in 0..480 {
                    let _ = tx.push(x);
                }
                last = voice.by_ref().take(480).last().unwrap();
            }
            last
        };
        assert!((run(0.8, 9600) - 0.4).abs() < 0.001);
        ctrl.gain.store(100, Relaxed);
        assert!((run(-0.6, 9600) + 0.6).abs() < 0.001);
        assert!(voice.by_ref().take(9600).last().unwrap().abs() < 0.001);
    }
    #[test]
    fn custom_voice_replaces_the_effect() {
        use crate::{rack::Patch, voice::Voice as Custom};
        let (mut tx, rx) = rtrb::RingBuffer::new(12000);
        let ctrl = Arc::new(Controls::default());
        ctrl.gain.store(100, Relaxed);
        let mut source = voice(rx, &ctrl);
        for (control, v) in ctrl.tone.iter().zip(dsp::defaults(0)) {
            control.store(v, Relaxed);
        }
        let mut run = || {
            let mut last = 0.;
            for _ in 0..20 {
                for _ in 0..480 {
                    let _ = tx.push(0.4);
                }
                last = source.by_ref().take(480).last().unwrap();
            }
            last
        };
        let mut custom = Custom::new("A".into(), 1);
        custom.gain = -20.;
        ctrl.custom.send(Some(Patch::new(&custom)));
        run();
        let natural = run();
        ctrl.effect.store(dsp::CUSTOM, Relaxed);
        run();
        assert!((run() - 0.04).abs() < 0.001 && natural > 0.3);
        ctrl.effect.store(0, Relaxed);
        run();
        assert!(run() > 0.3);
    }
    #[test]
    fn mute_and_bleep_replace_the_microphone() {
        let (mut tx, rx) = rtrb::RingBuffer::new(12000);
        let ctrl = Arc::new(Controls::default());
        ctrl.gain.store(100, Relaxed);
        ctrl.bypass.store(true, Relaxed);
        let mut source = voice(rx, &ctrl);
        for _ in 0..4000 {
            tx.push(0.8).unwrap();
        }
        assert!(source.by_ref().take(2400).last().unwrap() > 0.7);
        ctrl.muted.store(true, Relaxed);
        assert!(source.by_ref().take(480).all(|v| v == 0.));
        ctrl.bleep.store(true, Relaxed);
        let tone: Vec<_> = source.by_ref().take(480).collect();
        assert!(tone.iter().all(|v| v.abs() <= 0.151));
        assert!(tone.iter().any(|v| *v < -0.14));
        ctrl.bleep.store(false, Relaxed);
        assert_eq!(source.next(), Some(0.));
        ctrl.muted.store(false, Relaxed);
        assert!(source.next().unwrap() > 0.7);
    }
    #[test]
    fn pulse_is_silent_and_never_ends() {
        let mut beat = Beat::default();
        let (add, mut mix) = rodio::dynamic_mixer::mixer::<f32>(2, 48000);
        add.add(Pulse(beat.count.clone()));
        for _ in 0..20 {
            assert!(mix.by_ref().take(28800).all(|v| v == 0.));
            assert!(!beat.stopped());
        }
        assert!(mix.next().is_some());
        assert!((0..8).any(|_| beat.stopped()));
    }
    #[test]
    fn one_sided_stereo_keeps_its_volume() {
        let mut mono = Mono { power: vec![0.; 2] };
        let wave = |i: usize| (i as f32 * 0.05).sin() * 0.5;
        for i in 0..9600 {
            let got = mono.join([wave(i), 0.].into_iter());
            assert!((got - wave(i)).abs() < 1e-6, "{i}");
        }
        let last = (0..48000)
            .map(|i| mono.join([wave(i), wave(i)].into_iter()))
            .last();
        assert!((last.unwrap() - wave(47999)).abs() < 1e-6);
    }
    #[test]
    fn monitor_hears_the_processed_voice() {
        let (mut tx, rx) = rtrb::RingBuffer::new(12000);
        let (copy, tap) = rtrb::RingBuffer::new(12000);
        let ctrl = Arc::new(Controls::default());
        ctrl.bypass.store(true, Relaxed);
        ctrl.gain.store(100, Relaxed);
        ctrl.monitor.store(50, Relaxed);
        let mut voice = voice(rx, &ctrl);
        voice.copy = Some(copy);
        let mut tap = Tap {
            flow: Flow::new(tap, 48000, 48000),
            ctrl: ctrl.clone(),
            rate: 48000,
        };
        let mut run = || {
            (0..9600)
                .map(|_| {
                    let _ = tx.push(0.8);
                    voice.next();
                    tap.next().unwrap()
                })
                .last()
                .unwrap()
        };
        assert_eq!(run(), 0., "own voice is off by default");
        ctrl.hear.store(true, Relaxed);
        assert!((run() - 0.4).abs() < 0.001);
    }
    #[test]
    #[ignore = "Needs two real output devices, plays silence"]
    fn plays_on_two_real_devices() {
        let main = default_name(false).unwrap();
        let other = devices(false)
            .into_iter()
            .find(|n| *n != main && !crate::devices::is_virtual(n))
            .unwrap();
        let file =
            std::env::temp_dir().join(format!("voicerust-silence-{}.wav", std::process::id()));
        let mut wav = b"RIFF\x64\x56\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data\x40\x56\0\0".to_vec();
        wav.resize(44 + 22080, 0);
        std::fs::write(&file, wav).unwrap();
        println!("{main} + {other}");
        let mut a = Audio::open(&main, Some(&other)).unwrap();
        assert_eq!(a.note, None);
        let clip = |slot, overlap| Play {
            slot,
            path: &file,
            decoded: None,
            overlap,
            local: None,
        };
        let level = |_: Option<usize>| (50., 50);
        a.play(clip(Some(0), false), level).unwrap();
        assert_eq!(a.sounds[0].sinks.len(), 2);
        std::thread::sleep(std::time::Duration::from_millis(1200));
        for (s, side) in &a.sounds[0].sinks {
            assert!(s.empty(), "monitor {side} did not play");
        }
        assert!(!a.playing() && a.sweep() && !a.sweep());
        // One after the other, then together.
        a.play(clip(Some(0), false), level).unwrap();
        a.play(clip(Some(1), false), level).unwrap();
        assert!(!a.sounding(Some(0)) && a.sounding(Some(1)));
        a.play(clip(Some(2), true), level).unwrap();
        a.play(clip(Some(2), true), level).unwrap();
        assert!(a.sounding(Some(1)) && a.sounding(Some(2)) && a.sounds.len() == 3);
        a.volumes(|slot| (slot.unwrap() as f32 * 10., 50));
        let volume = |a: &Audio, i: usize| [0, 1].map(|n| a.sounds[i].sinks[n].0.volume());
        assert_eq!((volume(&a, 0), volume(&a, 1)), ([0.1, 0.05], [0.2, 0.1]));
        a.toggle_pause();
        assert!(a.paused());
        a.play(clip(Some(3), true), level).unwrap();
        assert!(!a.paused(), "a new clip plays next to paused ones");
        a.toggle_pause();
        assert!(a.paused());
        a.toggle_pause();
        a.stop_slot(2);
        assert!(!a.sounding(Some(2)) && a.sounding(Some(1)) && a.sounding(Some(3)));
        for i in 0..20 {
            a.play(clip(Some(i), true), level).unwrap();
        }
        assert!(a.sounds.len() == MAX_SOUNDS && !a.sounding(Some(3)) && a.sounding(Some(4)));
        a.play(clip(None, true), level).unwrap();
        assert!(
            a.sounds.len() == 1 && a.sounds[0].sinks.len() == 1 && a.sounds[0].sinks[0].1,
            "preview leaked to the main output"
        );
        a.play(clip(Some(0), true), level).unwrap();
        assert!(!a.sounding(None) && a.sounds.len() == 1);
        for _ in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert_eq!(a.check(), None, "a working device counts as gone");
        }
        assert_eq!(a.main(), main);
        a.drop_monitor();
        assert!(!a.monitored() && a.sounds.iter().all(|s| s.sinks.iter().all(|k| !k.1)));
        let same = Audio::open(&main, Some(&main)).unwrap();
        assert!(same.monitor.is_none() && same.note.is_some());
        let gone = Audio::open(&main, Some("tidak ada")).unwrap();
        assert!(gone.monitor.is_none() && gone.note.is_some());
        std::fs::remove_file(file).unwrap();
    }
    #[test]
    fn all_effects_finite_at_common_rates() {
        for rate in [16000, 44100, 48000, 96000] {
            let mut fx = Fx::new(rate);
            for id in 0..crate::dsp::NAMES.len() {
                for i in 0..rate {
                    assert!(fx.tick((i as f32 * 0.023).sin(), id).is_finite());
                }
            }
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "Opens every real output device, plays silence"]
fn every_mac_output_plays() {
    let outputs = devices(false);
    println!("{outputs:?}");
    assert!(!outputs.is_empty());
    for name in &outputs {
        let audio = Audio::open(name, None).expect(name);
        let sink = audio.out.sink();
        let silence = vec![0f32; 9600];
        sink.append(rodio::buffer::SamplesBuffer::new(1, 48000, silence));
        let start = std::time::Instant::now();
        while !sink.empty() {
            assert!(start.elapsed().as_secs() < 5, "{name} does not play");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        println!("{name}: {} ms", start.elapsed().as_millis());
    }
}

#[cfg(test)]
#[test]
#[ignore = "Requires the renamed VB-Audio playback devices"]
fn renamed_windows_lines() {
    let outputs = devices(false);
    let line = crate::devices::cable(&outputs).expect("stereo playback");
    println!("Stereo: {line}, default: {:?}", default_name(false));
    assert!(line.starts_with(crate::devices::LINE));
    assert!(outputs
        .iter()
        .any(|n| n.starts_with(crate::devices::LINE_MULTI)));
    assert!(!crate::devices::needs_line_names(&outputs));
    assert!(device(false, line).is_ok());
}
