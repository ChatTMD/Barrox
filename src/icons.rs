use crate::draw::{Canvas, Rect};

// The caption, tabs, theme selector and action buttons all use a 16 DIP icon.
const ICON_STROKE: f32 = 1.55;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Photo,
    Video,
    Sun,
    Moon,
    Settings,
    Apply,
    Cancel,
    Pick,
    Reset,
    Update,
    Open,
    Clear,
    Back,
}

impl Icon {
    fn label_metrics(self, text: &str) -> (f32, f32, f32) {
        let (size, gap) = match self {
            Self::Photo | Self::Video | Self::Sun | Self::Moon => (13., 5.),
            Self::Update => (13., 6.),
            Self::Apply | Self::Cancel | Self::Back => (15., 7.),
            _ => (14., 7.),
        };
        let prefix = 16. + gap;
        let width: f32 = text
            .chars()
            .map(|ch| if ch.is_ascii() { 7. } else { size })
            .sum();
        (size, prefix, prefix + width)
    }
    pub fn label_width(self, text: &str) -> f32 {
        self.label_metrics(text).2
    }
    // Center the mark and its label as a single unit.
    pub fn label(self, c: &Canvas, [x, y, w, h]: Rect, text: &str, color: u32, bold: bool) {
        let (size, prefix, content) = self.label_metrics(text);
        let left = x + ((w - content) * 0.5).round().max(3.);
        self.draw(c, left, y + (h - 16.) / 2., 16., color);
        c.text(
            [x + prefix, y, w - prefix, h],
            text,
            size,
            color,
            bold,
            true,
        );
    }

    pub fn draw(self, c: &Canvas, x: f32, y: f32, size: f32, color: u32) {
        let scale = size / 16.;
        let stroke = ICON_STROKE * scale;
        let line = |a: f32, b: f32, d: f32, e: f32| {
            c.lines(
                &[
                    (x + a * scale, y + b * scale),
                    (x + d * scale, y + e * scale),
                ],
                stroke,
                color,
            )
        };
        let arc = |a: f32, b: f32, r: f32, start: f32, sweep: f32| {
            c.arc(
                [
                    x + (a - r) * scale,
                    y + (b - r) * scale,
                    2. * r * scale,
                    2. * r * scale,
                ],
                start,
                sweep,
                stroke,
                color,
            )
        };
        match self {
            Self::Photo | Self::Video => {
                // Both the 22 px cards and 16 px tabs use this same drawing.
                let k = size / 22.;
                let point = |a: f32, b: f32| (x + a * k, y + b * k);
                let rect = |a: f32, b: f32, w: f32, h: f32| [x + a * k, y + b * k, w * k, h * k];
                if self == Self::Photo {
                    c.outline(rect(1., 2., 20., 18.), 3. * k, stroke, color);
                    c.pill(rect(13., 5., 4., 4.), color);
                    c.lines(
                        &[point(2., 16.), point(8., 10.), point(16., 19.)],
                        stroke,
                        color,
                    );
                } else {
                    c.outline(rect(1., 1., 20., 20.), 4. * k, stroke, color);
                    c.lines(&[point(1., 6.), point(21., 6.)], stroke, color);
                    for d in [5., 13.] {
                        c.lines(&[point(d, 1.), point(d + 3., 6.)], stroke, color);
                    }
                    c.lines(
                        &[
                            point(9., 10.5),
                            point(14.5, 13.5),
                            point(9., 16.5),
                            point(9., 10.5),
                        ],
                        stroke,
                        color,
                    );
                }
            }
            Self::Sun => {
                arc(8., 8., 3.2, 0., 360.);
                for i in 0..8 {
                    let (dy, dx) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    line(8. + 5.6 * dx, 8. + 5.6 * dy, 8. + 7. * dx, 8. + 7. * dy);
                }
            }
            Self::Moon => {
                arc(8., 8., 6.6, 10., 250.);
                arc(11.7, 4.3, 5.6, 210., -150.);
            }
            Self::Settings => {
                for (a, b) in [(5.5, 4.5), (10.5, 11.5)] {
                    line(1.5, b, a - 2., b);
                    line(a + 2., b, 14.5, b);
                    arc(a, b, 2., 0., 360.);
                }
            }
            Self::Update | Self::Apply | Self::Cancel => {
                arc(8., 8., 6.7, 0., 360.);
                if self == Self::Update {
                    line(8., 11.2, 8., 4.8);
                    line(5.3, 7.5, 8., 4.8);
                    line(8., 4.8, 10.7, 7.5);
                } else if self == Self::Apply {
                    line(4.9, 8., 7., 10.2);
                    line(7., 10.2, 11.3, 5.9);
                } else {
                    line(5.8, 5.8, 10.2, 10.2);
                    line(5.8, 10.2, 10.2, 5.8);
                }
            }
            Self::Pick | Self::Open => {
                line(1., 12., 1., 4.);
                arc(2.5, 4., 1.5, 180., 90.);
                line(2.5, 2.5, 6., 2.5);
                line(6., 2.5, 8., 4.5);
                line(8., 4.5, 13.5, 4.5);
                arc(13.5, 6., 1.5, 270., 90.);
                line(15., 6., 15., 12.);
                arc(13.5, 12., 1.5, 0., 90.);
                line(13.5, 13.5, 2.5, 13.5);
                arc(2.5, 12., 1.5, 90., 90.);
                if self == Self::Pick {
                    line(8., 7., 8., 11.);
                    line(6., 9., 10., 9.);
                } else {
                    line(1., 6.8, 15., 6.8);
                }
            }
            Self::Clear => {
                line(1.7, 4., 14.3, 4.);
                line(6., 1.5, 10., 1.5);
                line(3.4, 4., 4., 13.);
                line(12.6, 4., 12., 13.);
                arc(5.5, 13., 1.5, 90., 90.);
                arc(10.5, 13., 1.5, 0., 90.);
                line(5.5, 14.5, 10.5, 14.5);
                line(6.6, 7., 6.6, 11.);
                line(9.4, 7., 9.4, 11.);
            }
            Self::Reset => {
                arc(8., 8., 6., 145., -300.);
                line(2., 2., 2., 5.7);
                line(2., 5.7, 5.7, 5.7);
            }
            Self::Back => {
                line(1.5, 8., 14.5, 8.);
                line(1.5, 8., 7., 2.5);
                line(1.5, 8., 7., 13.5);
            }
        }
    }
}
