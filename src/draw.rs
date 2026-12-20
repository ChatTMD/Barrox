use std::{cell::RefCell, collections::HashMap, ptr::null_mut};
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};
pub struct Canvas(*mut GpGraphics, *mut GpFontFamily, f32);
type TextKey = (String, u32, bool, u32, u32, u32, u32, TextLayout);
thread_local! {
    static OFFSETS:RefCell<HashMap<TextKey,f32>>=RefCell::new(HashMap::new());
}

// Center the actual lit rows, rather than the font's line spacing. Render once
// at the current DPI with the same GDI+ hinting used by the visible buttons.
unsafe fn ink_offset(
    font: *mut GpFont,
    format: *mut GpStringFormat,
    text: &[u16],
    rect: &RectF,
    dpi: f32,
    phase: f32,
) -> f32 {
    let width = (rect.Width * dpi).ceil() as i32;
    let height = (rect.Height * dpi + phase).ceil() as i32;
    if width <= 0 || height <= 0 {
        return 0.;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let dc = CreateCompatibleDC(null_mut());
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() {
        DeleteDC(dc);
        return 0.;
    }
    let old = SelectObject(dc, bitmap);
    let mut g = null_mut();
    let mut brush = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipGraphicsClear(g, 0xff000000);
    GdipSetTextRenderingHint(g, TextRenderingHintClearTypeGridFit);
    GdipScaleWorldTransform(g, dpi, dpi, MatrixOrderAppend);
    GdipCreateSolidFill(0xffffffff, &mut brush);
    GdipDrawString(
        g,
        text.as_ptr(),
        text.len() as i32,
        font,
        &RectF {
            X: 0.,
            Y: phase / dpi,
            ..*rect
        },
        format,
        brush.cast(),
    );
    GdipDeleteBrush(brush.cast());
    GdipDeleteGraphics(g);
    GdiFlush();
    let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (width * height) as usize);
    let lit = |row: &[u32]| row.iter().any(|pixel| (pixel >> 8) & 255 >= 80);
    let rows = pixels.chunks_exact(width as usize);
    // GDI+ places the center of pixel row n at n. The endpoints are both
    // inclusive. Keep the baseline on the pixel grid for ClearType.
    let delta = match (rows.clone().position(lit), rows.clone().rposition(lit)) {
        (Some(top), Some(bottom)) => phase + (rect.Height * dpi - (top + bottom) as f32) * 0.5,
        _ => 0.,
    };
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    (delta + 0.5).floor() / dpi
}

