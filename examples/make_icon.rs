//! Rebuilds assets/voicerust.ico and assets/logo.png from the SVG sources.
//! cargo run --release --example make_icon
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::Tree,
};
fn render(svg: &str, side: u32) -> Vec<u8> {
    let tree = Tree::from_str(svg, &Default::default(), &Default::default()).unwrap();
    let mut pix = Pixmap::new(side, side).unwrap();
    let k = side as f32 / tree.size().width();
    resvg::render(&tree, Transform::from_scale(k, k), &mut pix.as_mut());
    pix.pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}
fn png(rgba: &[u8], side: u32) -> Vec<u8> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, side, side);
    e.set_color(png::ColorType::Rgba);
    let mut w = e.write_header().unwrap();
    w.write_image_data(rgba).unwrap();
    w.finish().unwrap();
    out
}
fn bitmap(rgba: &[u8], side: u32) -> Vec<u8> {
    let mut b = vec![];
    for v in [40, side, side * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        b.extend(v.to_le_bytes());
    }
    for row in rgba.chunks_exact(side as usize * 4).rev() {
        for p in row.chunks_exact(4) {
            b.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    // Transparency comes from alpha, so the legacy mask stays empty.
    b.resize(b.len() + (side.div_ceil(32) * 4 * side) as usize, 0);
    b
}
fn main() -> std::io::Result<()> {
    let large = std::fs::read_to_string("assets/logo.svg")?;
    let small = std::fs::read_to_string("assets/logo-small.svg")?;
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
    let images: Vec<_> = sizes
        .iter()
        .map(|&s| {
            let rgba = render(if s <= 24 { &small } else { &large }, s);
            if s < 128 {
                bitmap(&rgba, s)
            } else {
                png(&rgba, s)
            }
        })
        .collect();
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, i) in sizes.iter().zip(&images) {
        ico.extend([*s as u8, *s as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((i.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += i.len() as u32;
    }
    ico.extend(images.concat());
    std::fs::write("assets/voicerust.ico", ico)?;
    std::fs::write("assets/logo.png", png(&render(&large, 512), 512))
}
