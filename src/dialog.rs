//! Shared owned modal for confirmations and errors. Rendering, hit testing,
//! and mouse feedback use the same geometry at every monitor scale.
use crate::{
    draw::{Canvas, Rect},
    frame::{self, Shape},
    hover::{Fade, Hover},
    icons::Icon,
    theme::{Mode, Palette},
};
use std::{
    path::Path,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const OPEN: Duration = Duration::from_millis(180);
const DISMISS: Duration = Duration::from_millis(120);
const WIDTH: f32 = 444.;
const PAD: f32 = 24.;
const CLOSE: Rect = [WIDTH - 48., 18., 30., 30.];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Update,
    Clear,
    Change,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Cancel,
    Accept,
    Close,
}

struct Dialog {
    colors: Palette,
    kind: Kind,
    title: &'static str,
    body: String,
    path: Option<String>,
    hover: Hover<Button>,
    fade: Fade,
    pressed: Option<Button>,
    focus: Button,
    result: Option<bool>,
}

pub fn confirm(
    owner: HWND,
    mode: Mode,
    kind: Kind,
    title: &'static str,
    body: &str,
    path: Option<&Path>,
) -> bool {
    Dialog::new(mode, kind, title, body.into(), path).show(owner)
}
pub fn error(owner: HWND, mode: Mode, title: &'static str, body: String) {
    Dialog::new(mode, Kind::Error, title, body, None).show(owner);
}

