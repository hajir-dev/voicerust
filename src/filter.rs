//! Second-order filters shared by the Clean voice and custom voices.
use std::f32::consts::TAU;
#[derive(Clone, Copy, Default)]
pub struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}
#[derive(Clone, Copy)]
pub enum Shape {
    LowPass,
    HighPass,
    /// Passes its centre unchanged.
    BandPass,
    Notch,
    Peak(f32),
    LowShelf(f32),
    HighShelf(f32),
}
impl Filter {
    pub fn new(rate: f32, hz: f32, q: f32, shape: Shape) -> Self {
        let mut f = Self::default();
        f.set(rate, hz, q, shape);
        f
    }
    pub fn set(&mut self, rate: f32, hz: f32, q: f32, shape: Shape) {
        let (sin, cos) = (TAU * hz.min(rate * 0.45) / rate).sin_cos();
        let alpha = sin / (2. * q);
        let plain = [1. + alpha, -2. * cos, 1. - alpha];
        let (b, a) = match shape {
            Shape::LowPass => {
                let k = (1. - cos) / 2.;
                ([k, 2. * k, k], plain)
            }
            Shape::HighPass => {
                let k = (1. + cos) / 2.;
                ([k, -2. * k, k], plain)
            }
            Shape::BandPass => ([alpha, 0., -alpha], plain),
            Shape::Notch => ([1., -2. * cos, 1.], plain),
            Shape::Peak(db) => {
                let g = 10f32.powf(db / 40.);
                (
                    [1. + alpha * g, -2. * cos, 1. - alpha * g],
                    [1. + alpha / g, -2. * cos, 1. - alpha / g],
                )
            }
            Shape::LowShelf(db) | Shape::HighShelf(db) => {
                // Both shelves mirror each other.
                let s = if matches!(shape, Shape::LowShelf(_)) { -1. } else { 1. };
                let g = 10f32.powf(db / 40.);
                let r = 2. * g.sqrt() * alpha;
                let (p, m) = (g + 1., g - 1.);
                (
                    [
                        g * (p + s * m * cos + r),
                        -2. * s * g * (m + s * p * cos),
                        g * (p + s * m * cos - r),
                    ],
                    [
                        p - s * m * cos + r,
                        2. * s * (m - s * p * cos),
                        p - s * m * cos - r,
                    ],
                )
            }
        };
        self.b = b.map(|v| v / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }
    /// Takes over the sound of another filter and goes on without a click.
    pub fn take(&mut self, other: &Self) {
        self.b = other.b;
        self.a = other.a;
    }
    pub fn clear(&mut self) {
        self.z = [0.; 2];
    }
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
    /// How loud a steady tone comes out, 1 is unchanged.
    pub fn level(&self, rate: f32, hz: f32) -> f32 {
        let at = |c: [f32; 3]| {
            let w = TAU * hz / rate;
            let re = c[0] + c[1] * w.cos() + c[2] * (2. * w).cos();
            let im = c[1] * w.sin() + c[2] * (2. * w).sin();
            re.hypot(im)
        };
        at(self.b) / at([1., self.a[0], self.a[1]])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_do_what_they_say() {
        let level = |shape, hz| {
            let f = Filter::new(48000., 1000., 0.707, shape);
            let want = f.level(48000., hz);
            // The drawn curve has to match what is heard.
            let (mut f, mut top) = (f, 0f32);
            for i in 0..24000 {
                let y = f.run((TAU * hz * i as f32 / 48000.).sin());
                if i > 12000 {
                    top = top.max(y.abs());
                }
            }
            assert!((top - want).abs() < 0.03 * want.max(0.1), "{hz} {top} {want}");
            20. * want.log10()
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.4, "{a} {b}");
        near(level(Shape::LowPass, 100.), 0.);
        assert!(level(Shape::LowPass, 8000.) < -30.);
        near(level(Shape::HighPass, 9000.), 0.);
        assert!(level(Shape::HighPass, 100.) < -35.);
        near(level(Shape::BandPass, 1000.), 0.);
        assert!(level(Shape::Notch, 1010.) < -25.);
        near(level(Shape::Peak(9.), 1000.), 9.);
        near(level(Shape::LowShelf(8.), 60.), 8.);
        near(level(Shape::LowShelf(8.), 12000.), 0.);
        near(level(Shape::HighShelf(-7.), 12000.), -7.);
        near(level(Shape::HighShelf(-7.), 60.), 0.);
    }
}
