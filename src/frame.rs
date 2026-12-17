//! Premultiplied BGRA window surface. Only the outside rim and corners
//! need a distance calculation, even during hover animations.
use crate::panel::{HEIGHT, WIDTH};
use windows_sys::Win32::Foundation::SIZE;

pub const PAD: f32 = 24.;
const RADIUS: f32 = 16.;
const DROP: f32 = 4.;
const BLUR: f32 = 19.;

pub fn local(x: i32, y: i32, dpi: u32) -> (f32, f32) {
    let scale = dpi as f32 / 96.;
    (x as f32 / scale - PAD, y as f32 / scale - PAD)
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub width: f32,
    pub height: f32,
}
pub const MAIN: Shape = Shape {
    width: WIDTH as f32,
    height: HEIGHT as f32,
};

impl Shape {
    pub fn size(self, dpi: u32) -> SIZE {
        let scale = dpi as f32 / 96.;
        SIZE {
            cx: ((self.width + 2. * PAD) * scale).round() as i32,
            cy: ((self.height + 2. * PAD) * scale).round() as i32,
        }
    }

    // Signed distance from a point to the rounded rectangle in logical pixels.
    fn distance(self, x: f32, y: f32) -> f32 {
        let dx = RADIUS - x.min(self.width - x);
        let dy = RADIUS - y.min(self.height - y);
        if dx <= 0. || dy <= 0. {
            dx.max(dy) - RADIUS
        } else {
            (dx * dx + dy * dy).sqrt() - RADIUS
        }
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        self.distance(x, y) <= 0.
    }

    fn edge(self, rgb: u32, x: f32, y: f32, scale: f32) -> u32 {
        let coverage = (0.5 - self.distance(x, y) * scale).clamp(0., 1.);
        if coverage >= 1. {
            return rgb | 0xff000000;
        }
        let falloff = (1. - self.distance(x, y - DROP) / BLUR).clamp(0., 1.);
        let shadow = 0.40 * falloff * falloff;
        let alpha = (255. * (coverage + shadow * (1. - coverage))).round() as u32;
        let tint = |shift: u32| (((rgb >> shift & 255) as f32 * coverage).round() as u32) << shift;
        (alpha << 24) | tint(16) | tint(8) | tint(0)
    }

    pub fn composite(self, pixels: &mut [u32], width: usize, scale: f32) {
        let rim = ((PAD + RADIUS) * scale).ceil() as usize + 1;
        for (row_idx, row) in pixels.chunks_exact_mut(width).enumerate() {
            let y = (row_idx as f32 + 0.5) / scale - PAD;
            // GDI drawing does not guarantee the alpha channel on an opaque DC.
            let has_middle = (RADIUS..self.height - RADIUS).contains(&y) && width > 2 * rim;
            let border = if has_middle { rim } else { width };
            for (i, pixel) in row[..border].iter_mut().enumerate() {
                *pixel = self.edge(*pixel, (i as f32 + 0.5) / scale - PAD, y, scale);
            }
            if has_middle {
                for pixel in &mut row[rim..width - rim] {
                    *pixel |= 0xff000000;
                }
                for (i, pixel) in row[width - rim..].iter_mut().enumerate() {
                    *pixel = self.edge(
                        *pixel,
                        ((width - rim + i) as f32 + 0.5) / scale - PAD,
                        y,
                        scale,
                    );
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shadow_stays_outside_content_at_multiple_scales() {
        for dpi in [96, 120, 144, 192] {
            let scale = dpi as f32 / 96.;
            let SIZE { cx, cy } = MAIN.size(dpi);
            let mut pixels = vec![0x00111315; (cx * cy) as usize];
            MAIN.composite(&mut pixels, cx as usize, scale);
            let pixel = |x: i32, y: i32| pixels[(y * cx + x) as usize];
            let pad = (PAD * scale) as i32;
            assert_eq!(pixel(cx / 2, cy / 2), 0xff111315);
            assert_eq!(pixel(cx / 2, 0), 0);
            assert_eq!(pixel(cx / 2, cy - 1), 0);
            assert!(pixel(pad, pad) >> 24 < 255);
            assert!(pixel(cx / 2, cy - pad + 1) >> 24 > pixel(cx / 2, pad - 2) >> 24);
            assert!(!MAIN.contains(0., 0.));
            assert!(MAIN.contains(10., 10.));
            assert_eq!(local(pad, pad, dpi), (0., 0.));
        }
    }
}