impl Dialog {
    fn new(mode: Mode, kind: Kind, title: &'static str, body: String, path: Option<&Path>) -> Self {
        Self {
            colors: Palette::at(mode.position()),
            kind,
            title,
            body,
            path: path.map(|p| p.display().to_string()),
            hover: Hover::default(),
            fade: Fade::new(0., 1., Instant::now(), OPEN),
            pressed: None,
            result: None,
            focus: if kind == Kind::Error {
                Button::Accept
            } else {
                Button::Cancel
            },
        }
    }
    fn extra_height(&self) -> f32 {
        if self.kind != Kind::Error {
            return 0.;
        }
        // Leave room for multiline system messages and the recovery hint.
        let lines: usize = self
            .body
            .lines()
            .map(|s| s.chars().count().div_ceil(26).max(1))
            .sum();
        (lines.clamp(3, 8) - 3) as f32 * 22.
    }
    fn shape(&self) -> Shape {
        Shape {
            width: WIDTH,
            height: if self.path.is_some() {
                242.
            } else {
                198. + self.extra_height()
            },
        }
    }
    fn rect(&self, button: Button) -> Rect {
        let y = self.shape().height - PAD - 38.;
        match button {
            Button::Close => CLOSE,
            Button::Accept => [WIDTH - PAD - 112., y, 112., 38.],
            Button::Cancel => [WIDTH - PAD - 112. - 10. - 96., y, 96., 38.],
        }
    }
    fn hit(&self, x: f32, y: f32) -> Option<Button> {
        [Button::Close, Button::Accept, Button::Cancel]
            .into_iter()
            .find(|&button| {
                if self.kind == Kind::Error && button == Button::Cancel {
                    return false;
                }
                let [l, t, w, h] = self.rect(button);
                (l..l + w).contains(&x) && (t..t + h).contains(&y)
            })
    }
    fn finish(&mut self, accepted: bool, now: Instant) {
        if self.result.is_none() {
            // A second click or Enter during fade-out must not change the decision.
            self.result = Some(accepted);
            self.fade = Fade::new(self.fade.value(now), 0., now, DISMISS);
        }
    }
    fn key(&mut self, key: u16) {
        if self.result.is_some() {
            return;
        }
        match key {
            VK_ESCAPE => self.finish(false, Instant::now()),
            VK_RETURN | VK_SPACE => self.finish(self.focus == Button::Accept, Instant::now()),
            VK_TAB | VK_LEFT | VK_RIGHT if self.kind != Kind::Error => {
                self.focus = match key {
                    VK_LEFT => Button::Cancel,
                    VK_RIGHT => Button::Accept,
                    _ if self.focus == Button::Cancel => Button::Accept,
                    _ => Button::Cancel,
                }
            }
            _ => (),
        }
    }
    fn feedback(&self, c: &Canvas, b: Button) {
        let intensity = self.hover.value(b, Instant::now());
        if intensity > 0. {
            let rgb = if self.pressed == Some(b) {
                0
            } else {
                self.colors.hover_rgb
            };
            c.pill(
                self.rect(b),
                rgb | (((intensity * 32.).round() as u32) << 24),
            );
        }
    }
    fn paint(&self, c: &Canvas) {
        let palette = &self.colors;
        let (symbol, accent, badge, action, button_icon) = match self.kind {
            Kind::Update => (
                Icon::Update,
                palette.accent[0],
                palette.tint[0],
                "立即更新",
                Icon::Update,
            ),
            Kind::Clear => (
                Icon::Clear,
                palette.warning,
                palette.warning_bg,
                "清除",
                Icon::Clear,
            ),
            Kind::Change => (
                Icon::Pick,
                palette.accent[0],
                palette.tint[0],
                "切换目录",
                Icon::Apply,
            ),
            Kind::Error => (
                Icon::Cancel,
                palette.warning,
                palette.warning_bg,
                "知道了",
                Icon::Apply,
            ),
        };
        c.clear(palette.card);
        c.pill([PAD, 18., 36., 36.], badge);
        symbol.draw(c, PAD + 8., 26., 20., accent);
        c.text(
            [PAD + 48., 18., WIDTH - 138., 36.],
            self.title,
            17.,
            palette.text,
            true,
            false,
        );
        self.feedback(c, Button::Close);
        let (x, y) = (CLOSE[0] + 15., CLOSE[1] + 15.);
        for d in [-4.5, 4.5] {
            c.lines(&[(x - 4.5, y + d), (x + 4.5, y - d)], 1.5, palette.muted);
        }
        let body_height = if self.path.is_some() {
            52.
        } else {
            66. + self.extra_height()
        };
        c.paragraph(
            [PAD, 68., WIDTH - 2. * PAD, body_height],
            &self.body,
            palette.body,
        );
        if let Some(path) = &self.path {
            c.box_at([PAD, 128., WIDTH - 2. * PAD, 36.], 9., palette.bg);
            c.path_text(
                [PAD + 10., 128., WIDTH - 2. * PAD - 20., 36.],
                path,
                palette.text,
            );
        }
        for b in [Button::Cancel, Button::Accept] {
            if self.kind == Kind::Error && b == Button::Cancel {
                continue;
            }
            let rect = self.rect(b);
            let primary = b == Button::Accept;
            let fill = if !primary {
                palette.secondary
            } else if self.kind == Kind::Clear {
                palette.danger
            } else {
                palette.primary[0]
            };
            c.pill(rect, fill);
            if self.focus == b && self.kind != Kind::Error {
                c.pill(rect, 0x16000000 | palette.hover_rgb);
            }
            self.feedback(c, b);
            if primary {
                button_icon.label(c, rect, action, palette.ink, true);
            } else {
                Icon::Cancel.label(c, rect, "取消", palette.text, false);
            }
        }
    }
    fn show(self, owner: HWND) -> bool {
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = w!("barrox.Modal");
            let mut wc = WNDCLASSW::default();
            if GetClassInfoW(instance, class, &mut wc) == 0 {
                wc.hInstance = instance;
                wc.lpszClassName = class;
                wc.lpfnWndProc = Some(procedure);
                wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
                if RegisterClassW(&wc) == 0 {
                    return false;
                }
            }
            let dpi = if owner.is_null() {
                GetDpiForSystem()
            } else {
                GetDpiForWindow(owner)
            };
            let size = self.shape().size(dpi);
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(
                MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            );
            let work = monitor.rcWork;
            let mut center = work;
            if !owner.is_null() {
                GetWindowRect(owner, &mut center);
            }
            let x = ((center.left + center.right - size.cx) / 2)
                .clamp(work.left, (work.right - size.cx).max(work.left));
            let y = ((center.top + center.bottom - size.cy) / 2)
                .clamp(work.top, (work.bottom - size.cy).max(work.top));
            let mut state = Box::new(self);
            let title = state.title.encode_utf16().chain([0]).collect::<Vec<_>>();
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                class,
                title.as_ptr(),
                WS_POPUP,
                x,
                y,
                size.cx,
                size.cy,
                owner,
                null_mut(),
                instance,
                (&raw mut *state).cast(),
            );
            if hwnd.is_null() {
                return false;
            }
            let opening = if SetTimer(hwnd, 1, 16, None) != 0 {
                OPEN
            } else {
                Duration::ZERO
            };
            state.fade = Fade::new(0., 1., Instant::now(), opening);
            ShowWindow(hwnd, SW_SHOW);
            SetActiveWindow(hwnd);
            SetFocus(hwnd);
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
            let mut msg = MSG::default();
            let mut closing = false;
            while IsWindow(hwnd) != 0 {
                let status = GetMessageW(&mut msg, null_mut(), 0, 0);
                if status <= 0 {
                    if status == 0 {
                        PostQuitMessage(msg.wParam as i32);
                    }
                    break;
                }
                // Keep the owner hit-testable so even its title bar can dismiss
                // the dialog. Consume its input here, including during fade-out.
                if !owner.is_null() && msg.hwnd == owner && owner_input(msg.message) {
                    if outside_press(msg.message) {
                        state.finish(false, Instant::now());
                    }
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if state.result.is_some() {
                    if !state.fade.running(Instant::now()) {
                        break;
                    }
                    if !closing {
                        closing = true;
                        if SetTimer(hwnd, 1, 16, None) == 0 {
                            break;
                        }
                    }
                }
            }
            if !owner.is_null() && IsWindow(owner) != 0 && GetActiveWindow() == hwnd {
                SetActiveWindow(owner);
            }
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
            state.result == Some(true)
        }
    }
}

