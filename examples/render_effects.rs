//! Renders a clip through every voice effect, every starting point of custom voices
//! and each of their effects alone, then reports level and speed.
//! cargo run --release --example render_effects -- input.wav output-folder
use rodio::Source;
use std::{fs::File, io::BufReader, path::Path, time::Instant};
#[allow(dead_code)]
#[path = "../src/dsp.rs"]
mod dsp;
#[path = "../src/vocoder.rs"]
mod vocoder;
#[path = "../src/clean.rs"]
mod clean;
#[allow(dead_code)]
#[path = "../src/filter.rs"]
mod filter;
/// Voices can store a shortcut, which has no meaning here. The real one needs the
/// keyboard of the system.
mod hotkey {
    #[derive(Clone, Copy, Debug, serde::Deserialize, PartialEq, serde::Serialize)]
    pub struct Key;
    impl Key {
        pub fn check(self) -> Result<Self, &'static str> {
            Ok(self)
        }
    }
}
#[allow(dead_code)]
#[path = "../src/rack/mod.rs"]
mod rack;
#[allow(dead_code)]
#[path = "../src/voice.rs"]
mod voice;
fn save(path: &Path, rate: u32, samples: &[f32]) -> std::io::Result<()> {
    let size = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(size as usize + 44);
    b.extend(b"RIFF");
    b.extend((36 + size).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend(size.to_le_bytes());
    for s in samples {
        b.extend(((s.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    std::fs::write(path, b)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [input, out] = args.as_slice() else {
        return Err("usage: render_effects input.wav output-folder".into());
    };
    let clip = rodio::Decoder::new(BufReader::new(File::open(input)?))?;
    let (rate, channels) = (clip.sample_rate(), clip.channels() as usize);
    let all: Vec<f32> = clip.convert_samples().collect();
    let dry: Vec<f32> = all
        .chunks_exact(channels)
        .map(|c| c.iter().sum::<f32>() / channels as f32)
        .collect();
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
    std::fs::create_dir_all(out)?;
    println!("{:<24}{:>8}{:>8}{:>10}", "effect", "dB", "peak", "x speed");
    let render = |name: &str, each: &mut dyn FnMut(f32) -> f32| {
        let start = Instant::now();
        let wet: Vec<f32> = dry.iter().map(|&x| each(x)).collect();
        let speed = dry.len() as f32 / rate as f32 / start.elapsed().as_secs_f32();
        let peak = wet.iter().fold(0f32, |m, x| m.max(x.abs()));
        println!(
            "{name:<24}{:>8.1}{peak:>8.2}{speed:>10.0}",
            20. * (rms(&wet) / rms(&dry)).log10()
        );
        save(&Path::new(out).join(format!("{name}.wav")), rate, &wet)
    };
    for (id, name) in dsp::NAMES.iter().enumerate().filter(|(id, _)| *id != dsp::RETIRED) {
        let mut fx = dsp::Fx::new(rate);
        let tone = dsp::defaults(id);
        render(&format!("{:02}-{name}", id + 1), &mut |x| fx.process(x, id, tone))?;
    }
    for (i, ((name, _), _, macros)) in voice::PRESETS.into_iter().enumerate() {
        let mut v = voice::Voice::new(name.into(), 1);
        v.simple.macros = macros;
        let mut rack = rack::Rack::new(&rack::Patch::new(&v), rate as f32);
        render(&format!("voice-{:02}-{name}", i + 1), &mut |x| rack.tick(x))?;
    }
    for kind in voice::Kind::ALL {
        let mut v = voice::Voice::new("-".into(), 1);
        v.advanced = true;
        v.chain = vec![voice::Block::new(kind)];
        let mut rack = rack::Rack::new(&rack::Patch::new(&v), rate as f32);
        render(&format!("effect-{kind:?}"), &mut |x| rack.tick(x))?;
    }
    Ok(())
}
