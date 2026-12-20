mod segmented;
use crate::{
    cache_settings::{Monitor, Page as CachePage, Tool},
    checkbox::Checkbox,
    draw::{Canvas, Rect, PILL_INSET},
    hover::{Fade, Hover},
    icons::Icon,
    registry::{self, Selection, GROUPS},
    theme::{self, Mode, Palette},
};
use segmented::SegmentedControl;
#[cfg(test)]
use segmented::{indicator, segment};
use std::time::{Duration, Instant};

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

const GAP: f32 = 10.;
const PAD: f32 = 16.;
const INNER: f32 = WIDTH as f32 - 2. * MARGIN;
const CARD_W: f32 = (INNER - 2. * GAP) / 3.;
const CARD_H: f32 = 64.;
const TAB_MARK_H: f32 = 4.;
const TAB_MARK_Y: f32 = CARD_H - TAB_MARK_H;
const TAB_TEXT_TOP: f32 = (TAB_MARK_Y - 48.) * 0.5;
const GROUP_RADIUS: f32 = 14.;
const PANEL_TOP: f32 = CARD_H + GAP;
const LEFT: f32 = MARGIN + PAD;
const RIGHT: f32 = WIDTH as f32 - LEFT;
const NAV: [Action; 3] = [Action::Tab(0), Action::Tab(1), Action::Cache];
const TOOLBAR: f32 = PANEL_TOP + PAD / 2.;
const SELECT_ALL: Rect = [LEFT, TOOLBAR, 68., ACTION_H];
const FILMSTRIP: Rect = [LEFT + SELECT_ALL[2] + GAP, TOOLBAR, 96., ACTION_H];
const PAGER_WIDTH: f32 = 80.;
const PAGER: Rect = [RIGHT - PAGER_WIDTH, TOOLBAR, PAGER_WIDTH, ACTION_H];
const PAGE_LABEL: Rect = [PAGER[0] - 8. - 48., TOOLBAR, 48., ACTION_H];
const FRAME_LEFT: f32 = FILMSTRIP[0] + FILMSTRIP[2] + GAP;
const FRAME_START: f32 = FRAME_LEFT + 48.;
const FRAME_END: f32 = PAGE_LABEL[0] - GAP - 48.;
const FRAME_TRACK: Rect = [
    FRAME_START - 8.,
    TOOLBAR,
    FRAME_END - FRAME_START + 16.,
    ACTION_H,
];
const GRID_TOP: f32 = TOOLBAR + ACTION_H + GAP;
const CHIP_W: f32 = (RIGHT - LEFT - 5. * GAP) / 6.;
const CHIP_H: f32 = 38.;
const PANEL_BOTTOM: f32 = GRID_TOP + 4. * CHIP_H + 3. * GAP + PAD;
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

