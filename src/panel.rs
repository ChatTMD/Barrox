mod segmented;
use crate::{
    cache_settings::{Monitor, Page as CachePage, Tool, Usage},
    checkbox::Checkbox,
    draw::{pill_content, Canvas, Rect, PILL_INSET},
    hover::Hover,
    icons::Icon,
    registry::{self, Selection, GROUPS},
    theme::{self, Mode, Palette},
};
use segmented::SegmentedControl;
#[cfg(test)]
use segmented::{indicator, segment};
use std::time::Instant;

const MARGIN: f32 = 10.;
const ICON_SIDE: f32 = 20.;
pub const CAPTION: f32 = 2. * MARGIN + ICON_SIDE;
const BUTTON_W: f32 = 42.;
const BUTTON_GAP: f32 = 4.;
const WINDOW_BUTTONS: f32 = WIDTH as f32 - MARGIN - BUTTON_W * 2. - BUTTON_GAP;
const UPDATE_INSET: f32 = 11.;
fn update_button(label: &str) -> Rect {
    let width = (Icon::Update.label_width(label) + 2. * UPDATE_INSET).clamp(96., 176.);
    [
        WINDOW_BUTTONS - BUTTON_GAP - width,
        (CAPTION - 28.) / 2.,
        width,
        28.,
    ]
}
fn window_button(index: usize) -> Rect {
    [
        WINDOW_BUTTONS + (BUTTON_W + BUTTON_GAP) * index as f32,
        (CAPTION - 28.) / 2.,
        BUTTON_W,
        28.,
    ]
}
const PAGE: usize = 24;
pub const WIDTH: i32 = 640;

