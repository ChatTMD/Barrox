#![windows_subsystem = "windows"]
mod cache_settings;
mod checkbox;
mod dialog;
mod draw;
mod frame;
mod hover;
mod icons;
mod id;
mod panel;
mod registry;
mod theme;
mod update;
mod video_settings;

use panel::{Action, Panel};
use std::ptr::{null, null_mut};
use std::result::Result::Ok;
use std::time::Instant;
use windows_sys::{
    w,
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

unsafe fn paint_surface(
    hwnd: HWND,
    shape: frame::Shape,
    opacity: u8,
    render: impl FnOnce(&draw::Canvas),
) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut rc = RECT::default();
    GetClientRect(hwnd, &mut rc);
    if rc.right > 0 && rc.bottom > 0 && IsIconic(hwnd) == 0 {
        let mem = CreateCompatibleDC(dc);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: rc.right,
                biHeight: -rc.bottom,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() && !mem.is_null() {
            let old = SelectObject(mem, bitmap);
            let scale = GetDpiForWindow(hwnd) as f32 / 96.;
            {
                let canvas = draw::Canvas::new(mem, scale);
                canvas.translate(frame::PAD, frame::PAD);
                render(&canvas);
            }
            GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(
                bits.cast::<u32>(),
                rc.right as usize * rc.bottom as usize,
            );
            shape.composite(pixels, rc.right as usize, scale);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: opacity,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let size = SIZE {
                cx: rc.right,
                cy: rc.bottom,
            };
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                null(),
                &size,
                mem,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(mem, old);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !mem.is_null() {
            DeleteDC(mem);
        }
    }
    EndPaint(hwnd, &ps);
}

unsafe fn update_hover(hwnd: HWND, panel: &mut Panel, action: Option<Action>) {
    if panel.hover.set(action, Instant::now()) {
        if action.is_some() {
            TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            });
        }
        SetTimer(hwnd, 1, 16, None);
        InvalidateRect(hwnd, null(), 0);
    }
}
// A page or update status change can move a button under a stationary pointer.
unsafe fn refresh_hover(hwnd: HWND, ptr: *mut Panel) {
    let mut point = POINT::default();
    let action = if GetCursorPos(&mut point) != 0 && WindowFromPoint(point) == hwnd {
        ScreenToClient(hwnd, &mut point);
        let (x, y) = frame::local(point.x, point.y, GetDpiForWindow(hwnd));
        (*ptr).hit(x, y)
    } else {
        None
    };
    update_hover(hwnd, &mut *ptr, action);
}
const UPDATE_TIMER: usize = 2;
unsafe fn save_percent(hwnd: HWND, state: *mut Panel, percent: u8) {
    if (*state).percent != percent {
        match registry::save_frame_percent(percent) {
            Ok(()) => (*state).percent = percent,
            Err(e) => dialog::error(hwnd, (*state).mode(), "无法保存取帧位置", e.to_string()),
        }
    }
    InvalidateRect(hwnd, null(), 0);
}
unsafe fn start_update(hwnd: HWND, panel: &mut Panel, manual: bool) {
    if !panel.updater.busy() && SetTimer(hwnd, UPDATE_TIMER, 120, None) != 0 {
        panel.updater.start(manual);
        InvalidateRect(hwnd, null(), 0);
    }
}
unsafe fn trigger(hwnd: HWND, ptr: *mut Panel, action: Action) {
    if (*ptr).updater.downloading && !matches!(action, Action::Minimize | Action::Close) {
        return;
    }
    match action {
        Action::Update => {
            if let Some(body) = (*ptr).updater.confirmation() {
                if preview() {
                    dialog::error(
                        hwnd,
                        (*ptr).mode(),
                        "开发预览",
                        "请在正式运行目录中进行更新".into(),
                    );
                    return;
                }
                if !dialog::confirm(
                    hwnd,
                    (*ptr).mode(),
                    dialog::Kind::Update,
                    "发现 Barrox 新版本",
                    &body,
                ) {
                    return;
                }
            }
            start_update(hwnd, &mut *ptr, true);
        }
        Action::Minimize => {
            ShowWindow(hwnd, SW_MINIMIZE);
            return;
        }
        Action::Close => {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            return;
        }
        Action::Filmstrip => {
            let wanted = !(*ptr).filmstrip.checked();
            match registry::save_filmstrip(wanted) {
                Ok(()) => (*ptr).filmstrip.set_checked(wanted, Instant::now()),
                Err(e) => dialog::error(hwnd, (*ptr).mode(), "无法保存胶片边框设置", e.to_string()),
            }
        }
        Action::AppIcons => {
            let wanted = !(*ptr).app_icons.checked();
            let actual = registry::set_app_icons(wanted);
            (*ptr).app_icons.set_checked(actual, Instant::now());
            if actual != wanted {
                dialog::error(
                    hwnd,
                    (*ptr).mode(),
                    "无法更改应用图标显示",
                    "资源管理器未保存此次更改，请检查文件夹选项。".into(),
                );
            }
        }
        Action::Theme(mode) => {
            if mode != (*ptr).mode() {
                (*ptr).act(action);
                if let Err(e) = mode.save() {
                    dialog::error(
                        hwnd,
                        mode,
                        "无法保存主题",
                        format!("本次切换仍然有效，下次启动时可能无法恢复。\n{e}"),
                    );
                }
            }
        }
        Action::CacheTool(tool) => {
            if let Some(page) = (*ptr).cache.clone() {
                page.run(hwnd, tool, (*ptr).mode());
                (*ptr).update_cache(tool);
            }
        }
        _ => {
            (*ptr).act(action);
            if let Some(reason) = (*ptr).error.take() {
                dialog::error(hwnd, (*ptr).mode(), "未能更新缩略图设置", reason);
            }
        }
    }
    refresh_hover(hwnd, ptr);
    if (*ptr).moving() {
        SetTimer(hwnd, 1, 16, None);
    }
    InvalidateRect(hwnd, null(), 0);
}
unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let info = &*(lp as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, info.lpCreateParams as isize);
    }
    let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Panel;
    if state.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    match msg {
        WM_ACTIVATE if wp as u16 as u32 != WA_INACTIVE => {
            let actual = registry::app_icons_visible();
            if (*state).app_icons.checked() != actual {
                (*state).app_icons = checkbox::Checkbox::new(actual);
                InvalidateRect(hwnd, null(), 0);
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_CREATE => {
            (*state).monitor = cache_settings::Monitor::start(hwnd).ok();
            if (*state).monitor.is_none() {
                (*state).usage = cache_settings::size(None);
            }
        }
        cache_settings::USAGE_READY => {
            if let Some(usage) = (*state)
                .monitor
                .as_ref()
                .and_then(cache_settings::Monitor::latest)
            {
                if usage != (*state).usage {
                    (*state).usage = usage;
                    InvalidateRect(hwnd, null(), 0);
                }
            }
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pt);
            let (x, y) = frame::local(pt.x, pt.y, GetDpiForWindow(hwnd));
            if !frame::MAIN.contains(x, y) {
                return HTTRANSPARENT as isize;
            }
            if y < panel::CAPTION && (*state).hit(x, y).is_none() {
                return HTCAPTION as isize;
            }
            return HTCLIENT as isize;
        }
        WM_PAINT => paint_surface(hwnd, frame::MAIN, 255, |c| (*state).paint(c)),
        WM_ERASEBKGND => return 1,
        WM_DESTROY => {
            (*state).monitor = None;
            PostQuitMessage(0);
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            let size = frame::MAIN.size(wp as u16 as u32);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                size.cx,
                size.cy,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            InvalidateRect(hwnd, null(), 0);
        }
        WM_TIMER if wp == UPDATE_TIMER => {
            if GetLastActivePopup(hwnd) != hwnd || (*state).pressed.is_some() {
                return 0;
            }
            let downloading = (*state).updater.downloading;
            let previous = (*state).updater.label().to_owned();
            let result = (*state).updater.poll();
            if !(*state).updater.busy() {
                KillTimer(hwnd, UPDATE_TIMER);
                refresh_hover(hwnd, state);
            }
            if previous != (*state).updater.label() {
                InvalidateRect(hwnd, null(), 0);
            }
            match result {
                Ok(true) => {
                    DestroyWindow(hwnd);
                }
                Err(e) => dialog::error(
                    hwnd,
                    (*state).mode(),
                    if downloading {
                        "更新失败"
                    } else {
                        "检查更新失败"
                    },
                    e.to_string(),
                ),
                Ok(false) => {}
            }
        }
        WM_TIMER => {
            if !(*state).moving() {
                KillTimer(hwnd, 1);
            }
            InvalidateRect(hwnd, null(), 0);
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
            let (x, y) = frame::local(
                lp as i16 as i32,
                (lp >> 16) as i16 as i32,
                GetDpiForWindow(hwnd),
            );
            let action = if (*state).pressed == Some(Action::Frame) {
                Some(Action::Frame)
            } else {
                (*state).hit(x, y)
            };
            if action == Some(Action::Frame)
                && (msg == WM_LBUTTONDOWN || (*state).pressed == action)
            {
                (*state).drag_percent = Some(Panel::percent_at(x));
                InvalidateRect(hwnd, null(), 0);
            }
            update_hover(hwnd, &mut *state, action);
            SetCursor(LoadCursorW(
                null_mut(),
                if action.is_some() {
                    IDC_HAND
                } else {
                    IDC_ARROW
                },
            ));
            if msg == WM_LBUTTONDOWN {
                (*state).pressed = action;
                SetCapture(hwnd);
                InvalidateRect(hwnd, null(), 0);
            } else if msg == WM_LBUTTONUP {
                let pressed = (*state).pressed.take();
                ReleaseCapture();
                if pressed == Some(Action::Frame) {
                    save_percent(hwnd, state, Panel::percent_at(x));
                } else if let Some(a) = pressed.filter(|_| action == pressed) {
                    trigger(hwnd, state, a);
                }
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_CAPTURECHANGED => {
            (*state).drag_percent = None;
            (*state).pressed = None;
            InvalidateRect(hwnd, null(), 0);
        }
        0x02a3 => {
            update_hover(hwnd, &mut *state, None);
        } // WM_MOUSELEAVE
        WM_MOUSEWHEEL => {
            if (*state).pressed.is_some() {
                return 0;
            }
            let mut point = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut point);
            let (x, y) = frame::local(point.x, point.y, GetDpiForWindow(hwnd));
            let up = (wp >> 16) as i16 > 0;
            if (*state).hit(x, y) == Some(Action::Frame) {
                let value = (*state)
                    .percent
                    .saturating_add_signed(if up { 1 } else { -1 })
                    .min(100);
                save_percent(hwnd, state, value);
            } else {
                trigger(hwnd, state, if up { Action::Prev } else { Action::Next });
            }
        }
        WM_KEYDOWN => match wp as u16 {
            VK_ESCAPE if (*state).cache.is_some() => trigger(hwnd, state, (*state).media_tab()),
            VK_ESCAPE => {
                DestroyWindow(hwnd);
            }
            VK_LEFT => trigger(hwnd, state, Action::Prev),
            VK_RIGHT => trigger(hwnd, state, Action::Next),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        },
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
unsafe fn start_graphics() -> usize {
    let mut token = 0;
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    GdiplusStartup(&mut token, &input, null_mut());
    token
}
fn preview() -> bool {
    std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--preview"))
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let title = w!("Barrox");
        let name = if preview() {
            w!("barrox.ThumbnailSettings.Preview")
        } else {
            w!("barrox.ThumbnailSettings")
        };
        let updated =
            std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--updated"));
        if updated {
            for _ in 0..100 {
                if FindWindowW(name, null()).is_null() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        let other = FindWindowW(name, null());
        if !other.is_null() {
            ShowWindow(other, SW_RESTORE);
            SetForegroundWindow(other);
            return;
        }
        use windows::Win32::System::Com::*;
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let token = start_graphics();
        let wc = WNDCLASSW {
            hInstance: instance,
            hIcon: LoadIconW(instance, 1usize as _),
            lpszClassName: name,
            lpfnWndProc: Some(window),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX;
        let SIZE { cx: w, cy: h } = frame::MAIN.size(GetDpiForSystem());
        let mut state = Box::new(Panel::new());
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED,
            name,
            title,
            style,
            (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            (&raw mut *state).cast(),
        );
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
            if !preview() {
                if let Ok(dir) = registry::directory() {
                    update::cleanup(&dir);
                }
            }
            start_update(hwnd, &mut state, false);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        } else {
            dialog::error(
                null_mut(),
                state.mode(),
                "无法打开设置窗口",
                std::io::Error::last_os_error().to_string(),
            );
        }
        GdiplusShutdown(token);
        if com.is_ok() {
            CoUninitialize();
        }
    }
}

#[cfg(test)]
#[test]
fn cache_navigation_keeps_window_bounds() {
    unsafe {
        let mut panel = Panel::from_saved(registry::Selection::new());
        let SIZE { cx, cy } = frame::MAIN.size(GetDpiForSystem());
        // Exercise native navigation without showing the app or starting its workers.
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            48,
            64,
            cx,
            cy,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!hwnd.is_null());
        let state = &raw mut panel;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);
        let bounds = || {
            let mut rect = RECT::default();
            assert_ne!(GetWindowRect(hwnd, &mut rect), 0);
            (rect.left, rect.top, rect.right, rect.bottom)
        };
        let initial = bounds();
        for (tab, escape) in [(1, false), (0, true), (1, true)] {
            trigger(hwnd, state, Action::Tab(tab));
            assert_eq!(bounds(), initial);
            trigger(hwnd, state, Action::Cache);
            assert!((*state).cache.is_some());
            assert_eq!(bounds(), initial);
            if escape {
                window(hwnd, WM_KEYDOWN, VK_ESCAPE as usize, 0);
            } else {
                trigger(hwnd, state, Action::Tab(1 - tab));
            }
            assert!((*state).cache.is_none());
            assert!((*state).media_tab() == Action::Tab(if escape { tab } else { 1 - tab }));
            assert_eq!(bounds(), initial);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
    }
}

#[cfg(test)]
#[test]
fn render_settings() {
    unsafe {
        let token = start_graphics();
        let dc = GetDC(null_mut());
        let mem = CreateCompatibleDC(dc);
        const PARGB: i32 = 0x000e200b;
        let mut panel = Panel::from_saved(registry::Selection::new());
        for (index, path) in [
            (0, w!("target/settings.png")),
            (1, w!("target/settings-video.png")),
            (2, w!("target/settings-cache.png")),
            (3, w!("target/settings-hover.png")),
            (4, w!("target/settings-applied.png")),
            (5, w!("target/settings-partial.png")),
            (6, w!("target/settings-empty.png")),
            (7, w!("target/settings-edited.png")),
            (8, w!("target/settings-cache-96.png")),
            (9, w!("target/settings-cache-120.png")),
            (10, w!("target/settings-cache-144.png")),
            (11, w!("target/settings-96.png")),
            (12, w!("target/settings-video-96.png")),
            (13, w!("target/settings-video-120.png")),
            (14, w!("target/settings-video-144.png")),
        ] {
            if index == 7 {
                panel = Panel::from_saved(registry::formats().collect());
                panel.act(Action::Chip("jpg"));
            }
            if index == 5 {
                panel = Panel::from_saved(registry::Selection::from(["mov", "heic"]));
            }
            if index == 6 {
                panel = Panel::from_saved(registry::Selection::new());
                panel.act(Action::SelectAll);
                panel.act(Action::Tab(1));
                panel.act(Action::SelectAll);
                panel.act(Action::Tab(0));
            }
            if index == 4 {
                panel = Panel::from_saved(registry::formats().collect());
                panel.app_icons = checkbox::Checkbox::new(true);
            }
            if index == 2 || (8..=10).contains(&index) {
                panel = Panel::from_saved(registry::Selection::new());
                if index == 9 {
                    panel.restore_theme(theme::Mode::Light);
                }
                panel.act(Action::Cache);
                let p = panel.cache.as_mut().unwrap();
                p.system = r"C:\Users\User\AppData\Local\Microsoft\Windows\Explorer".into();
            }
            if index == 3 {
                panel.act(panel.media_tab());
                panel.hover.set(
                    Some(Action::Close),
                    Instant::now() - std::time::Duration::from_secs(1),
                );
            }
            if index >= 11 {
                panel = Panel::from_saved(registry::Selection::new());
                if index >= 12 {
                    panel.act(Action::Tab(1));
                    panel.percent = 100;
                }
            }
            if index == 1 {
                panel.restore_theme(theme::Mode::Light);
                panel.act(Action::Tab(1));
            }
            panel.settle_tabs();
            panel.usage = cache_settings::size(Some(5 * 1024 * 1024));
            // Use the live window shape at each scale. README images use 200%.
            let dpi = match index {
                8 | 11 | 12 => 96,
                9 | 13 => 120,
                10 | 14 => 144,
                _ => 192,
            };
            let scale = dpi as f32 / 96.;
            let shape = frame::MAIN;
            let SIZE { cx, cy } = shape.size(dpi);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: cx,
                    biHeight: -cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bitmap.is_null() && !mem.is_null());
            let old = SelectObject(mem, bitmap);
            {
                let canvas = draw::Canvas::new(mem, scale);
                canvas.translate(frame::PAD, frame::PAD);
                panel.paint(&canvas);
            }
            GdiFlush();
            SelectObject(mem, old);
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (cx * cy) as usize);
            shape.composite(pixels, cx as usize, scale);
            let mut image = null_mut();
            assert_eq!(
                GdipCreateBitmapFromScan0(cx, cy, cx * 4, PARGB, bits.cast(), &mut image),
                0
            );
            let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            assert_eq!(GdipSaveImageToFile(image.cast(), path, &png, null()), 0);
            GdipDisposeImage(image.cast());
            DeleteObject(bitmap);
        }
        DeleteDC(mem);
        ReleaseDC(null_mut(), dc);
        GdiplusShutdown(token);
    }
}