pub const HEIGHT: i32 = (CAPTION + FOOTER + ACTION_H + MARGIN) as i32;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Action {
    Frame,
    Update,
    Minimize,
    Close,
    SelectAll,
    Filmstrip,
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
    fn set_at(&mut self, v: f32, now: Instant) {
        if v != self.to {
            self.from = self.value_at(now);
            self.to = v;
            self.since = now;
        }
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
// Barycentric weights keep the marker, tab colors and connecting curves in
// sync, including when a click interrupts a jump across the middle tab.
struct TabSlide {
    from: [f32; 3],
    target: usize,
    progress: Fade,
}
impl TabSlide {
    fn settled(target: usize) -> Self {
        Self {
            from: [0.; 3],
            target,
            progress: Fade::new(1., 1., Instant::now(), Duration::ZERO),
        }
    }
    fn weights(&self, now: Instant) -> [f32; 3] {
        let t = self.progress.value(now);
        let mut weights = self.from.map(|v| v * (1. - t));
        weights[self.target] += t;
        weights
    }
    fn select(&mut self, target: usize, now: Instant) {
        if target == self.target {
            return;
        }
        self.from = self.weights(now);
        self.target = target;
        let distance = (Self::position(self.from) - target as f32).abs();
        let duration = Duration::from_millis(180 + (60. * distance) as u64);
        self.progress = Fade::new(0., 1., now, duration);
    }
    fn position(weights: [f32; 3]) -> f32 {
        weights[1] + 2. * weights[2]
    }
}

pub struct Panel {
    pub percent: u8,
    pub drag_percent: Option<u8>,
    pub updater: crate::update::Updater,
    pub cache: Option<CachePage>,
    pub usage: String,
    pub monitor: Option<Monitor>,
    total_formats: usize,
    themes: SegmentedControl<Mode>,
    pub app_icons: Checkbox,
    refresh_provider: bool,
    saved: Selection,
    selected: Selection,
    tabs: TabSlide,
    media: usize,
    page: [usize; 2],
    select_all: Checkbox,
    pub filmstrip: Checkbox,
    pub hover: Hover<Action>,
    pub pressed: Option<Action>,
    pub error: Option<String>,
}
const fn group(i: usize) -> Rect {
    [MARGIN + (CARD_W + GAP) * i as f32, 0., CARD_W, CARD_H]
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
fn chip(i: usize) -> Rect {
    [
        LEFT + (CHIP_W + GAP) * (i % 6) as f32,
        GRID_TOP + (CHIP_H + GAP) * (i / 6) as f32,
        CHIP_W,
        CHIP_H,
    ]
}
impl Panel {
    pub fn new() -> Self {
        Self {
            refresh_provider: registry::preview_needs_apply(),
            percent: crate::video_settings::frame_percent(),
            themes: segmented::themes(Mode::load()),
            app_icons: Checkbox::new(registry::app_icons_visible()),
            filmstrip: Checkbox::new(registry::filmstrip()),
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
            usage: "…".into(),
            monitor: None,
            total_formats: registry::formats().count(),
            themes: segmented::themes(Mode::Dark),
            app_icons: Checkbox::new(false),
            refresh_provider: false,
            saved,
            select_all: Checkbox::new(Self::all_selected(&selected, 0)),
            filmstrip: Checkbox::new(true),
            selected,
            tabs: TabSlide::settled(0),
            media: 0,
            page: [0; 2],
            hover: Hover::default(),
            pressed: None,
            error: None,
        }
    }
    fn save_mode(&self) -> SaveMode {
        if self.saved.is_empty() && self.selected.is_empty() {
            SaveMode::Disabled
        } else if self.selected.is_empty()
            || (self.selected == self.saved && !self.refresh_provider)
        {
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
                if self.error.is_none() {
                    self.refresh_provider = false;
                }
                self.saved = actual;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn all_selected(sel: &Selection, i: usize) -> bool {
        GROUPS[i].split_whitespace().all(|e| sel.contains(e))
    }
    fn pages(&self) -> usize {
        GROUPS[self.media].split_whitespace().count().div_ceil(PAGE)
    }
    fn visible(&self) -> impl Iterator<Item = &'static str> {
        GROUPS[self.media]
            .split_whitespace()
            .skip(self.page[self.media] * PAGE)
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
        for (i, action) in NAV.into_iter().enumerate() {
            if inside(group(i)) {
                return Some(action);
            }
        }
        if self.cache.is_some() {
            return CACHE_BUTTONS
                .into_iter()
                .find(|(r, _, _)| inside(*r))
                .map(|(_, tool, _)| Action::CacheTool(tool));
        }
        if inside(APP_ICONS) {
            return Some(Action::AppIcons);
        }
        if let Some(action) = self.themes.hit(x, y) {
            return Some(action);
        }
        if inside(SELECT_ALL) {
            return Some(Action::SelectAll);
        }
        if self.media == 1 {
            if inside(FILMSTRIP) {
                return Some(Action::Filmstrip);
            }
            if inside(FRAME_TRACK) {
                return Some(Action::Frame);
            }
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
    pub fn media_tab(&self) -> Action {
        Action::Tab(self.media)
    }
    #[cfg(test)]
    pub fn restore_theme(&mut self, mode: Mode) {
        self.themes = segmented::themes(mode);
    }
    #[cfg(test)]
    pub fn settle_tabs(&mut self) {
        self.tabs = TabSlide::settled(self.tabs.target);
    }
    pub fn moving(&self) -> bool {
        let now = Instant::now();
        self.tabs.progress.running(now)
            || self.themes.running(now)
            || self.hover.running(now)
            || self.app_icons.running(now)
            || self.select_all.running(now)
            || self.filmstrip.running(now)
    }
    pub fn act(&mut self, a: Action) {
        match a {
            Action::Tab(i) => {
                self.tabs.select(i, Instant::now());
                self.cache = None;
                if self.media != i {
                    self.media = i;
                    self.select_all = Checkbox::new(Self::all_selected(&self.selected, i));
                }
            }
            _ if self.cache.is_some() => (),
            Action::Frame
            | Action::Filmstrip
            | Action::Update
            | Action::Minimize
            | Action::Close
            | Action::AppIcons
            | Action::CacheTool(_) => (),
            Action::Cache => {
                self.tabs.select(2, Instant::now());
                self.load_cache();
            }
            Action::Save => self.commit(|formats| {
                registry::apply(formats)?;
                Ok(registry::current())
            }),
            Action::Theme(mode) => self.themes.select(mode, Instant::now()),
            Action::Chip(e) => {
                if !self.selected.remove(e) {
                    self.selected.insert(e);
                }
                self.sync_all();
            }
            Action::SelectAll => {
                let clear = Self::all_selected(&self.selected, self.media);
                for e in GROUPS[self.media].split_whitespace() {
                    if clear {
                        self.selected.remove(e);
                    } else {
                        self.selected.insert(e);
                    }
                }
                self.sync_all();
            }
            Action::Next => self.page[self.media] = (self.page[self.media] + 1) % self.pages(),
            Action::Prev => {
                self.page[self.media] = (self.page[self.media] + self.pages() - 1) % self.pages()
            }
        }
    }
    fn sync_all(&mut self) {
        self.select_all.set_checked(
            Self::all_selected(&self.selected, self.media),
            Instant::now(),
        );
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
            Action::Tab(_) | Action::Cache => (palette.hover_rgb, 13.),
            _ => (palette.hover_rgb, 25.),
        };
        let overlay = |color| match a {
            Action::Tab(_) | Action::Cache => c.box_at(r, GROUP_RADIUS, color),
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
        self.paint_tabs(c, palette, now);
        if let Some(page) = &self.cache {
            self.paint_cache(c, page, palette);
            return;
        }
        self.select_all.paint(
            c,
            SELECT_ALL,
            "全选",
            palette,
            palette.accent[self.media],
            self.hover.value(Action::SelectAll, now),
        );
        if self.media == 1 {
            self.filmstrip.paint(
                c,
                FILMSTRIP,
                "胶片边框",
                palette,
                palette.accent[1],
                self.hover.value(Action::Filmstrip, now),
            );
            self.paint_frame_slider(c, palette);
        }
        self.paint_pager(c, palette);
        for (i, e) in self.visible().enumerate() {
            let r = chip(i);
            let on = self.selected.contains(e);
            c.pill(
                r,
                if on {
                    palette.tint[self.media]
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
                    palette.accent[self.media]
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
            palette.accent[0],
            self.hover.value(Action::AppIcons, now),
        );
        self.paint_save(c, palette);
    }

    fn paint_frame_slider(&self, c: &Canvas, palette: &Palette) {
        let percent = self.drag_percent.unwrap_or(self.percent);
        let x = FRAME_START + (FRAME_END - FRAME_START) * f32::from(percent) / 100.;
        let y = TOOLBAR + ACTION_H / 2.;
        let accent = palette.accent[1];
        c.text(
            [FRAME_LEFT, TOOLBAR, 36., ACTION_H],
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
            [FRAME_END + 10., TOOLBAR, 42., ACTION_H],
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
            &format!("{} / {}", self.page[self.media] + 1, self.pages()),
            13.,
            palette.text,
            false,
            true,
        );
    }

    fn paint_tabs(&self, c: &Canvas, palette: &Palette, now: Instant) {
        let weights = self.tabs.weights(now);
        let bottom = if self.cache.is_some() {
            CACHE_BOTTOM
        } else {
            PANEL_BOTTOM
        };
        let body = [MARGIN, PANEL_TOP, INNER, bottom - PANEL_TOP];
        let inactive = theme::mix(palette.bg, palette.card, 0.46);
        if self.tabs.progress.running(now) {
            c.box_at(body, GROUP_RADIUS, palette.card);
        }
        for (i, weight) in weights.into_iter().enumerate() {
            let r = group(i);
            if weight < 1. {
                c.box_at(r, GROUP_RADIUS, inactive);
            }
            if weight > 0. {
                let alpha = (weight * 255.).round() as u32;
                c.tab_panel(
                    body,
                    r,
                    GROUP_RADIUS,
                    (palette.card & 0xffffff) | (alpha << 24),
                );
            }
        }
        let mid = MARGIN + CARD_W * 0.5 + (CARD_W + GAP) * TabSlide::position(weights);
        let accent = theme::mix(palette.accent[0], palette.accent[1], weights[1]);
        c.pill([mid - 26., TAB_MARK_Y, 52., TAB_MARK_H], accent);
        for (i, action) in NAV.into_iter().enumerate() {
            let r = group(i);
            let mid = r[0] + r[2] * 0.5;
            if self.tabs.target != i {
                self.feedback(c, palette, r, action);
            }
            let color = theme::mix(
                palette.body,
                palette.accent[usize::from(i == 1)],
                weights[i],
            );
            let icon = [Icon::Photo, Icon::Video, Icon::Settings][i];
            let top = TAB_TEXT_TOP;
            icon.draw(c, mid - 32., top + 3., 21., color);
            c.text(
                [mid - 6., top, 42., 26.],
                ["图片", "视频", "缓存"][i],
                16.,
                color,
                true,
                true,
            );
            let detail = if let Some(group) = GROUPS.get(i) {
                let formats = group.split_whitespace();
                let count = formats
                    .clone()
                    .filter(|ext| self.selected.contains(ext))
                    .count();
                format!("{count}/{} 项", formats.count())
            } else {
                self.usage.clone()
            };
            c.text(
                [r[0], top + 27., r[2], 22.],
                &detail,
                13.,
                palette.muted,
                false,
                true,
            );
        }
    }

    fn paint_save(&self, c: &Canvas, palette: &Palette) {
        let mode = self.save_mode();
        let (label, background, foreground) = match mode {
            SaveMode::Apply => ("应用", palette.primary[self.media], palette.ink),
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

// The cache tab shares the header but needs no format grid or footer.
const CACHE_TITLE: Rect = [LEFT, TOOLBAR, RIGHT - LEFT, ACTION_H];
const PATH_H: f32 = ACTION_H + 2. * PILL_INSET;
const CACHE_PATH: Rect = [LEFT, TOOLBAR + ACTION_H + GAP, RIGHT - LEFT, PATH_H];
const CACHE_ROW: f32 = CACHE_PATH[1] + CACHE_PATH[3] + GAP;
const CACHE_BOTTOM: f32 = CACHE_ROW + ACTION_H + PAD;
const CACHE_BUTTONS: [(Rect, Tool, &str); 2] = [
    (
        [LEFT, CACHE_ROW, 116., ACTION_H],
        Tool::OpenSystem,
        "打开目录",
    ),
    (
        [RIGHT - 116., CACHE_ROW, 116., ACTION_H],
        Tool::ClearSystem,
        "清除缓存",
    ),
];
impl Panel {
    pub fn update_cache(&mut self, tool: Tool) {
        if tool == Tool::ClearSystem {
            self.load_cache();
        }
    }
    fn load_cache(&mut self) {
        let page = CachePage::load();
        if let Some(monitor) = &mut self.monitor {
            monitor.measure(page.clone());
        } else {
            self.usage = crate::cache_settings::size(None);
        }
        self.cache = Some(page);
    }
    fn paint_cache(&self, c: &Canvas, page: &CachePage, palette: &Palette) {
        c.text(
            CACHE_TITLE,
            "Windows 缩略图缓存",
            17.,
            palette.text,
            true,
            false,
        );
        c.pill(CACHE_PATH, palette.bg);
        let [x, y, w, h] = CACHE_PATH;
        c.path_text(
            [x + PAD, y, w - 2. * PAD, h],
            &page.system.to_string_lossy(),
            palette.text,
        );
        for (r, tool, label) in CACHE_BUTTONS {
            let (icon, bg, fg) = match tool {
                Tool::OpenSystem => (Icon::Open, palette.button, palette.text),
                Tool::ClearSystem => (Icon::Clear, palette.warning_bg, palette.warning),
            };
            c.pill(r, bg);
            self.feedback(c, palette, r, Action::CacheTool(tool));
            icon.label(c, r, label, fg, false);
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
    fn preview_refresh_applies_the_same_formats_once() {
        let mut p = Panel::from_saved(Selection::from(["mp4", "jpg"]));
        p.refresh_provider = true;
        assert_eq!(p.save_mode(), SaveMode::Apply);
        p.commit(|_| Err(std::io::Error::other("busy")));
        assert_eq!(p.save_mode(), SaveMode::Apply);
        p.commit(|s| {
            assert_eq!(s, &Selection::from(["mp4", "jpg"]));
            Ok(s.clone())
        });
        assert_eq!(p.save_mode(), SaveMode::Cancel);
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
    fn segmented_pill_stretches_recoils_and_settles_in_either_direction() {
        for (from, to) in [(0., 1.), (1., 0.)] {
            let motion = Motion {
                from,
                to,
                ..Motion::new(from, 0.42)
            };
            let mid = motion.sample(0.30);
            assert_eq!(indicator(THEMES, mid)[2], segment(THEMES, 0)[2] + 26.);
            assert_eq!(motion.sample(0.), from);
            assert_eq!(motion.sample(0.60), to);
            assert!((motion.sample(0.80) - to).abs() > 0.06);
            assert_eq!(motion.sample(1.), to);
            assert_eq!(motion.sample(2.), to);
            for step in 0..=100 {
                let t = motion.sample(step as f32 / 100.);
                assert!((0.0..=1.0).contains(&t));
            }
        }
    }
    #[test]
    fn theme_control_keeps_its_inset_during_motion() {
        let track = THEMES;
        for step in -20..=120 {
            let [x, y, w, h] = indicator(track, step as f32 / 100.);
            assert!(x >= track[0] + 3.);
            assert!(x + w <= track[0] + track[2] - 3.);
            assert_eq!(y, track[1] + 3.);
            assert_eq!(h, track[3] - 6.);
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
                assert_eq!((p.media, p.page[p.media]), (1, 1));
            }
        }
    }

    #[test]
    fn tab_animation_is_continuous_on_reversal_and_skips_unselected_tabs() {
        let now = Instant::now();
        let mut tabs = TabSlide::settled(0);
        assert!(!tabs.progress.running(now));
        tabs.select(2, now);
        let mid = now + Duration::from_millis(150);
        assert_eq!(tabs.weights(mid), [0.5, 0., 0.5]);
        assert_eq!(TabSlide::position(tabs.weights(mid)), 1.);
        tabs.select(0, mid);
        assert_eq!(tabs.weights(mid), [0.5, 0., 0.5]);
        let reverse = mid + Duration::from_millis(75);
        let before = tabs.weights(reverse);
        assert!(TabSlide::position(before) < 1.);
        tabs.select(1, reverse);
        assert_eq!(before, tabs.weights(reverse));
        tabs.select(1, reverse + Duration::from_millis(150));
        let end = reverse + Duration::from_millis(301);
        assert_eq!(tabs.weights(end), [0., 1., 0.]);
        assert!(!tabs.progress.running(end));
    }

    #[test]
    fn tabs_preserve_selection_and_each_page() {
        let mut p = Panel::from_saved(Selection::from(["png", "mp4"]));
        p.act(Action::Next);
        for i in [1, 2, 0, 0, 2, 1] {
            let [x, y, w, h] = group(i);
            for point in [x + 2., x + w / 2., x + w - 2.] {
                let action = p.hit(point, CAPTION + y + h / 2.).unwrap();
                assert!(action == NAV[i]);
                p.act(action);
                assert_eq!(p.cache.is_some(), i == 2);
                if i < 2 {
                    assert_eq!(p.media, i);
                    assert_eq!(p.page[i], 1 - i);
                }
                assert_eq!(p.selected, p.saved);
            }
        }
    }
    #[test]
    fn select_all_covers_the_current_category_across_pages() {
        for i in 0..2 {
            let mut p = Panel::from_saved(Selection::from(["png", "mp4"]));
            p.act(Action::Tab(i));
            p.act(Action::Next);
            let [x, y, w, h] = SELECT_ALL;
            let action = p.hit(x + w / 2., CAPTION + y + h / 2.).unwrap();
            assert!(action == Action::SelectAll);
            assert!(!p.select_all.checked());
            let other = ["mp4", "png"][i];
            p.act(action);
            assert!(p.select_all.checked());
            assert!(Panel::all_selected(&p.selected, i));
            assert_eq!(p.selected.len(), GROUPS[i].split_whitespace().count() + 1);
            p.act(action);
            assert_eq!(p.selected, Selection::from([other]));
            assert!(!p.select_all.checked());
            assert_eq!(p.page[i], 1);
            p.act(action);
            p.act(Action::Chip(GROUPS[i].split_whitespace().next().unwrap()));
            assert!(!p.select_all.checked());
            p.act(Action::Tab(1 - i));
            assert!(!p.select_all.checked());
        }
    }
    #[test]
    fn filmstrip_is_video_only_and_separate_from_select_all_and_frame() {
        let mut p = Panel::from_saved(Selection::new());
        let [x, y, w, h] = FILMSTRIP;
        for i in 0..2 {
            p.act(Action::Tab(i));
            for dx in [1., w / 2., w - 1.] {
                assert!(
                    p.hit(x + dx, CAPTION + y + h / 2.) == (i == 1).then_some(Action::Filmstrip)
                );
            }
        }
        const {
            assert!(SELECT_ALL[0] + SELECT_ALL[2] < FILMSTRIP[0]);
            assert!(FILMSTRIP[0] + FILMSTRIP[2] < FRAME_LEFT);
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
            assert_eq!(p.page[p.media], p.pages() - 1);
            p.act(next);
            assert_eq!(p.page[p.media], 0);
            assert_eq!(p.selected, p.saved);
        }
    }

    #[test]
    fn cache_header_and_action_rows_are_separate() {
        const {
            assert!(CACHE_BOTTOM < FOOTER);
        }
        assert_eq!(CACHE_TITLE[1], SELECT_ALL[1]);
        assert_eq!(CACHE_TITLE[1] + CACHE_TITLE[3] + GAP, CACHE_PATH[1]);
        assert_eq!(CACHE_PATH[1] + CACHE_PATH[3] + GAP, CACHE_ROW);
        assert_eq!(CACHE_BUTTONS[0].0[0], LEFT);
        assert_eq!(CACHE_BUTTONS[1].0[0] + CACHE_BUTTONS[1].0[2], RIGHT);
        assert_eq!(CACHE_ROW + ACTION_H + PAD, CACHE_BOTTOM);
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
            assert_eq!(card[2..], group(2)[2..]);
            assert_eq!(card[0] + card[2] + GAP, group(i + 1)[0]);
        }
        for r in [THEMES, APP_ICONS, SAVE] {
            assert_eq!(r[1], FOOTER);
            assert_eq!(r[3], ACTION_H);
            assert_eq!(HEIGHT as f32 - CAPTION - r[1] - r[3], MARGIN);
        }
        assert_eq!(group(0)[0], THEMES[0]);
        assert_eq!((CAPTION - ICON_SIDE) / 2., MARGIN);
        assert_eq!(WIDTH as f32 - SAVE[0] - SAVE[2], MARGIN);
        assert_eq!(PANEL_TOP - CARD_H, GAP);
        assert_eq!(TOOLBAR - PANEL_TOP, PAD / 2.);
        assert_eq!((WIDTH, HEIGHT), (640, 422));
        assert_eq!(WIDTH as f32 - INNER, 2. * MARGIN);
        assert_eq!(group(2)[0] + group(2)[2], SAVE[0] + SAVE[2]);
        assert_eq!(chip(0)[0], SELECT_ALL[0]);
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
        p.act(Action::SelectAll);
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
    assert!(p.hit(group(2)[0] + CARD_W / 2., CAPTION + CARD_H / 2.) == Some(Action::Cache));
    assert!(p
        .hit(THEMES[0] + THEMES[2] + GAP / 2., CAPTION + FOOTER + 20.)
        .is_none());
    p.act(Action::Cache);
    assert!(crate::frame::MAIN.contains(LEFT, CAPTION + CACHE_ROW + ACTION_H));
    for [x, y, w, h] in [THEMES, APP_ICONS, SAVE] {
        assert!(p.hit(x + w / 2., CAPTION + y + h / 2.).is_none());
    }
    p.act(Action::Next);
    p.act(Action::SelectAll);
    for [x, top, w, h] in [CACHE_TITLE, CACHE_PATH] {
        assert!(p.hit(x + w / 2., CAPTION + top + h / 2.).is_none());
    }
    assert!(p
        .hit(LEFT + 128., CAPTION + TOOLBAR + ACTION_H / 2.)
        .is_none());
    assert!(p
        .hit(RIGHT - 20., CAPTION + CACHE_PATH[1] + PATH_H / 2.)
        .is_none());
    for (r, t, _) in CACHE_BUTTONS {
        assert!(p.hit(r[0] + 2., CAPTION + r[1] + 2.) == Some(Action::CacheTool(t)));
    }
    p.act(p.media_tab());
    assert_eq!(p.page[p.media], 1);
    assert_eq!(p.media, 1);
    assert_eq!(p.selected.len(), 1);
    assert!(p.selected.contains("mov"));
}