const GAP: f32 = 16.;
const PAD: f32 = 16.;
const INNER: f32 = WIDTH as f32 - 2. * MARGIN;
const CARD_GAP: f32 = 10.;
const CARD_W: f32 = (INNER - 2. * CARD_GAP) / 3.;
const CARD_H: f32 = 68.;
const GROUP_RADIUS: f32 = 14.;
const PANEL_TOP: f32 = CARD_H + GAP;
const LEFT: f32 = MARGIN + PAD;
const RIGHT: f32 = WIDTH as f32 - LEFT;
const MEDIA_ICONS: [Icon; 2] = [Icon::Photo, Icon::Video];
const TABS: Rect = [LEFT, PANEL_TOP + PAD, 216., 36.];
const PAGER_WIDTH: f32 = 80.;
const PAGER: Rect = [RIGHT - PAGER_WIDTH, TABS[1], PAGER_WIDTH, TABS[3]];
const PAGE_LABEL: Rect = [PAGER[0] - 8. - 48., TABS[1], 48., TABS[3]];
const FRAME_LEFT: f32 = TABS[0] + TABS[2] + GAP;
const FRAME_START: f32 = FRAME_LEFT + 48.;
const FRAME_END: f32 = PAGE_LABEL[0] - GAP - 48.;
const FRAME_TRACK: Rect = [
    FRAME_START - 8.,
    TABS[1],
    FRAME_END - FRAME_START + 16.,
    TABS[3],
];
const GRID_TOP: f32 = TABS[1] + TABS[3] + GAP;
const CHIP_GAP: f32 = 8.;
const CHIP_W: f32 = (RIGHT - LEFT - 5. * CHIP_GAP) / 6.;
const CHIP_H: f32 = 32.;
const PANEL_BOTTOM: f32 = GRID_TOP + 4. * CHIP_H + 3. * CHIP_GAP + PAD;
const FOOTER: f32 = PANEL_BOTTOM + GAP;
const ACTION_H: f32 = 36.;
const fn footer_button(width: f32, right: bool) -> Rect {
    let x = if right {
        WIDTH as f32 - MARGIN - width
    } else {
        MARGIN
    };
    [x, FOOTER, width, ACTION_H]
}
const SAVE: Rect = footer_button(180., true);
const SAVE_LABEL_WIDTH: f32 = 76.;
const THEMES: Rect = footer_button(180., false);
const APP_ICONS: Rect = [
    (WIDTH as f32 - THEMES[2]) * 0.5,
    FOOTER,
    THEMES[2],
    ACTION_H,
];
const CACHE: Rect = group(2);
pub const HEIGHT: i32 = (CAPTION + FOOTER + ACTION_H + MARGIN) as i32;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Action {
    Frame,
    Update,
    Minimize,
    Close,
    Group(usize),
    Tab(usize),
    Prev,
    Next,
    Chip(&'static str),
    Theme(Mode),
    AppIcons,
    Save,
    Cache,
    CacheTool(Tool),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveMode {
    Apply,
    Cancel,
    Disabled,
}
struct Motion {
    from: f32,
    to: f32,
    since: Instant,
    duration: f32,
}
impl Motion {
    fn new(v: f32, duration: f32) -> Self {
        Self {
            from: v,
            to: v,
            since: Instant::now(),
            duration,
        }
    }
    fn set(&mut self, v: f32) {
        self.set_at(v, Instant::now());
    }
    fn set_at(&mut self, v: f32, now: Instant) {
        if v != self.to {
            self.from = self.value_at(now);
            self.to = v;
            self.since = now;
        }
    }
    fn value(&self) -> f32 {
        self.value_at(Instant::now())
    }
    fn value_at(&self, now: Instant) -> f32 {
        self.sample(now.saturating_duration_since(self.since).as_secs_f32() / self.duration)
    }
    fn sample(&self, time: f32) -> f32 {
        // Reach the stop, recoil inside the track, then settle. A clipped
        // overshoot would leave the indicator frozen at the stop.
        const ARRIVE: f32 = 0.60;
        const RECOIL: f32 = 0.07;
        if time >= 1. || self.from == self.to {
            return self.to;
        }
        let offset = if time < ARRIVE {
            let t = time.max(0.) / ARRIVE;
            t * t * (3. - 2. * t)
        } else {
            let t = (time - ARRIVE) / (1. - ARRIVE);
            let pulse = 4. * t * (1. - t);
            1. - RECOIL * pulse * pulse
        };
        self.from + (self.to - self.from) * offset
    }
    fn running_at(&self, now: Instant) -> bool {
        self.from != self.to
            && now.saturating_duration_since(self.since).as_secs_f32() < self.duration
    }
}
pub struct Panel {
    pub percent: u8,
    pub drag_percent: Option<u8>,
    pub updater: crate::update::Updater,
    pub cache: Option<CachePage>,
    pub usage: Usage,
    pub monitor: Option<Monitor>,
    total_formats: usize,
    themes: SegmentedControl<Mode>,
    cache_motion: Motion,
    pub app_icons: Checkbox,
    saved: Selection,
    selected: Selection,
    formats: SegmentedControl<usize>,
    page: usize,
    pub hover: Hover<Action>,
    pub pressed: Option<Action>,
    pub error: Option<String>,
}
const fn group(i: usize) -> Rect {
    [MARGIN + (CARD_W + CARD_GAP) * i as f32, 0., CARD_W, CARD_H]
}
// The moving pill widens symmetrically at mid-travel. Drive its width
// from position so reversing mid-animation preserves both edges.
fn moving_pill([x, y, width, height]: Rect, rest_width: f32, progress: f32, stretch: f32) -> Rect {
    let t = progress.clamp(0., 1.);
    let travel = width - rest_width;
    let pulse = 4. * t * (1. - t);
    let extra = stretch.min(travel * 0.5) * pulse * pulse;
    let left = x + travel * t - extra * 0.5;
    let right = (x + rest_width + travel * t + extra * 0.5).min(x + width);
    [left, y, right - left, height]
}
fn switch_geometry(button: Rect, progress: f32) -> (Rect, Rect) {
    const TRACK_W: f32 = 47.;
    const TRACK_H: f32 = 26.;
    let inset = (button[3] - TRACK_H) * 0.5;
    let track = [button[0] + inset, button[1] + inset, TRACK_W, TRACK_H];
    let inner = pill_content(track);
    (track, moving_pill(inner, inner[3], progress, 9.))
}
fn chip(i: usize) -> Rect {
    [
        LEFT + (CHIP_W + CHIP_GAP) * (i % 6) as f32,
        GRID_TOP + (CHIP_H + CHIP_GAP) * (i / 6) as f32,
        CHIP_W,
        CHIP_H,
    ]
}
impl Panel {
    pub fn new() -> Self {
        Self {
            percent: crate::cache::frame_percent(),
            themes: segmented::themes(Mode::load()),
            app_icons: Checkbox::new(registry::app_icons_visible()),
            ..Self::from_saved(registry::current())
        }
    }
    pub(crate) fn from_saved(saved: Selection) -> Self {
        let selected = if saved.is_empty() {
            registry::formats().collect()
        } else {
            saved.clone()
        };
        Self {
            percent: 0,
            drag_percent: None,
            updater: Default::default(),
            cache: None,
            usage: Usage::default(),
            monitor: None,
            total_formats: registry::formats().count(),
            themes: segmented::themes(Mode::Dark),
            cache_motion: Motion::new(0., 0.42),
            app_icons: Checkbox::new(false),
            saved,
            selected,
            formats: segmented::formats(0),
            page: 0,
            hover: Hover::default(),
            pressed: None,
            error: None,
        }
    }
    fn save_mode(&self) -> SaveMode {
        if self.saved.is_empty() && self.selected.is_empty() {
            SaveMode::Disabled
        } else if self.selected.is_empty() || self.selected == self.saved {
            SaveMode::Cancel
        } else {
            SaveMode::Apply
        }
    }
    fn save_summary(&self) -> String {
        format!("{}/{} 项", self.selected.len(), self.total_formats)
    }
    fn commit(&mut self, apply: impl FnOnce(&Selection) -> std::io::Result<Selection>) {
        // Unregister the handlers without losing the user's current checks.
        let target = match self.save_mode() {
            SaveMode::Apply => &self.selected,
            SaveMode::Cancel => &Selection::new(),
            SaveMode::Disabled => return,
        };
        match apply(target) {
            Ok(actual) => {
                self.error = (actual != *target)
                    .then(|| "实际启用的格式与所选格式不一致，请检查文件关联后重试。".to_owned());
                self.saved = actual;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn on(sel: &Selection, i: usize) -> bool {
        GROUPS[i].split_whitespace().any(|e| sel.contains(e))
    }
    fn pages(&self) -> usize {
        GROUPS[self.formats.selected()]
            .split_whitespace()
            .count()
            .div_ceil(PAGE)
    }
    fn visible(&self) -> impl Iterator<Item = &'static str> {
        GROUPS[self.formats.selected()]
            .split_whitespace()
            .skip(self.page * PAGE)
            .take(PAGE)
    }
    pub fn percent_at(x: f32) -> u8 {
        ((x - FRAME_START) * 100. / (FRAME_END - FRAME_START))
            .round()
            .clamp(0., 100.) as u8
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        if y < CAPTION {
            let [l, t, w, h] = update_button(self.updater.label());
            if !self.updater.busy() && (l..l + w).contains(&x) && (t..t + h).contains(&y) {
                return Some(Action::Update);
            }
            return [Action::Minimize, Action::Close]
                .into_iter()
                .enumerate()
                .find_map(|(i, a)| {
                    let [l, t, w, h] = window_button(i);
                    ((l..l + w).contains(&x) && (t..t + h).contains(&y)).then_some(a)
                });
        }
        if self.updater.downloading {
            return None;
        }
        let y = y - CAPTION;
        let inside = |[l, t, w, h]: Rect| x >= l && x < l + w && y >= t && y < t + h;
        if self.cache.is_some() {
            if inside(CACHE_TOGGLE) {
                return Some(Action::CacheTool(Tool::Toggle));
            }
            return CACHE_BUTTONS
                .into_iter()
                .find(|(r, _, _)| inside(*r))
                .map(|(_, tool, _)| Action::CacheTool(tool));
        }
        if inside(APP_ICONS) {
            return Some(Action::AppIcons);
        }
        if let Some(action) = self.formats.hit(x, y).or_else(|| self.themes.hit(x, y)) {
            return Some(action);
        }
        for i in 0..2 {
            if inside(group(i)) {
                return Some(Action::Group(i));
            }
        }
        if inside(CACHE) {
            return Some(Action::Cache);
        }
        if self.formats.selected() == 1 && inside(FRAME_TRACK) {
            return Some(Action::Frame);
        }
        if inside(PAGER) {
            let [left, top, width, height] = PAGER;
            let radius = height * 0.5;
            let dx = x - x.clamp(left + radius, left + width - radius);
            let dy = y - (top + radius);
            if dx * dx + dy * dy <= radius * radius {
                return Some(if x < left + width * 0.5 {
                    Action::Prev
                } else {
                    Action::Next
                });
            }
        }
        if inside(SAVE) && self.save_mode() != SaveMode::Disabled {
            return Some(Action::Save);
        }
        for (i, e) in self.visible().enumerate() {
            if inside(chip(i)) {
                return Some(Action::Chip(e));
            }
        }
        None
    }
    pub fn mode(&self) -> Mode {
        self.themes.selected()
    }
    #[cfg(test)]
    pub fn show_video_page(&mut self) {
        self.formats = segmented::formats(1);
        self.page = 0;
    }
    #[cfg(test)]
    pub fn restore_theme(&mut self, mode: Mode) {
        self.themes = segmented::themes(mode);
    }
    pub fn moving(&self) -> bool {
        let now = Instant::now();
        self.themes.running(now)
            || self.hover.running(now)
            || self.app_icons.running(now)
            || self.cache_motion.running_at(now)
            || self.formats.running(now)
    }
    pub fn act(&mut self, a: Action) {
        if self.cache.is_some() {
            return;
        }
        match a {
            Action::Frame
            | Action::Update
            | Action::Minimize
            | Action::Close
            | Action::AppIcons
            | Action::CacheTool(_) => (),
            Action::Cache => self.load_cache(),
            Action::Save => self.commit(|formats| {
                registry::apply(formats)?;
                Ok(registry::current())
            }),
            Action::Theme(mode) => self.themes.select(mode, Instant::now()),
            Action::Chip(e) => {
                if !self.selected.remove(e) {
                    self.selected.insert(e);
                }
            }
            Action::Tab(i) => {
                self.formats.select(i, Instant::now());
                self.page = 0;
            }
            Action::Group(i) => {
                let on = Self::on(&self.selected, i);
                for e in GROUPS[i].split_whitespace() {
                    if on {
                        self.selected.remove(e);
                    } else {
                        self.selected.insert(e);
                    }
                }
            }
            Action::Next => self.page = (self.page + 1) % self.pages(),
            Action::Prev => self.page = (self.page + self.pages() - 1) % self.pages(),
        }
    }
    fn feedback(&self, c: &Canvas, palette: &Palette, r: Rect, a: Action) {
        let now = Instant::now();
        let progress = match a {
            Action::Update => self.hover.active_value(a, now),
            _ => self.hover.value(a, now),
        };
        if progress <= 0. {
            return;
        }
        let (rgb, opacity) = match a {
            Action::Close => (0x00c42b35, 255.),
            Action::Minimize => (palette.hover_rgb, 34.),
            Action::CacheTool(Tool::Back | Tool::Pick) => (palette.tint[0] & 0x00ffffff, 255.),
            Action::Group(_) | Action::Cache | Action::CacheTool(Tool::Toggle) => {
                (palette.hover_rgb, 13.)
            }
            _ => (palette.hover_rgb, 25.),
        };
        let overlay = |color| match a {
            Action::Group(_) | Action::Cache => c.box_at(r, GROUP_RADIUS, color),
            Action::Prev | Action::Next => c.pill_half(r, a == Action::Next, color),
            _ => c.pill(r, color),
        };
        overlay(rgb | (((progress * opacity).round() as u32) << 24));
        if self.pressed == Some(a) {
            overlay(0x28000000);
        }
    }
    pub fn paint(&self, c: &Canvas) {
        let now = Instant::now();
        let palette = &Palette::at(self.themes.position(now));
        c.clear(palette.bg);
        let mid = CAPTION * 0.5;
        c.app_icon(MARGIN as i32, MARGIN as i32, ICON_SIDE as i32);
        c.text(
            [MARGIN + ICON_SIDE + 7., 0., 360., CAPTION],
            &format!("Barrox  v{}", crate::update::current_version()),
            13.,
            palette.text,
            false,
            false,
        );
        let label = self.updater.label();
        let update = update_button(label);
        let color = if self.updater.available() {
            palette.accent[0]
        } else {
            palette.muted
        };
        self.feedback(c, palette, update, Action::Update);
        Icon::Update.label(c, update, label, color, false);
        for (i, action) in [Action::Minimize, Action::Close].into_iter().enumerate() {
            let button = window_button(i);
            self.feedback(c, palette, button, action);
            let center = button[0] + button[2] / 2.;
            if i == 0 {
                c.lines(&[(center - 5., mid), (center + 5., mid)], 1.2, palette.text);
            } else {
                let cross = theme::mix(
                    palette.text,
                    0xfff3f5f7,
                    self.hover.value(action, Instant::now()),
                );
                for d in [-4.5, 4.5] {
                    c.lines(
                        &[(center - 4.5, mid + d), (center + 4.5, mid - d)],
                        1.2,
                        cross,
                    );
                }
            }
        }
        c.translate(0., CAPTION);
        if let Some(page) = &self.cache {
            self.paint_cache(c, page, palette);
            return;
        }
        self.paint_cards(c, palette);
        c.box_at(
            [MARGIN, PANEL_TOP, INNER, PANEL_BOTTOM - PANEL_TOP],
            16.,
            palette.card,
        );
        self.formats.paint(self, c, palette, palette.bg, now);
        if self.formats.selected() == 1 {
            self.paint_frame_slider(c, palette);
        }
        self.paint_pager(c, palette);
        for (i, e) in self.visible().enumerate() {
            let r = chip(i);
            let on = self.selected.contains(e);
            c.pill(
                r,
                if on {
                    palette.tint[self.formats.selected()]
                } else {
                    palette.inactive
                },
            );
            self.feedback(c, palette, r, Action::Chip(e));
            c.text(
                r,
                &e.to_ascii_uppercase(),
                12.,
                if on {
                    palette.accent[self.formats.selected()]
                } else {
                    palette.muted
                },
                true,
                true,
            );
        }
        self.themes.paint(self, c, palette, palette.card, now);
        self.app_icons.paint(
            c,
            APP_ICONS,
            "显示打开应用图标",
            palette,
            self.hover.value(Action::AppIcons, Instant::now()),
        );
        self.paint_save(c, palette);
    }

    fn paint_frame_slider(&self, c: &Canvas, palette: &Palette) {
        let percent = self.drag_percent.unwrap_or(self.percent);
        let x = FRAME_START + (FRAME_END - FRAME_START) * f32::from(percent) / 100.;
        let y = TABS[1] + TABS[3] / 2.;
        let accent = palette.accent[1];
        c.text(
            [FRAME_LEFT, TABS[1], 36., TABS[3]],
            "取帧",
            13.,
            palette.body,
            true,
            true,
        );
        c.lines(&[(FRAME_START, y), (FRAME_END, y)], 4., palette.track);
        if percent != 0 {
            c.lines(&[(FRAME_START, y), (x, y)], 4., accent);
        }
        self.feedback(c, palette, [x - 13., y - 13., 26., 26.], Action::Frame);
        c.pill([x - 7., y - 7., 14., 14.], accent);
        c.pill([x - 3., y - 3., 6., 6.], palette.card);
        c.text(
            [FRAME_END + 10., TABS[1], 42., TABS[3]],
            &format!("{percent}%"),
            13.,
            accent,
            true,
            true,
        );
    }

    fn paint_pager(&self, c: &Canvas, palette: &Palette) {
        let [left, top, width, height] = PAGER;
        c.pill(PAGER, palette.button);
        let y = top + height * 0.5;
        for (action, direction) in [(Action::Prev, -1.), (Action::Next, 1.)] {
            self.feedback(c, palette, PAGER, action);
            let x = left + width * 0.5 + direction * width * 0.25;
            c.lines(
                &[
                    (x - 2. * direction, y - 5.),
                    (x + 3. * direction, y),
                    (x - 2. * direction, y + 5.),
                ],
                1.8,
                palette.text,
            );
        }
        c.text(
            PAGE_LABEL,
            &format!("{} / {}", self.page + 1, self.pages()),
            13.,
            palette.text,
            false,
            true,
        );
    }

    fn paint_cards(&self, c: &Canvas, palette: &Palette) {
        for (i, action) in [Action::Group(0), Action::Group(1), Action::Cache]
            .into_iter()
            .enumerate()
        {
            let r = group(i);
            c.box_at(r, GROUP_RADIUS, palette.card);
            self.feedback(c, palette, r, action);
            let x = r[0] + 14.;
            let mid = r[1] + r[3] * 0.5;
            let right = r[0] + r[2] - 12.;
            let label = [x + 32., mid - 24., 100., 24.];
            let detail = [x + 32., mid + 2., 100., 22.];
            c.text(
                label,
                ["图片", "视频", "缓存"][i],
                16.,
                palette.text,
                true,
                false,
            );
            if action == Action::Cache {
                Icon::Settings.draw(c, x, mid - 11., 22., palette.text);
                c.text(
                    [detail[0], detail[1], right - 16. - detail[0], detail[3]],
                    &self.usage.total,
                    13.,
                    palette.muted,
                    false,
                    false,
                );
                c.lines(
                    &[
                        (right - 10., mid - 5.),
                        (right - 5., mid),
                        (right - 10., mid + 5.),
                    ],
                    1.8,
                    palette.muted,
                );
                continue;
            }
            let col = palette.accent[i];
            MEDIA_ICONS[i].draw(c, x, mid - 11., 22., col);
            let values = GROUPS[i].split_whitespace();
            let n = values.clone().filter(|e| self.selected.contains(e)).count();
            c.text(
                detail,
                &format!("{n}/{} 项", values.count()),
                13.,
                palette.muted,
                false,
                false,
            );
            let status = if n > 0 { col } else { palette.muted };
            c.pill([right - 44., mid - 3., 6., 6.], status);
            c.text(
                [right - 34., r[1], 36., r[3]],
                if n > 0 { "启用" } else { "关闭" },
                13.,
                status,
                true,
                true,
            );
        }
    }

    fn paint_save(&self, c: &Canvas, palette: &Palette) {
        let mode = self.save_mode();
        let (label, background, foreground) = match mode {
            SaveMode::Apply => (
                "应用",
                palette.primary[self.formats.selected()],
                palette.ink,
            ),
            SaveMode::Cancel => ("取消", palette.cancel, palette.ink),
            SaveMode::Disabled => ("应用", palette.card, palette.disabled),
        };
        c.pill(SAVE, background);
        if mode != SaveMode::Disabled {
            self.feedback(c, palette, SAVE, Action::Save);
        }
        let [x, y, w, h] = SAVE;
        let divider = x + w - SAVE_LABEL_WIDTH;
        let icon = if mode == SaveMode::Cancel {
            Icon::Cancel
        } else {
            Icon::Apply
        };
        icon.label(
            c,
            [divider, y, SAVE_LABEL_WIDTH, h],
            label,
            foreground,
            true,
        );
        c.lines(
            &[(divider, y + 10.), (divider, y + h - 10.)],
            1.,
            if mode == SaveMode::Disabled {
                0x28000000 | palette.hover_rgb
            } else {
                0x380e1c2a
            },
        );
        c.text(
            [x, y, w - SAVE_LABEL_WIDTH, h],
            &self.save_summary(),
            13.,
            if mode == SaveMode::Disabled {
                palette.muted
            } else {
                0xff233445
            },
            false,
            true,
        );
    }
}

const CACHE_H: f32 = (FOOTER + ACTION_H - GAP) / 2.;
const SECOND: f32 = CACHE_H + GAP;
const HEADER_H: f32 = 64.;
const PATH_H: f32 = ACTION_H + 2. * PILL_INSET;
const ACTION_W: f32 = 100.;
const ACTION_GAP: f32 = 8.;
const fn right_action(y: f32) -> Rect {
    [RIGHT - ACTION_W, y, ACTION_W, ACTION_H]
}
const BACK: Rect = right_action((HEADER_H - ACTION_H) / 2.);
const fn path_track(y: f32) -> Rect {
    [LEFT, y + HEADER_H, RIGHT - LEFT, PATH_H]
}
const CHANGE_DIR: Rect = {
    let [x, y, w, h] = pill_content(path_track(0.));
    [x + w - ACTION_W, y, ACTION_W, h]
};
const ROW: f32 = CACHE_H - PAD - ACTION_H;
const DIR_W: f32 = 108.;
const CACHE_TITLE_W: f32 = 108.;
const CACHE_TOGGLE: Rect = [LEFT + CACHE_TITLE_W + ACTION_GAP, BACK[1], DIR_W, ACTION_H];
const fn directory_button(index: usize, y: f32) -> Rect {
    [
        LEFT + (DIR_W + ACTION_GAP) * index as f32,
        y + ROW,
        DIR_W,
        ACTION_H,
    ]
}
fn path_label(y: f32) -> Rect {
    let start = LEFT + PAD;
    let end = if y == 0. {
        CHANGE_DIR[0] - ACTION_GAP
    } else {
        RIGHT - PAD
    };
    [start, y + HEADER_H, end - start, PATH_H]
}
const fn clear_button(y: f32) -> Rect {
    right_action(y + ROW)
}
const fn cache_size(y: f32) -> Rect {
    let clear = clear_button(y);
    let open = directory_button(1, y);
    let left = open[0] + open[2] + GAP;
    [left, clear[1], clear[0] - ACTION_GAP - left, clear[3]]
}
const CACHE_BUTTONS: [(Rect, Tool, &str); 7] = [
    (BACK, Tool::Back, "返回"),
    (CHANGE_DIR, Tool::Pick, "更改"),
    (directory_button(0, 0.), Tool::Reset, "恢复默认"),
    (directory_button(1, 0.), Tool::Open, "打开目录"),
    (clear_button(0.), Tool::Clear, "清除"),
    (directory_button(0, SECOND), Tool::OpenSystem, "打开目录"),
    (clear_button(SECOND), Tool::ClearSystem, "清除"),
];
impl Panel {
    pub fn update_cache(&mut self, tool: Tool) {
        if tool == Tool::Back {
            self.cache = None;
            return;
        }
        self.load_cache();
    }
    fn load_cache(&mut self) {
        let page = CachePage::load();
        let enabled = page.enabled as u8 as f32;
        if let Some(previous) = &self.cache {
            self.cache_motion.set(enabled);
            if previous.dir != page.dir {
                self.usage = Usage::default();
            }
        } else {
            self.cache_motion = Motion::new(enabled, 0.42);
        }
        if let Some(monitor) = &mut self.monitor {
            monitor.measure(page.clone());
        } else {
            self.usage = Usage::new(None, None);
        }
        self.cache = Some(page);
    }
    fn paint_cache(&self, c: &Canvas, page: &CachePage, palette: &Palette) {
        for (y, title, path, size) in [
            (0., "Barrox 缓存", &page.dir, &self.usage.local),
            (SECOND, "Windows 共享缓存", &page.system, &self.usage.shared),
        ] {
            c.box_at([MARGIN, y, INNER, CACHE_H], 16., palette.card);
            c.text(
                [
                    LEFT,
                    y,
                    if y == 0. { CACHE_TITLE_W } else { 164. },
                    HEADER_H,
                ],
                title,
                17.,
                palette.text,
                true,
                false,
            );
            c.right_text(cache_size(y), size, palette.muted);
            c.pill(path_track(y), palette.bg);
            c.path_text(path_label(y), &path.to_string_lossy(), palette.text);
        }
        let enabled = page.enabled;
        self.feedback(c, palette, CACHE_TOGGLE, Action::CacheTool(Tool::Toggle));
        let (track, thumb) = switch_geometry(CACHE_TOGGLE, self.cache_motion.value());
        c.pill(
            track,
            if enabled {
                palette.accent[0]
            } else {
                palette.track
            },
        );
        c.pill(thumb, if enabled { palette.bg } else { palette.thumb });
        let label_x = track[0] + track[2] + ACTION_GAP;
        c.text(
            [
                label_x,
                CACHE_TOGGLE[1],
                CACHE_TOGGLE[0] + CACHE_TOGGLE[2] - label_x,
                CACHE_TOGGLE[3],
            ],
            if enabled { "已开启" } else { "已关闭" },
            13.,
            if enabled {
                palette.accent[0]
            } else {
                palette.muted
            },
            false,
            true,
        );
        c.text(
            [BACK[0], SECOND, ACTION_W, HEADER_H],
            "系统管理",
            13.,
            palette.muted,
            false,
            true,
        );
        for (r, tool, label) in CACHE_BUTTONS {
            let (bg, fg) = match tool {
                Tool::Pick | Tool::Back => (None, palette.accent[0]),
                Tool::Clear | Tool::ClearSystem => (Some(palette.warning_bg), palette.warning),
                _ => (Some(palette.button), palette.text),
            };
            if let Some(fill) = bg {
                c.pill(r, fill);
            }
            self.feedback(c, palette, r, Action::CacheTool(tool));
            let icon = match tool {
                Tool::Pick => Icon::Pick,
                Tool::Reset => Icon::Reset,
                Tool::Open | Tool::OpenSystem => Icon::Open,
                Tool::Clear | Tool::ClearSystem => Icon::Clear,
                Tool::Back => Icon::Back,
                Tool::Toggle => continue,
            };
            icon.label(c, r, label, fg, tool == Tool::Back);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apply_cancel_reapply_and_edit() {
        let mut p = Panel::from_saved(Selection::new());
        let x = SAVE[0] + SAVE[2] / 2.;
        let y = CAPTION + SAVE[1] + SAVE[3] / 2.;
        p.selected.clear();
        assert_eq!(p.save_mode(), SaveMode::Disabled);
        assert!(p.hit(x, y).is_none());
        p.commit(|_| panic!("empty selection should not write"));
        p.act(Action::Chip("mov"));
        assert!(p.hit(x, y) == Some(Action::Save));
        assert_eq!(p.save_mode(), SaveMode::Apply);
        p.commit(|s| Ok(s.clone()));
        assert_eq!(p.save_mode(), SaveMode::Cancel);
        let mut p = Panel::from_saved(p.saved);
        p.act(Action::Tab(1));
        assert_eq!(p.save_mode(), SaveMode::Cancel);
        p.commit(|s| {
            assert!(s.is_empty());
            Ok(s.clone())
        });
        assert_eq!(p.save_mode(), SaveMode::Apply);
        assert_eq!(p.selected, Selection::from(["mov"]));
        p.commit(|s| Ok(s.clone()));
        p.act(Action::Chip("mov"));
        p.act(Action::Chip("jpg"));
        assert_eq!(p.save_mode(), SaveMode::Apply);
        p.commit(|s| Ok(s.clone()));
        assert_eq!(p.saved, Selection::from(["jpg"]));
        assert_eq!(p.save_mode(), SaveMode::Cancel);
        p.act(Action::Chip("jpg"));
        assert_eq!(p.save_mode(), SaveMode::Cancel);
        p.commit(|s| Ok(s.clone()));
        assert_eq!(p.save_mode(), SaveMode::Disabled);
    }
    #[test]
    fn save_button_includes_status_in_one_hit_area() {
        let mut p = Panel::from_saved(Selection::new());
        let y = CAPTION + FOOTER + SAVE[3] / 2.;
        let total = registry::formats().count();
        assert_eq!(p.save_summary(), format!("{total}/{total} 项"));
        for x in [
            SAVE[0] + 4.,
            SAVE[0] + SAVE[2] - SAVE_LABEL_WIDTH,
            SAVE[0] + SAVE[2] - 4.,
        ] {
            assert!(p.hit(x, y) == Some(Action::Save));
        }
        p.commit(|s| Ok(s.clone()));
        assert_eq!(p.save_summary(), format!("{total}/{total} 项"));
        p.act(Action::Chip("mov"));
        assert_eq!(p.save_summary(), format!("{}/{total} 项", total - 1));
        p.selected.clear();
        assert_eq!(p.save_summary(), format!("0/{total} 项"));
        assert_eq!(p.save_mode(), SaveMode::Cancel);
        p.commit(|s| Ok(s.clone()));
        assert_eq!(p.save_summary(), format!("0/{total} 项"));
        assert!(p.hit(SAVE[0] + SAVE[2] - 4., y).is_none());
    }
    #[test]
    fn failed_write_keeps_current_action() {
        let mut p = Panel::from_saved(Selection::new());
        p.commit(|_| Err(std::io::Error::other("failed")));
        assert!(p.error.is_some());
        assert_eq!(p.save_mode(), SaveMode::Apply);
        p.commit(|s| Ok(s.clone()));
        assert!(p.error.is_none());
        p.commit(|_| Err(std::io::Error::other("failed")));
        assert!(p.error.is_some());
        assert_eq!(p.save_mode(), SaveMode::Cancel);
    }
    #[test]
    fn frame_slider_is_video_only_and_covers_the_full_range() {
        let mut panel = Panel::from_saved(Selection::new());
        let y = CAPTION + FRAME_TRACK[1] + FRAME_TRACK[3] / 2.;
        assert!(panel.hit(FRAME_START, y).is_none());
        panel.act(Action::Tab(1));
        for value in 0..=100 {
            let x = FRAME_START + f32::from(value) * (FRAME_END - FRAME_START) / 100.;
            assert!(panel.hit(x, y) == Some(Action::Frame));
            assert_eq!(Panel::percent_at(x), value);
        }
        assert_eq!(Panel::percent_at(-10.), 0);
        assert_eq!(Panel::percent_at(1000.), 100);
        panel.percent = 47;
        panel.act(Action::Next);
        panel.act(Action::Tab(0));
        panel.act(Action::Tab(1));
        assert_eq!(panel.percent, 47);
    }
    #[test]
    fn caption_buttons_match_their_hover_bounds() {
        let panel = Panel::new();
        let update = update_button(panel.updater.label());
        assert_eq!(update[2], 96.);
        assert_eq!(update[0] + update[2] + BUTTON_GAP, WINDOW_BUTTONS);
        assert_eq!(update[1] * 2. + update[3], CAPTION);
        assert!(panel.hit(update[0] + 1., CAPTION * 0.5) == Some(Action::Update));
        assert!(panel.hit(update[0] - 1., CAPTION * 0.5).is_none());
        let [left, top, w, h] = window_button(1);
        assert_eq!(WIDTH as f32 - left - w, MARGIN);
        assert_eq!(top, CAPTION - top - h);
        assert!(panel.hit(left + w - 1., CAPTION * 0.5) == Some(Action::Close));
        assert!(panel.hit(left + w, CAPTION * 0.5).is_none());
        assert!(panel.hit(left + 1., top - 1.).is_none());
        assert!(panel.hit(left + 1., top + h).is_none());
        assert!(panel.hit(window_button(0)[0] + 1., top + 1.) == Some(Action::Minimize));
    }
    #[test]
    fn both_pills_stretch_recoil_and_settle_in_either_direction() {
        for (from, to) in [(0., 1.), (1., 0.)] {
            let motion = Motion {
                from,
                to,
                ..Motion::new(from, 0.42)
            };
            let mid = motion.sample(0.30);
            assert_eq!(switch_geometry(CACHE_TOGGLE, mid).1[2], 29.);
            assert_eq!(indicator(TABS, mid)[2], segment(TABS, 0)[2] + 26.);
            assert_eq!(motion.sample(0.), from);
            assert_eq!(motion.sample(0.60), to);
            assert!((motion.sample(0.80) - to).abs() > 0.06);
            assert_eq!(motion.sample(1.), to);
            assert_eq!(motion.sample(2.), to);
            for step in 0..=100 {
                let t = motion.sample(step as f32 / 100.);
                assert!((0.0..=1.0).contains(&t));
                let (track, thumb) = switch_geometry(CACHE_TOGGLE, t);
                assert!(thumb[0] >= track[0] + 3.);
                assert!(thumb[0] + thumb[2] <= track[0] + track[2] - 3.);
            }
        }
    }
    #[test]
    fn both_segmented_controls_keep_their_inset_during_motion() {
        for track in [TABS, THEMES] {
            for step in -20..=120 {
                let [x, y, w, h] = indicator(track, step as f32 / 100.);
                assert!(x >= track[0] + 3.);
                assert!(x + w <= track[0] + track[2] - 3.);
                assert_eq!(y, track[1] + 3.);
                assert_eq!(h, track[3] - 6.);
            }
        }
    }

    #[test]
    fn theme_switch_does_not_change_formats_or_page() {
        let mut p = Panel::from_saved(Selection::from(["mov"]));
        p.act(Action::Chip("jpg"));
        p.act(Action::Tab(1));
        p.act(Action::Next);
        let selected = p.selected.clone();
        let saved = p.saved.clone();
        const {
            assert!(THEMES[0] + THEMES[2] < SAVE[0]);
        }
        let divider = THEMES[0] + THEMES[2] * 0.5;
        let y = CAPTION + FOOTER + ACTION_H / 2.;
        assert!(p.hit(divider - 1., y) == Some(Action::Theme(Mode::Light)));
        assert!(p.hit(divider, y) == Some(Action::Theme(Mode::Dark)));
        for (i, mode) in [Mode::Light, Mode::Dark].into_iter().enumerate() {
            let [x, y, w, h] = segment(THEMES, i);
            for px in [x, x + w / 2., x + w - 1.] {
                let action = p.hit(px, CAPTION + y + h / 2.).unwrap();
                assert!(action == Action::Theme(mode));
                p.act(action);
                assert_eq!(p.mode(), mode);
                assert_eq!(p.saved, saved);
                assert_eq!(p.selected, selected);
                assert_eq!((p.formats.selected(), p.page), (1, 1));
            }
        }
    }

    #[test]
    fn cache_switch_keeps_inset_through_motion() {
        for step in -20..=120 {
            let (track, thumb) = switch_geometry(CACHE_TOGGLE, step as f32 / 100.);
            assert_eq!(track[2], 47.);
            let left = thumb[0] - track[0];
            let right = track[2] - left - thumb[2];
            assert!(left >= 3. && right >= 3.);
            assert_eq!(thumb[1] - track[1], 3.);
            assert_eq!(track[1] + track[3] - thumb[1] - thumb[3], 3.);
            if step <= 0 {
                assert_eq!(left, 3.);
            }
            if step >= 100 {
                assert_eq!(right, 3.);
            }
        }
    }
    #[test]
    fn clicking_card_or_status_toggles_only_that_group() {
        let mut p = Panel::from_saved(Selection::new());
        p.selected.clear();
        for i in 0..2 {
            let [x, y, w, h] = group(i);
            for (point, enabled) in [(x + w - PAD - 24., true), (x + w / 2., false)] {
                let a = p.hit(point, CAPTION + y + h / 2.).unwrap();
                assert!(a == Action::Group(i));
                p.act(a);
                assert_eq!(Panel::on(&p.selected, i), enabled);
                assert!(!Panel::on(&p.selected, 1 - i));
                assert!(p.saved.is_empty());
                assert!(!p.moving());
            }
        }
    }
    #[test]
    fn pager_halves_navigate_and_keep_selection() {
        let [x, y, w, h] = PAGER;
        let [label, _, label_width, _] = PAGE_LABEL;
        assert_eq!(label + label_width + 8., x);
        let mut p = Panel::from_saved(Selection::from(["jpg", "mov"]));
        let y = CAPTION + y;
        assert!(p.hit(x + 1., y + 1.).is_none());
        assert!(p.hit(x + w - 1., y + h - 1.).is_none());
        for tab in 0..2 {
            p.act(Action::Tab(tab));
            for px in [label, label + label_width / 2., x - 1.] {
                assert!(p.hit(px, y + h / 2.).is_none());
            }
            for dx in [1., h / 2., w / 2. - 0.5, w / 2., w - h / 2., w - 1.] {
                let a = p.hit(x + dx, y + h / 2.).unwrap();
                assert!(
                    a == if dx < w / 2. {
                        Action::Prev
                    } else {
                        Action::Next
                    }
                );
            }
            let prev = p.hit(x + w / 2. - 1., y + h / 2.).unwrap();
            let next = p.hit(x + w / 2. + 1., y + h / 2.).unwrap();
            p.act(prev);
            assert_eq!(p.page, p.pages() - 1);
            p.act(next);
            assert_eq!(p.page, 0);
            assert_eq!(p.selected, p.saved);
        }
    }

    #[test]
    fn cache_header_and_action_rows_are_separate() {
        const {
            assert!(BACK[1] >= 0. && BACK[1] + BACK[3] <= HEADER_H);
        }
        let local = path_label(0.);
        assert_eq!(local[0] + local[2] + ACTION_GAP, CHANGE_DIR[0]);
        let system = path_label(SECOND);
        assert_eq!(system[0], local[0]);
        assert_eq!(system[0] + system[2] + PAD, RIGHT);
        for button in [clear_button(0.), clear_button(SECOND)] {
            assert_eq!(button[0], BACK[0]);
            assert_eq!(button[2..], BACK[2..]);
        }
        let [x, y, w, h] = path_track(0.);
        let [bx, by, bw, bh] = CHANGE_DIR;
        assert_eq!([bw, bh], [ACTION_W, ACTION_H]);
        assert_eq!([by - y, y + h - by - bh, x + w - bx - bw], [PILL_INSET; 3]);
        assert_eq!(CHANGE_DIR[1] + CHANGE_DIR[3] / 2., HEADER_H + PATH_H / 2.);
        assert!(system[2] > local[2]);
        assert_eq!(CACHE_TOGGLE[1], BACK[1]);
        const {
            assert!(CACHE_TOGGLE[0] > LEFT + CACHE_TITLE_W);
        }
        const {
            assert!(CACHE_TOGGLE[0] + CACHE_TOGGLE[2] < BACK[0]);
        }
        assert_eq!(SECOND + CACHE_H, FOOTER + ACTION_H);
        for y in [0., SECOND] {
            let size = cache_size(y);
            let clear = clear_button(y);
            assert_eq!(size[1], clear[1]);
            assert_eq!(size[3], clear[3]);
            assert_eq!(size[0] + size[2] + ACTION_GAP, clear[0]);
            assert_eq!(clear[0], BACK[0]);
            assert!(clear[1] >= y + HEADER_H + PATH_H + GAP);
            assert_eq!(clear[1] + clear[3] + PAD, y + CACHE_H);
        }
    }

    #[test]
    fn app_icon_checkbox_is_independent_of_format_selection() {
        let mut p = Panel::from_saved(Selection::from(["jpg"]));
        p.act(Action::Chip("mov"));
        let [x, y, w, h] = APP_ICONS;
        assert_eq!(x - THEMES[0] - THEMES[2], SAVE[0] - x - w);
        for dx in [24., w / 2., w - 24.] {
            assert!(p.hit(x + dx, CAPTION + y + h / 2.) == Some(Action::AppIcons));
        }
        p.app_icons = Checkbox::new(true);
        assert!(p.app_icons.checked() && !p.moving());
        p.app_icons.set_checked(false, Instant::now());
        assert!(!p.app_icons.checked());
        assert_eq!(p.selected, Selection::from(["jpg", "mov"]));
        assert_eq!(p.saved, Selection::from(["jpg"]));
    }

    #[test]
    fn controls_share_edges_and_gaps() {
        for i in 0..2 {
            let card = group(i);
            assert_eq!(card[2..], CACHE[2..]);
            assert_eq!(card[0] + card[2] + CARD_GAP, group(i + 1)[0]);
        }
        for r in [THEMES, APP_ICONS, SAVE] {
            assert_eq!(r[1], FOOTER);
            assert_eq!(r[3], ACTION_H);
            assert_eq!(HEIGHT as f32 - CAPTION - r[1] - r[3], MARGIN);
        }
        assert_eq!(group(0)[0], THEMES[0]);
        assert_eq!((CAPTION - ICON_SIDE) / 2., MARGIN);
        assert_eq!(WIDTH as f32 - SAVE[0] - SAVE[2], MARGIN);
        assert_eq!(BACK[0] + BACK[2], RIGHT);
        assert_eq!(WIDTH as f32 - INNER, 2. * MARGIN);
        assert_eq!(CACHE[0] + CACHE[2], SAVE[0] + SAVE[2]);
        assert_eq!(chip(0)[0], TABS[0]);
        assert_eq!(chip(5)[0] + CHIP_W, PAGER[0] + PAGER[2]);
        assert_eq!(chip(23)[1] + CHIP_H + PAD, PANEL_BOTTOM);
        assert_eq!(FOOTER - PANEL_BOTTOM, GAP);
    }
    #[test]
    fn all_extensions_are_reachable_and_selection_survives_paging() {
        let mut p = Panel::from_saved(Selection::new());
        assert!(!p.moving());
        p.selected.clear();
        for i in 0..2 {
            p.act(Action::Tab(i));
            for _ in 0..p.pages() {
                for j in 0..PAGE {
                    let [x, y, _, _] = chip(j);
                    if let Some(a) = p.hit(x + 20., y + CAPTION + 12.) {
                        p.act(a);
                    }
                }
                p.act(Action::Next);
            }
        }
        assert_eq!(p.selected, registry::formats().collect());
        p.act(Action::Group(1));
        assert!(p.selected.contains("heic") && !p.selected.contains("mov"));
        p.act(Action::Chip("mov"));
        p.act(Action::Tab(0));
        assert!(p.selected.contains("mov"));
    }
}

#[cfg(test)]
#[test]
fn cache_navigation_preserves_selection() {
    let mut p = Panel::from_saved(Selection::new());
    p.selected.clear();
    p.act(Action::Chip("mov"));
    p.act(Action::Tab(1));
    p.act(Action::Next);
    assert!(p.hit(CACHE[0] + CARD_W / 2., CAPTION + CARD_H / 2.) == Some(Action::Cache));
    assert!(p
        .hit(THEMES[0] + THEMES[2] + GAP / 2., CAPTION + FOOTER + 20.)
        .is_none());
    p.act(Action::Cache);
    p.act(Action::Next);
    p.act(Action::Group(1));
    for y in [0., SECOND] {
        let [x, top, w, h] = cache_size(y);
        assert!(p.hit(x + w / 2., CAPTION + top + h / 2.).is_none());
    }
    let [x, y, w, h] = CACHE_TOGGLE;
    for point in [x + 12., x + w - 12.] {
        assert!(p.hit(point, CAPTION + y + h / 2.) == Some(Action::CacheTool(Tool::Toggle)));
    }
    assert!(p.hit(BACK[0] - 40., CAPTION + HEADER_H / 2.).is_none());
    assert!(p.hit(LEFT + 12., CAPTION + HEADER_H / 2.).is_none());
    assert!(
        p.hit(LEFT + 12., CAPTION + ROW + ACTION_H / 2.) == Some(Action::CacheTool(Tool::Reset))
    );
    let pick_x = CHANGE_DIR[0] + CHANGE_DIR[2] / 2.;
    let pick_y = CAPTION + HEADER_H + PATH_H / 2.;
    assert!(p.hit(pick_x, pick_y) == Some(Action::CacheTool(Tool::Pick)));
    assert!(p.hit(RIGHT - 1., pick_y).is_none());
    assert!(p.hit(RIGHT - PILL_INSET - 1., pick_y) == Some(Action::CacheTool(Tool::Pick)));
    assert!(p.hit(pick_x, pick_y + SECOND).is_none());
    for (r, t, _) in CACHE_BUTTONS {
        assert!(p.hit(r[0] + 2., CAPTION + r[1] + 2.) == Some(Action::CacheTool(t)));
    }
    p.update_cache(Tool::Back);
    assert_eq!(p.page, 1);
    assert_eq!(p.formats.selected(), 1);
    assert_eq!(p.selected.len(), 1);
    assert!(p.selected.contains("mov"));
}
