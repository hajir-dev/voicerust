//! Renders a clip through every voice effect and reports level and speed.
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
    println!("{:<12}{:>8}{:>8}{:>10}", "effect", "dB", "peak", "x speed");
    for (id, name) in dsp::NAMES.iter().enumerate() {
        let mut fx = dsp::Fx::new(rate);
        let tone = dsp::defaults(id);
        let start = Instant::now();
        let wet: Vec<f32> = dry.iter().map(|&x| fx.process(x, id, tone)).collect();
        let speed = dry.len() as f32 / rate as f32 / start.elapsed().as_secs_f32();
        let peak = wet.iter().fold(0f32, |m, x| m.max(x.abs()));
        println!(
            "{name:<12}{:>8.1}{peak:>8.2}{speed:>10.0}",
            20. * (rms(&wet) / rms(&dry)).log10()
        );
        save(&Path::new(out).join(format!("{:02}-{name}.wav", id + 1)), rate, &wet)?;
    }
    Ok(())
}
