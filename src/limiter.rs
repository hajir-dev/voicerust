//! Keeps the sum of the voice and all clips within the range of the device.
use rodio::Source;
use std::time::Duration;
/// Seconds until the volume is mostly back after a loud moment.
const RELEASE: f32 = 0.12;
/// Seconds to wait before that. The volume then stays put within one wave, which
/// would otherwise change its shape.
const HOLD: f32 = 0.01;
/// Turns down at once and comes back slowly. Anything that fits passes
/// unchanged, so a single voice or clip sounds exactly as before.
pub struct Limiter<S> {
    source: S,
    frame: Vec<f32>,
    at: usize,
    gain: f32,
    glide: f32,
    hold: usize,
    rest: usize,
}
impl<S: Source<Item = f32>> Limiter<S> {
    pub fn new(source: S) -> Self {
        let channels = source.channels().max(1) as usize;
        Self {
            hold: (HOLD * source.sample_rate() as f32) as usize,
            rest: 0,
            glide: 1. - (-1. / (RELEASE * source.sample_rate() as f32)).exp(),
            source,
            frame: vec![0.; channels],
            at: channels,
            gain: 1.,
        }
    }
}
impl<S: Source<Item = f32>> Iterator for Limiter<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at == self.frame.len() {
            // All channels share one gain, otherwise the sound would move sideways.
            let mut peak = 0f32;
            for slot in &mut self.frame {
                let x = self.source.next()?;
                *slot = if x.is_finite() { x } else { 0. };
                peak = peak.max(slot.abs());
            }
            if self.rest > 0 {
                self.rest -= 1;
            } else {
                self.gain += (1. - self.gain) * self.glide;
                // The last steps would be too small for the number format.
                if 1. - self.gain < 1e-3 {
                    self.gain = 1.;
                }
            }
            if peak * self.gain > 1. {
                self.gain = 1. / peak;
            }
            if self.gain < 1. && peak * self.gain > 0.98 {
                self.rest = self.hold;
            }
            self.at = 0;
        }
        let y = (self.frame[self.at] * self.gain).clamp(-1., 1.);
        self.at += 1;
        Some(y)
    }
}
impl<S: Source<Item = f32>> Source for Limiter<S> {
    fn channels(&self) -> u16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;
    fn limit(channels: u16, data: Vec<f32>) -> Vec<f32> {
        Limiter::new(SamplesBuffer::new(channels, 48000, data)).collect()
    }
    fn wave(size: f32, count: usize) -> Vec<f32> {
        (0..count).map(|i| (i as f32 * 0.02).sin() * size).collect()
    }
    #[test]
    fn what_fits_is_not_touched() {
        let x = wave(1., 48000);
        assert_eq!(limit(1, x.clone()), x);
        assert_eq!(limit(2, x.clone()), x);
    }
    #[test]
    fn many_loud_clips_stay_clean() {
        let y = limit(1, wave(8., 48000));
        assert!(y.iter().all(|v| v.abs() <= 1.));
        // Clipping would flatten the wave. Compare its shape after the start.
        let (x, y) = (&wave(1., 48000)[9600..], &y[9600..]);
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let same = dot(x, y) / (dot(x, x) * dot(y, y)).sqrt();
        assert!(same > 0.999, "{same}");
        assert!(y.iter().fold(0f32, |m, v| m.max(v.abs())) > 0.95);
    }
    #[test]
    fn volume_returns_and_sides_keep_their_balance() {
        let mut x = vec![];
        for i in 0..96000 {
            let size = if i < 4800 { 4. } else { 0.4 };
            x.extend([size, size * -0.5]);
        }
        let y = limit(2, x);
        assert!(y.chunks(2).all(|f| (f[0] * -0.5 - f[1]).abs() < 1e-6));
        assert!(y[4800 * 2 + 10] < 0.2);
        assert_eq!(y[95999 * 2], 0.4);
    }
    #[test]
    fn broken_samples_are_silent() {
        assert_eq!(limit(1, vec![f32::NAN, 0.5, f32::INFINITY, 0.5]), [0., 0.5, 0., 0.5]);
    }
}