pub type Rect = [f32; 4];
pub const PILL_INSET: f32 = 3.;
pub const fn pill_content([x, y, w, h]: Rect) -> Rect {
    [
        x + PILL_INSET,
        y + PILL_INSET,
        w - 2. * PILL_INSET,
        h - 2. * PILL_INSET,
    ]
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TextLayout {
    Left,
    Center,
    Paragraph,
    Path,
}

impl Canvas {
    pub unsafe fn new(dc: HDC, dpi: f32) -> Self {
        let mut g = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetTextRenderingHint(g, TextRenderingHintClearTypeGridFit);
        GdipScaleWorldTransform(g, dpi, dpi, MatrixOrderAppend);
        let mut family = null_mut();
        GdipCreateFontFamilyFromName(
            windows_sys::w!("Microsoft YaHei UI"),
            null_mut(),
            &mut family,
        );
        if family.is_null() {
            GdipGetGenericFontFamilySansSerif(&mut family);
        }
        Self(g, family, dpi)
    }
    pub fn app_icon(&self, x: i32, y: i32, side: i32) {
        const ICON: &[u8; 64 * 64 * 4] = include_bytes!(concat!(env!("OUT_DIR"), "/caption.bgra"));
        const PARGB: i32 = 0x000e200b;
        unsafe {
            let mut bitmap = null_mut();
            if GdipCreateBitmapFromScan0(64, 64, 256, PARGB, ICON.as_ptr(), &mut bitmap) == 0 {
                let mut state = 0;
                GdipSaveGraphics(self.0, &mut state);
                GdipSetInterpolationMode(self.0, InterpolationModeHighQualityBicubic);
                GdipSetPixelOffsetMode(self.0, PixelOffsetModeHalf);
                GdipDrawImageRectI(self.0, bitmap.cast(), x, y, side, side);
                GdipRestoreGraphics(self.0, state);
                GdipDisposeImage(bitmap.cast());
            }
        }
    }
    pub fn translate(&self, x: f32, y: f32) {
        unsafe {
            GdipTranslateWorldTransform(self.0, x, y, MatrixOrderPrepend);
        }
    }
    pub fn clear(&self, color: u32) {
        unsafe {
            GdipGraphicsClear(self.0, color);
        }
    }
    pub fn pill(&self, rect: Rect, color: u32) {
        self.box_at(rect, rect[2].min(rect[3]) * 0.5, color);
    }
    // Clip just the feedback layer so the two halves share one continuous outline.
    pub fn pill_half(&self, rect: Rect, right: bool, color: u32) {
        let [x, y, w, h] = rect;
        let left = if right { x + w * 0.5 } else { x };
        unsafe {
            let mut state = 0;
            if GdipSaveGraphics(self.0, &mut state) == 0 {
                if GdipSetClipRect(self.0, left, y, w * 0.5, h, CombineModeIntersect) == 0 {
                    self.pill(rect, color);
                }
                GdipRestoreGraphics(self.0, state);
            }
        }
    }
    unsafe fn rounded_path([x, y, w, h]: Rect, r: f32) -> *mut GpPath {
        let mut path = null_mut();
        GdipCreatePath(FillModeWinding, &mut path);
        let d = r * 2.;
        for (a, b, angle) in [
            (x, y, 180.),
            (x + w - d, y, 270.),
            (x + w - d, y + h - d, 0.),
            (x, y + h - d, 90.),
        ] {
            GdipAddPathArc(path, a, b, d, d, angle, 90.);
        }
        GdipClosePathFigure(path);
        path
    }
    // One silhouette keeps the selected tab joined to the panel at fractional DPI.
    pub fn tab_panel(&self, [x, y, w, h]: Rect, [tx, ty, tw, _]: Rect, r: f32, color: u32) {
        unsafe {
            let mut path = null_mut();
            GdipCreatePath(FillModeWinding, &mut path);
            let arc = |cx: f32, cy: f32, angle: f32, sweep: f32| {
                GdipAddPathArc(path, cx - r, cy - r, 2. * r, 2. * r, angle, sweep);
            };
            if tx > x {
                arc(x + r, y + r, 180., 90.);
                arc(tx - r, y - r, 90., -90.);
            }
            arc(tx + r, ty + r, 180., 90.);
            arc(tx + tw - r, ty + r, 270., 90.);
            if tx + tw < x + w {
                arc(tx + tw + r, y - r, 180., -90.);
                arc(x + w - r, y + r, 270., 90.);
            }
            arc(x + w - r, y + h - r, 0., 90.);
            arc(x + r, y + h - r, 90., 90.);
            GdipClosePathFigure(path);
            self.fill_path(path, color);
        }
    }
    pub fn box_at(&self, rect: Rect, r: f32, color: u32) {
        unsafe {
            self.fill_path(Self::rounded_path(rect, r), color);
        }
    }
    unsafe fn fill_path(&self, path: *mut GpPath, color: u32) {
        unsafe {
            let mut brush = null_mut();
            GdipCreateSolidFill(color, &mut brush);
            GdipFillPath(self.0, brush.cast(), path);
            GdipDeletePath(path);
            GdipDeleteBrush(brush.cast());
        }
    }
    pub fn outline(&self, rect: Rect, radius: f32, width: f32, color: u32) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            let path = Self::rounded_path(rect, radius);
            GdipDrawPath(self.0, pen, path);
            GdipDeletePath(path);
            GdipDeletePen(pen);
        }
    }
    pub fn arc(&self, [x, y, w, h]: Rect, start: f32, sweep: f32, width: f32, color: u32) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipDrawArc(self.0, pen, x, y, w, h, start, sweep);
            GdipDeletePen(pen);
        }
    }
    pub fn lines(&self, points: &[(f32, f32)], width: f32, color: u32) {
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(color, width, UnitPixel, &mut pen);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            for pair in points.windows(2) {
                let [(x, y), (a, b)] = [pair[0], pair[1]];
                GdipDrawLine(self.0, pen, x, y, a, b);
            }
            GdipDeletePen(pen);
        }
    }
    pub fn path_text(&self, rect: Rect, text: &str, color: u32) {
        self.draw_text(rect, text, 13., color, false, TextLayout::Path);
    }
    pub fn paragraph(&self, rect: Rect, text: &str, color: u32) {
        self.draw_text(rect, text, 14., color, false, TextLayout::Paragraph);
    }
    pub fn text(&self, rect: Rect, text: &str, size: f32, color: u32, bold: bool, center: bool) {
        self.draw_text(
            rect,
            text,
            size,
            color,
            bold,
            if center {
                TextLayout::Center
            } else {
                TextLayout::Left
            },
        );
    }
    fn draw_text(
        &self,
        [x, y, w, h]: Rect,
        s: &str,
        size: f32,
        color: u32,
        bold: bool,
        layout: TextLayout,
    ) {
        let align = match layout {
            TextLayout::Center => StringAlignmentCenter,
            _ => StringAlignmentNear,
        };
        let multiline = matches!(layout, TextLayout::Paragraph);
        unsafe {
            let mut format = null_mut();
            let mut font = null_mut();
            let mut brush = null_mut();
            GdipCreateStringFormat(
                if multiline {
                    StringFormatFlagsLineLimit
                } else {
                    StringFormatFlagsNoWrap
                },
                0,
                &mut format,
            );
            GdipSetStringFormatAlign(format, align);
            GdipSetStringFormatLineAlign(
                format,
                if multiline {
                    StringAlignmentNear
                } else {
                    StringAlignmentCenter
                },
            );
            GdipSetStringFormatTrimming(
                format,
                if matches!(layout, TextLayout::Path) {
                    StringTrimmingEllipsisPath
                } else {
                    StringTrimmingEllipsisCharacter
                },
            );
            GdipCreateFont(self.1, size, bold as i32, UnitPixel, &mut font);
            GdipCreateSolidFill(color, &mut brush);
            let text = s.encode_utf16().collect::<Vec<_>>();
            let mut rect = RectF {
                X: x,
                Y: y,
                Width: w,
                Height: h,
            };
            if align != StringAlignmentNear || h == crate::panel::CAPTION {
                let mut origin = PointF { X: x, Y: y };
                GdipTransformPoints(
                    self.0,
                    CoordinateSpaceDevice,
                    CoordinateSpaceWorld,
                    &mut origin,
                    1,
                );
                let phase = origin.Y.rem_euclid(1.);
                let key = (
                    s.to_owned(),
                    size.to_bits(),
                    bold,
                    w.to_bits(),
                    h.to_bits(),
                    self.2.to_bits(),
                    phase.to_bits(),
                    layout,
                );
                rect.Y += OFFSETS.with(|cache| {
                    let mut offsets = cache.borrow_mut();
                    if offsets.len() >= 512 {
                        offsets.clear();
                    }
                    *offsets
                        .entry(key)
                        .or_insert_with(|| ink_offset(font, format, &text, &rect, self.2, phase))
                });
            }
            GdipDrawString(
                self.0,
                text.as_ptr(),
                text.len() as i32,
                font,
                &rect,
                format,
                brush.cast(),
            );
            GdipDeleteBrush(brush.cast());
            GdipDeleteFont(font);
            GdipDeleteStringFormat(format);
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteFontFamily(self.1);
            GdipDeleteGraphics(self.0);
        }
    }
}
