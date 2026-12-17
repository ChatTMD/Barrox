//! Labeled checkbox. Only the square animates, so the label and hit area stay fixed.
use crate::{
    draw::{Canvas, Rect},
    hover::Fade,
    theme::{mix, Palette},
};
use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(340);
const SIDE: f32 = 16.;
const GAP: f32 = 8.;
const FONT: f32 = 14.;

pub struct Checkbox {
    checked: bool,
    progress: Fade,
}

impl Checkbox {
    pub fn new(checked: bool) -> Self {
        let t = checked as u8 as f32;
        Self {
            checked,
            progress: Fade::new(t, t, Instant::now(), Duration::ZERO),
        }
    }

    pub fn checked(&self) -> bool {
        self.checked
    }

    pub fn set_checked(&mut self, checked: bool, now: Instant) {
        if self.checked == checked {
            return;
        }
        let from = self.progress.value(now);
        let to = checked as u8 as f32;
        self.checked = checked;
        self.progress = Fade::new(
            from,
            to,
            now,
            DURATION.mul_f64(f64::from((to - from).abs())),
        );
    }

    pub fn running(&self, now: Instant) -> bool {
        self.progress.running(now)
    }

    pub fn paint(
        &self,
        c: &Canvas,
        [x, y, w, h]: Rect,
        label: &str,
        palette: &Palette,
        hover: f32,
    ) {
        let t = self.progress.value(Instant::now());
        let accent = palette.accent[0];
        let prefix = SIDE + GAP;
        let left = x + (w - prefix - label.chars().count() as f32 * FONT) * 0.5;
        let (cx, cy) = (left + SIDE * 0.5, y + h * 0.5);
        // A small compression and rebound, independent of the forward pen travel.
        let pulse = 4. * t * (1. - t);
        let scale = 1. + 0.04 * hover + 0.24 * pulse * (2. * t - 1.);
        let side = (SIDE - 1.5) * scale;
        let square = [cx - side * 0.5, cy - side * 0.5, side, side];
        let fill = (t / 0.36).min(1.);
        let border = mix(palette.muted, accent, hover.max(fill));
        if fill > 0. {
            c.box_at(square, 3.5 * scale, mix(palette.bg, accent, fill));
        }
        c.outline(square, 3.5 * scale, 1.5, border);

        let travel = ((t - 0.18) / 0.82).clamp(0., 1.);
        if travel > 0. {
            let points = check_path(travel).map(|(dx, dy)| (cx + dx * scale, cy + dy * scale));
            let count = if points[1] == points[2] { 2 } else { 3 };
            c.lines(
                &points[..count],
                1.85 * (travel * 10.).min(1.),
                palette.card,
            );
        }
        c.text(
            [x + prefix, y, w - prefix, h],
            label,
            FONT,
            mix(palette.text, accent, t.max(0.35 * hover)),
            false,
            true,
        );
    }
}

// Both strokes are 45 degrees. Horizontal travel is proportional to the length
// drawn, so the pen rounds the bend without stopping or starting a second stroke.
fn check_path(progress: f32) -> [(f32, f32); 3] {
    let distance = progress.clamp(0., 1.) * 8.5;
    let down = distance.min(3.);
    let up = distance - down;
    let elbow = (-4.25 + down, -0.25 + down);
    [(-4.25, -0.25), elbow, (elbow.0 + up, elbow.1 - up)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_is_drawn_from_left_through_the_elbow() {
        let start = check_path(0.);
        assert_eq!(start[0], start[2]);
        let first = check_path(0.25);
        assert_eq!(first[1], first[2]);
        assert!(first[1].1 > first[0].1);
        let end = check_path(1.);
        assert_eq!(end, [(-4.25, -0.25), (-1.25, 2.75), (4.25, -2.75)]);
        for step in 0..=100 {
            let t = step as f32 / 100.;
            let [a, b, tip] = check_path(t);
            assert!((tip.0 - a.0 - 8.5 * t).abs() < 0.00001);
            assert!(a.0 <= b.0 && b.0 <= tip.0);
            assert!(a.1 <= b.1 && b.1 >= tip.1);
        }
    }

    #[test]
    fn restoring_is_immediate_and_reversal_starts_at_the_current_tip() {
        let mut checkbox = Checkbox::new(true);
        let start = Instant::now();
        assert!(!checkbox.running(start));
        assert_eq!(checkbox.progress.value(start), 1.);
        checkbox.set_checked(false, start);
        let mid = start + DURATION / 2;
        let t = checkbox.progress.value(mid);
        assert_eq!(t, 0.5);
        checkbox.set_checked(true, mid);
        assert_eq!(checkbox.progress.value(mid), t);
        assert_eq!(checkbox.progress.value(start + DURATION), 1.);
        assert!(!checkbox.running(start + DURATION));
    }
}