fn owner_input(msg: u32) -> bool {
    matches!(msg, WM_MOUSEFIRST..=WM_MOUSELAST | WM_NCMOUSEMOVE..=WM_NCXBUTTONDBLCLK | WM_KEYFIRST..=WM_KEYLAST)
}

fn outside_press(msg: u32) -> bool {
    matches!(
        msg,
        WM_LBUTTONDOWN
            | WM_RBUTTONDOWN
            | WM_MBUTTONDOWN
            | WM_XBUTTONDOWN
            | WM_NCLBUTTONDOWN
            | WM_NCRBUTTONDOWN
            | WM_NCMBUTTONDOWN
            | WM_NCXBUTTONDOWN
    )
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let info = &*(lp as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, info.lpCreateParams as isize);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    match msg {
        WM_PAINT => {
            let alpha = ((*ptr).fade.value(Instant::now()) * 255.).round() as u8;
            crate::paint_surface(hwnd, (*ptr).shape(), alpha, |c| (*ptr).paint(c));
        }
        WM_ERASEBKGND => return 1,
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pt);
            let (x, y) = frame::local(pt.x, pt.y, GetDpiForWindow(hwnd));
            if !(*ptr).shape().contains(x, y) {
                return HTTRANSPARENT as isize;
            }
            if (*ptr).result.is_none() && y < 60. && (*ptr).hit(x, y).is_none() {
                return HTCAPTION as isize;
            }
            return HTCLIENT as isize;
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            let s = (*ptr).shape().size(wp as u16 as u32);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                s.cx,
                s.cy,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            InvalidateRect(hwnd, null(), 0);
        }
        WM_ACTIVATE if wp as u16 as u32 == WA_INACTIVE => {
            // Clicks in another application never enter our message queue.
            if [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
                .into_iter()
                .any(|vk| GetAsyncKeyState(vk as i32) < 0)
            {
                (*ptr).finish(false, Instant::now());
                PostMessageW(hwnd, WM_NULL, 0, 0);
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_CLOSE => {
            (*ptr).finish(false, Instant::now());
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
        WM_KEYDOWN => {
            if lp & (1 << 30) == 0 {
                (*ptr).key(wp as u16);
            }
            InvalidateRect(hwnd, null(), 0);
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            if (*ptr).result.is_some() {
                return 0;
            }
            let (x, y) = frame::local(
                lp as i16 as i32,
                (lp >> 16) as i16 as i32,
                GetDpiForWindow(hwnd),
            );
            let hit = (*ptr).hit(x, y);
            if (*ptr).hover.set(hit, Instant::now()) {
                SetTimer(hwnd, 1, 16, None);
            }
            SetCursor(LoadCursorW(
                null_mut(),
                if hit.is_some() { IDC_HAND } else { IDC_ARROW },
            ));
            if msg == WM_MOUSEMOVE {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                });
            } else if msg == WM_LBUTTONDOWN {
                (*ptr).pressed = hit;
                SetCapture(hwnd);
                InvalidateRect(hwnd, null(), 0);
            } else {
                let pressed = (*ptr).pressed.take();
                ReleaseCapture();
                if hit.is_some() && hit == pressed {
                    (*ptr).finish(hit == Some(Button::Accept), Instant::now());
                }
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_CAPTURECHANGED => {
            (*ptr).pressed = None;
            InvalidateRect(hwnd, null(), 0);
        }
        0x02a3 => {
            if (*ptr).hover.set(None, Instant::now()) {
                SetTimer(hwnd, 1, 16, None);
            }
        }
        WM_TIMER => {
            let now = Instant::now();
            if !(*ptr).fade.running(now) && !(*ptr).hover.running(now) {
                KillTimer(hwnd, 1);
            }
            InvalidateRect(hwnd, null(), 0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outside_press_cancels_even_during_opening() {
        let mut d = Dialog::new(Mode::Dark, Kind::Clear, "确认", String::new(), None);
        let start = Instant::now();
        d.fade = Fade::new(0., 1., start, OPEN);
        let mid = start + OPEN / 2;
        assert_eq!(d.fade.value(mid), 0.5);
        d.key(VK_RIGHT);
        d.finish(false, mid);
        d.key(VK_RETURN);
        d.finish(true, mid);
        assert_eq!(d.result, Some(false));
        assert_eq!(d.fade.value(mid), 0.5);
        assert_eq!(d.fade.value(mid + DISMISS / 2), 0.25);
        assert_eq!(d.fade.value(mid + DISMISS), 0.);
        assert!(!d.fade.running(mid + DISMISS));
    }

    #[test]
    fn owner_clicks_are_consumed_without_dismissing_on_hover() {
        for msg in [
            WM_LBUTTONDOWN,
            WM_NCLBUTTONDOWN,
            WM_RBUTTONDOWN,
            WM_NCRBUTTONDOWN,
        ] {
            assert!(owner_input(msg) && outside_press(msg));
        }
        for msg in [
            WM_MOUSEMOVE,
            WM_NCMOUSEMOVE,
            WM_LBUTTONUP,
            WM_MOUSEWHEEL,
            WM_KEYDOWN,
        ] {
            assert!(owner_input(msg) && !outside_press(msg));
        }
        for msg in [WM_PAINT, WM_TIMER, WM_DPICHANGED] {
            assert!(!owner_input(msg));
        }
    }

    #[test]
    fn confirm_requires_explicit_choice() {
        for kind in [Kind::Clear, Kind::Change, Kind::Update] {
            let mut d = Dialog::new(Mode::Dark, kind, "确认", String::new(), None);
            d.key(VK_RETURN);
            assert_eq!(d.result, Some(false));
            let mut d = Dialog::new(
                Mode::Dark,
                kind,
                "确认",
                String::new(),
                Some(Path::new("D:\\")),
            );
            d.key(VK_TAB);
            d.key(VK_ESCAPE);
            assert_eq!(d.result, Some(false));
            let mut d = Dialog::new(Mode::Dark, kind, "确认", String::new(), None);
            d.key(VK_RIGHT);
            d.key(VK_RETURN);
            assert_eq!(d.result, Some(true));
        }
    }
    #[test]
    fn click_regions_follow_dialog_height() {
        for path in [None, Some(Path::new("D:\\"))] {
            for kind in [Kind::Clear, Kind::Change, Kind::Update, Kind::Error] {
                let d = Dialog::new(Mode::Dark, kind, "确认", String::new(), path);
                for b in [Button::Accept, Button::Cancel, Button::Close] {
                    let [x, y, w, h] = d.rect(b);
                    let hit = d.hit(x + w / 2., y + h / 2.);
                    assert!(x + w <= d.shape().width && y + h <= d.shape().height);
                    if kind == Kind::Error && b == Button::Cancel {
                        assert!(hit.is_none())
                    } else {
                        assert!(hit == Some(b))
                    }
                }
                assert!(d.hit(20., 80.).is_none());
            }
        }
    }
}
