//! Voice icons, rendered in Blender by assets/icons/render.py.
macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        [$(include_bytes!(concat!("../assets/icons/", $name, ".png"))),*]
    };
}
/// In the order of `dsp::NAMES`.
static ICONS: [&[u8]; crate::dsp::NAMES.len()] = icons![
    "00-natural",
    "01-robot",
    "02-radio",
    "03-echo",
    "04-bass",
    "05-helium",
    "06-distortion",
    "07-monster",
    "08-chipmunk",
    "09-underwater",
    "10-cave",
    "11-alien",
    "12-whisper",
    "13-cyborg",
    "14-clean",
];
struct Image {
    side: usize,
    rgb: Vec<u8>,
}
fn decode(png: &[u8]) -> Option<Image> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .ok()?;
    let mut rgb = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgb).ok()?;
    let plain = info.color_type == png::ColorType::Rgb && info.bit_depth == png::BitDepth::Eight;
    (plain && info.width == info.height).then_some(Image {
        side: info.width as usize,
        rgb,
    })
}
/// Which source pixels cover each target pixel, and how much. Averaging all of
/// them keeps fine details calm when the picture gets smaller.
fn weights(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
    let step = from as f32 / to as f32;
    (0..to)
        .map(|i| {
            let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
            let (a, b) = if step < 1. {
                // Enlarging blends the two nearest pixels.
                let c = (a + b) / 2.;
                (c - 0.5, c + 0.5)
            } else {
                (a, b)
            };
            let mut w: Vec<_> = (a.floor().max(0.) as usize..(b.ceil() as usize).min(from))
                .map(|p| (p, (b.min(p as f32 + 1.) - a.max(p as f32)).max(0.)))
                .collect();
            let sum: f32 = w.iter().map(|w| w.1).sum();
            w.iter_mut().for_each(|w| w.1 /= sum);
            w
        })
        .collect()
}
/// Blue, green, red and an unused byte per pixel, as Windows expects.
pub fn make(index: usize, side: u32, background: u32) -> Vec<u8> {
    let [r, g, b, _] = background.to_le_bytes();
    let back = [b, g, r, 0];
    let n = side as usize;
    let mut out = back.repeat(n * n);
    let Some(image) = decode(ICONS[index]) else {
        return out;
    };
    // Leave a small margin for antialiasing.
    let (centre, radius) = (side as f32 / 2., side as f32 * 0.455);
    let size = (radius * 2.).ceil() as usize;
    let start = (n - size) / 2;
    let map = weights(image.side, size);

    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - centre, y as f32 + 0.5 - centre);
            let far = dx.hypot(dy);
            let at = &mut out[(y * n + x) * 4..][..4];
            let cover = (radius - far + 0.5).clamp(0., 1.);
            if cover > 0.
                && (start..start + size).contains(&x)
                && (start..start + size).contains(&y)
            {
                let mut sum = [0f32; 3];
                for &(sy, wy) in &map[y - start] {
                    for &(sx, wx) in &map[x - start] {
                        let p = &image.rgb[(sy * image.side + sx) * 3..][..3];
                        for (s, p) in sum.iter_mut().zip(p) {
                            *s += *p as f32 * wx * wy;
                        }
                    }
                }
                for (a, s) in at.iter_mut().zip([sum[2], sum[1], sum[0]]) {
                    let back = *a as f32;
                    *a = (back + (s - back) * cover).round() as u8;
                }
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_voice_has_its_own_picture() {
        let mut seen = std::collections::HashSet::new();
        for (icon, name) in ICONS.iter().zip(crate::dsp::NAMES) {
            let image = decode(icon).expect(name);
            assert!(image.side >= 200, "{name}");
            assert!(seen.insert(icon.to_vec()), "{name} repeats a picture");
        }
    }
    #[test]
    fn pictures_are_round_at_every_size() {
        for side in [40, 78, 117, 156, 300] {
            let p = make(4, side, 0x191919);
            assert_eq!(p.len(), (side * side * 4) as usize);
            assert_eq!(p[..3], [0x19; 3]);
            let middle = ((side / 2 * side + side / 2) * 4) as usize;
            assert_ne!(p[middle..middle + 3], [0x19; 3]);
        }
    }
    #[test]
    fn scaling_keeps_brightness() {
        for (from, to) in [(256, 71), (256, 256), (256, 400)] {
            for w in weights(from, to) {
                assert!((w.iter().map(|w| w.1).sum::<f32>() - 1.).abs() < 1e-4);
            }
        }
    }
}
