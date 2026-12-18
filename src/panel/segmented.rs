//! Two-option selectors share geometry, hit testing, label styling and motion.
//! Only the moving pill rebounds. The palette must never flash back at the end.
use super::{
    moving_pill, Action, Canvas, Icon, Mode, Motion, Palette, Panel, Rect, MEDIA_ICONS, TABS,
    THEMES,
};
use crate::{draw::pill_content, hover::Fade, theme::mix};
use std::time::{Duration, Instant};

const SLIDE: f32 = 0.36;
const FADE: Duration = Duration::from_millis(300);
pub(super) fn segment(track: Rect, index: usize) -> Rect {
    let [x, y, w, h] = pill_content(track);
    [x + index as f32 * w * 0.5, y, w * 0.5, h]
}
pub(super) fn indicator(track: Rect, progress: f32) -> Rect {
    let [x, y, w, h] = segment(track, 0);
    moving_pill([x, y, 2. * w, h], w, progress, 26.)
}

struct Item<T> {
    value: T,
    icon: Icon,
    label: &'static str,
    accent: usize,
}
pub(super) struct SegmentedControl<T> {
    track: Rect,
    items: [Item<T>; 2],
    action: fn(T) -> Action,
    slide: Motion,
    fade: Fade,
}

pub(super) fn formats(selected: usize) -> SegmentedControl<usize> {
    SegmentedControl::new(
        TABS,
        [
            Item {
                value: 0,
                icon: MEDIA_ICONS[0],
                label: "图片格式",
                accent: 0,
            },
            Item {
                value: 1,
                icon: MEDIA_ICONS[1],
                label: "视频格式",
                accent: 1,
            },
        ],
        Action::Tab,
        selected,
    )
}
pub(super) fn themes(selected: Mode) -> SegmentedControl<Mode> {
    SegmentedControl::new(
        THEMES,
        [
            Item {
                value: Mode::Light,
                icon: Icon::Sun,
                label: "浅色",
                accent: 0,
            },
            Item {
                value: Mode::Dark,
                icon: Icon::Moon,
                label: "深色",
                accent: 0,
            },
        ],
        Action::Theme,
        selected,
    )
}

impl<T: Copy + Eq> SegmentedControl<T> {
    fn new(track: Rect, items: [Item<T>; 2], action: fn(T) -> Action, selected: T) -> Self {
        let pos = if items[1].value == selected { 1. } else { 0. };
        Self {
            track,
            items,
            action,
            slide: Motion::new(pos, SLIDE),
            fade: Fade::new(pos, pos, Instant::now(), Duration::ZERO),
        }
    }
    pub(super) fn selected(&self) -> T {
        self.items[self.slide.to as usize].value
    }
    pub(super) fn select(&mut self, value: T, now: Instant) {
        if value == self.selected() {
            return;
        }
        let Some(index) = self.items.iter().position(|item| item.value == value) else {
            return;
        };
        let from = self.fade.value(now);
        let to = index as f32;
        self.slide.set_at(to, now);
        self.fade = Fade::new(from, to, now, FADE.mul_f64(f64::from((to - from).abs())));
    }
    pub(super) fn position(&self, now: Instant) -> f32 {
        self.fade.value(now)
    }
    pub(super) fn running(&self, now: Instant) -> bool {
        self.slide.running_at(now) || self.fade.running(now)
    }
    pub(super) fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.items.iter().enumerate().find_map(|(i, item)| {
            let [l, t, w, h] = segment(self.track, i);
            ((l..l + w).contains(&x) && (t..t + h).contains(&y)).then(|| (self.action)(item.value))
        })
    }
    pub(super) fn paint(
        &self,
        panel: &Panel,
        c: &Canvas,
        palette: &Palette,
        background: u32,
        now: Instant,
    ) {
        let t = self.position(now);
        c.pill(self.track, background);
        let tint = mix(
            palette.tint[self.items[0].accent],
            palette.tint[self.items[1].accent],
            t,
        );
        c.pill(indicator(self.track, self.slide.value_at(now)), tint);
        for (i, item) in self.items.iter().enumerate() {
            let rect = segment(self.track, i);
            panel.feedback(c, palette, rect, (self.action)(item.value));
            let weight = 1. - (t - i as f32).abs();
            let color = mix(palette.muted, palette.accent[item.accent], weight);
            item.icon.label(c, rect, item.label, color, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_selectors_restore_slide_and_reverse_identically() {
        for (index, first, other) in [(0, Mode::Light, Mode::Dark), (1, Mode::Dark, Mode::Light)] {
            let mut a = formats(index);
            let mut b = themes(first);
            let start = Instant::now();
            assert_eq!(b.position(start), first.position());
            assert!(!a.running(start) && !b.running(start));
            a.select(1 - index, start);
            b.select(other, start);
            for ms in [0, 108, 150, 216, 288, 360] {
                let now = start + Duration::from_millis(ms);
                assert_eq!(a.slide.value_at(now), b.slide.value_at(now));
                assert_eq!(a.position(now), b.position(now));
                assert_eq!(a.running(now), b.running(now));
            }
            let mid = start + FADE / 2;
            assert_eq!(b.position(mid), 0.5);
            let before = b.slide.value_at(mid);
            a.select(index, mid);
            b.select(first, mid);
            assert_eq!(b.slide.value_at(mid), before);
            assert_eq!(b.position(mid), 0.5);
            b.select(first, mid + FADE / 4);
            let end = mid + Duration::from_millis(361);
            assert_eq!(b.position(end), first.position());
            assert_eq!(a.slide.value_at(end), b.slide.value_at(end));
            assert!(!a.running(end) && !b.running(end));
        }
    }
}
