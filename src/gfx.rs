//! Small GDI+ drawing layer with double-buffered painting.
//!
//! GDI+ gives us anti-aliased shapes, gradients and font rendering with far
//! less memory than a webview. Everything is drawn on the UI thread.

use crate::model::{hsv_to_rgb, Hsv};
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::null_mut,
};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, HGDIOBJ, SRCCOPY,
};
use windows::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipAddPathLine, GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFont,
    GdipCreateFontFamilyFromName, GdipCreateFromHDC, GdipCreateLineBrush, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont,
    GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDeleteStringFormat, GdipDisposeImage,
    GdipDrawEllipse, GdipDrawImageRectI, GdipDrawLine, GdipDrawPath, GdipDrawString,
    GdipFillEllipse, GdipFillPath, GdipFillRectangle, GdipGraphicsClear, GdipMeasureString,
    GdipSetPenLineCap197819, GdipSetPenLineJoin, GdipSetSmoothingMode,
    GdipSetStringFormatAlign, GdipSetStringFormatFlags, GdipSetStringFormatLineAlign,
    GdipSetTextRenderingHint, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, DashCap,
    FillMode, GpBitmap, GpBrush, GpFont, GpFontFamily, GpGraphics, GpImage, GpLineGradient, GpPath,
    GpPen, GpSolidFill, GpStringFormat, LineCap, LineJoin, Ok, PointF, RectF, SmoothingMode,
    StringAlignment, TextRenderingHint, Unit, WrapMode,
};

pub const ALIGN_NEAR: i32 = 0;
pub const ALIGN_CENTER: i32 = 1;
pub const ALIGN_FAR: i32 = 2;

pub const VALIGN_NEAR: i32 = 0;
pub const VALIGN_CENTER: i32 = 1;

pub const PAGE_BG: u32 = 0xFFFC_FBF8;

thread_local! {
    static FONT_FAMILIES: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
}

pub struct GdiplusGuard {
    token: usize,
}

impl GdiplusGuard {
    pub fn new() -> Self {
        let mut token = 0usize;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: false.into(),
            SuppressExternalCodecs: false.into(),
        };
        unsafe {
            let _ = GdiplusStartup(&mut token, &input, null_mut());
        }
        Self { token }
    }
}

impl Drop for GdiplusGuard {
    fn drop(&mut self) {
        unsafe {
            GdiplusShutdown(self.token);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn argb(rgb: crate::model::Rgb) -> u32 {
    0xFF00_0000 | ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | rgb.b as u32
}

pub fn argb_hex(hex: &str) -> u32 {
    crate::model::hex_to_rgb(hex)
        .map(argb)
        .unwrap_or(0xFFFB_C02D)
}

pub fn with_alpha(color: u32, alpha: u8) -> u32 {
    (color & 0x00FF_FFFF) | ((alpha as u32) << 24)
}

fn font_family(family: &str) -> *mut GpFontFamily {
    let cached = FONT_FAMILIES.with(|map| map.borrow().get(family).copied());
    if let Some(ptr) = cached {
        return ptr as *mut GpFontFamily;
    }

    unsafe {
        let mut ptr: *mut GpFontFamily = null_mut();
        let name = wide(family);
        let mut status = GdipCreateFontFamilyFromName(
            PCWSTR(name.as_ptr()),
            null_mut(),
            &mut ptr,
        );
        if status != Ok || ptr.is_null() {
            let fallback = wide("Segoe UI");
            status = GdipCreateFontFamilyFromName(
                PCWSTR(fallback.as_ptr()),
                null_mut(),
                &mut ptr,
            );
            if status != Ok || ptr.is_null() {
                return null_mut();
            }
        }
        FONT_FAMILIES.with(|map| {
            map.borrow_mut().insert(family.to_string(), ptr as usize);
        });
        ptr
    }
}

pub unsafe fn create_font(family: &str, px: f32, bold: bool) -> *mut GpFont {
    let fam = font_family(family);
    if fam.is_null() {
        return null_mut();
    }
    let mut font: *mut GpFont = null_mut();
    let _ = GdipCreateFont(fam, px.max(1.0), if bold { 1 } else { 0 }, Unit(2), &mut font);
    font
}

pub unsafe fn delete_font(font: *mut GpFont) {
    if !font.is_null() {
        let _ = GdipDeleteFont(font);
    }
}

pub unsafe fn measure_text_height(
    g: *mut GpGraphics,
    text: &str,
    width: f32,
    family: &str,
    px: f32,
    bold: bool,
    wrap: bool,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let font = create_font(family, px, bold);
    if font.is_null() {
        return px * 1.3;
    }
    let mut brush: *mut GpSolidFill = null_mut();
    let _ = GdipCreateSolidFill(0xFF00_0000, &mut brush);
    let mut format: *mut GpStringFormat = null_mut();
    let _ = GdipCreateStringFormat(0, 0, &mut format);
    let _ = GdipSetStringFormatAlign(format, StringAlignment(ALIGN_NEAR));
    let _ = GdipSetStringFormatLineAlign(format, StringAlignment(VALIGN_NEAR));
    if !wrap {
        let _ = GdipSetStringFormatFlags(format, 0x1000);
    }
    let layout = RectF {
        X: 0.0,
        Y: 0.0,
        Width: width.max(1.0),
        Height: 6000.0,
    };
    let mut bounds = RectF::default();
    let text_w = wide(text);
    let _ = GdipMeasureString(
        g,
        PCWSTR(text_w.as_ptr()),
        (text_w.len() - 1) as i32,
        font,
        &layout,
        format,
        &mut bounds,
        null_mut(),
        null_mut(),
    );
    let _ = GdipDeleteStringFormat(format);
    if !brush.is_null() {
        let _ = GdipDeleteBrush(brush as *mut GpBrush);
    }
    delete_font(font);
    // The first line's height is a reliable fallback for very short strings.
    if bounds.Height <= 0.0 {
        px * 1.3
    } else {
        bounds.Height
    }
}

pub unsafe fn measure_text_width(
    g: *mut GpGraphics,
    text: &str,
    family: &str,
    px: f32,
    bold: bool,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let font = create_font(family, px, bold);
    if font.is_null() {
        return text.len() as f32 * px * 0.55;
    }
    let mut brush: *mut GpSolidFill = null_mut();
    let _ = GdipCreateSolidFill(0xFF00_0000, &mut brush);
    let mut format: *mut GpStringFormat = null_mut();
    let _ = GdipCreateStringFormat(0, 0, &mut format);
    let _ = GdipSetStringFormatFlags(format, 0x1000);
    let layout = RectF {
        X: 0.0,
        Y: 0.0,
        Width: 3000.0,
        Height: 1000.0,
    };
    let mut bounds = RectF::default();
    let text_w = wide(text);
    let _ = GdipMeasureString(
        g,
        PCWSTR(text_w.as_ptr()),
        (text_w.len() - 1) as i32,
        font,
        &layout,
        format,
        &mut bounds,
        null_mut(),
        null_mut(),
    );
    let _ = GdipDeleteStringFormat(format);
    if !brush.is_null() {
        let _ = GdipDeleteBrush(brush as *mut GpBrush);
    }
    delete_font(font);
    bounds.Width.max(0.0)
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_text(
    g: *mut GpGraphics,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    family: &str,
    px: f32,
    bold: bool,
    color: u32,
    h_align: i32,
    v_align: i32,
    wrap: bool,
) {
    if text.is_empty() || w <= 0.0 || h <= 0.0 {
        return;
    }
    let font = create_font(family, px, bold);
    if font.is_null() {
        return;
    }
    let mut brush: *mut GpSolidFill = null_mut();
    let _ = GdipCreateSolidFill(color, &mut brush);
    let mut format: *mut GpStringFormat = null_mut();
    let _ = GdipCreateStringFormat(0, 0, &mut format);
    let _ = GdipSetStringFormatAlign(format, StringAlignment(h_align));
    let _ = GdipSetStringFormatLineAlign(format, StringAlignment(v_align));
    if !wrap {
        let _ = GdipSetStringFormatFlags(format, 0x1000);
    }
    let rect = RectF {
        X: x,
        Y: y,
        Width: w,
        Height: h,
    };
    let text_w = wide(text);
    let _ = GdipDrawString(
        g,
        PCWSTR(text_w.as_ptr()),
        (text_w.len() - 1) as i32,
        font,
        &rect,
        format,
        brush as *mut GpBrush,
    );
    let _ = GdipDeleteStringFormat(format);
    if !brush.is_null() {
        let _ = GdipDeleteBrush(brush as *mut GpBrush);
    }
    delete_font(font);
}

pub unsafe fn fill_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, color: u32) {
    let mut brush: *mut GpSolidFill = null_mut();
    let _ = GdipCreateSolidFill(color, &mut brush);
    let _ = GdipFillRectangle(g, brush as *mut GpBrush, x, y, w, h);
    if !brush.is_null() {
        let _ = GdipDeleteBrush(brush as *mut GpBrush);
    }
}

pub unsafe fn stroke_round_rect(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: u32,
    width: f32,
) {
    let path = round_rect_path(x, y, w, h, radius);
    if path.is_null() {
        return;
    }
    let mut pen: *mut GpPen = null_mut();
    let _ = GdipCreatePen1(color, width, Unit(2), &mut pen);
    if !pen.is_null() {
        let _ = GdipDrawPath(g, pen, path);
        let _ = GdipDeletePen(pen);
    }
    let _ = GdipDeletePath(path);
}

pub unsafe fn fill_round_rect(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: u32,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let path = round_rect_path(x, y, w, h, radius);
    if path.is_null() {
        return;
    }
    let mut brush: *mut GpSolidFill = null_mut();
    let _ = GdipCreateSolidFill(color, &mut brush);
    if !brush.is_null() {
        let _ = GdipFillPath(g, brush as *mut GpBrush, path);
        let _ = GdipDeleteBrush(brush as *mut GpBrush);
    }
    let _ = GdipDeletePath(path);
}

/// Fills a rounded rectangle with a horizontal two-color gradient.
pub unsafe fn fill_round_rect_gradient(
    g: *mut GpGraphics,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color_left: u32,
    color_right: u32,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let path = round_rect_path(x, y, w, h, radius);
    if path.is_null() {
        return;
    }
    let mut brush: *mut GpLineGradient = null_mut();
    let p1 = PointF { X: x, Y: y + h * 0.5 };
    let p2 = PointF { X: x + w, Y: y + h * 0.5 };
    let _ = GdipCreateLineBrush(&p1, &p2, color_left, color_right, WrapMode(0), &mut brush);
    if !brush.is_null() {
        let _ = GdipFillPath(g, brush as *mut GpBrush, path);
        let _ = GdipDeleteBrush(brush as *mut GpBrush);
    }
    let _ = GdipDeletePath(path);
}

unsafe fn round_rect_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> *mut GpPath {
    let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillMode(0), &mut path) != Ok || path.is_null() {
        return null_mut();
    }
    if r <= 0.01 {
        let _ = GdipAddPathLine(path, x, y, x + w, y);
        let _ = GdipAddPathLine(path, x + w, y, x + w, y + h);
        let _ = GdipAddPathLine(path, x + w, y + h, x, y + h);
        let _ = GdipAddPathLine(path, x, y + h, x, y);
        let _ = GdipClosePathFigure(path);
        return path;
    }
    let d = r * 2.0;
    let _ = GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    let _ = GdipAddPathLine(path, x + r, y, x + w - r, y);
    let _ = GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    let _ = GdipAddPathLine(path, x + w, y + r, x + w, y + h - r);
    let _ = GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    let _ = GdipAddPathLine(path, x + w - r, y + h, x + r, y + h);
    let _ = GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    let _ = GdipAddPathLine(path, x, y + h - r, x, y + r);
    let _ = GdipClosePathFigure(path);
    path
}

pub unsafe fn fill_circle(g: *mut GpGraphics, cx: f32, cy: f32, radius: f32, color: u32) {
    let mut brush: *mut GpSolidFill = null_mut();
    let _ = GdipCreateSolidFill(color, &mut brush);
    let _ = GdipFillEllipse(g, brush as *mut GpBrush, cx - radius, cy - radius, radius * 2.0, radius * 2.0);
    if !brush.is_null() {
        let _ = GdipDeleteBrush(brush as *mut GpBrush);
    }
}

pub unsafe fn stroke_circle(
    g: *mut GpGraphics,
    cx: f32,
    cy: f32,
    radius: f32,
    color: u32,
    width: f32,
) {
    let mut pen: *mut GpPen = null_mut();
    let _ = GdipCreatePen1(color, width, Unit(2), &mut pen);
    if !pen.is_null() {
        let _ = GdipDrawEllipse(g, pen, cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        let _ = GdipDeletePen(pen);
    }
}

pub unsafe fn draw_line(
    g: *mut GpGraphics,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: u32,
    width: f32,
    round_caps: bool,
) {
    let mut pen: *mut GpPen = null_mut();
    let _ = GdipCreatePen1(color, width, Unit(2), &mut pen);
    if pen.is_null() {
        return;
    }
    if round_caps {
        let _ = GdipSetPenLineCap197819(pen, LineCap(2), LineCap(2), DashCap(0));
        let _ = GdipSetPenLineJoin(pen, LineJoin(2));
    }
    let _ = GdipDrawLine(g, pen, x1, y1, x2, y2);
    let _ = GdipDeletePen(pen);
}

/// A software-rendered HSV color wheel bitmap (no drop shadow is ever drawn).
pub struct WheelBitmap {
    pub bitmap: *mut GpBitmap,
    // GDI+ can reference the scan0 memory directly, so keep it alive with the bitmap.
    _pixels: Vec<u32>,
    pub diameter: i32,
    pub v_milli: i32,
}

impl WheelBitmap {
    pub unsafe fn new(diameter: i32, v: f32) -> Option<Self> {
        let d = diameter.clamp(8, 1024);
        let mut pixels = vec![0u32; (d * d) as usize];
        let center = (d as f32 - 1.0) / 2.0;
        let radius = center;
        let bg = (252u32, 251u32, 248u32);

        for py in 0..d {
            let dy = py as f32 - center;
            for px in 0..d {
                let dx = px as f32 - center;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > radius + 0.75 {
                    continue;
                }
                let s = (dist / radius).clamp(0.0, 1.0);
                let h = (dx.atan2(-dy).to_degrees() + 360.0) % 360.0;
                let rgb = hsv_to_rgb(Hsv { h, s, v });
                let a = ((radius + 0.5 - dist).clamp(0.0, 1.0) * 255.0).round();
                let blend = |c: u8, b: u32| -> u32 {
                    ((c as f32 * a + b as f32 * (255.0 - a)) / 255.0).round() as u32
                };
                let r = blend(rgb.r, bg.0);
                let g = blend(rgb.g, bg.1);
                let b = blend(rgb.b, bg.2);
                pixels[(py * d + px) as usize] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }

        let mut bitmap: *mut GpBitmap = null_mut();
        let status = GdipCreateBitmapFromScan0(
            d,
            d,
            d * 4,
            0x0026_200A, // PixelFormat32bppARGB
            Some(pixels.as_ptr() as *const u8),
            &mut bitmap,
        );
        if status != Ok || bitmap.is_null() {
            return None;
        }
        Some(Self {
            bitmap,
            _pixels: pixels,
            diameter: d,
            v_milli: (v * 1000.0).round() as i32,
        })
    }

    pub unsafe fn draw(&self, g: *mut GpGraphics, x: f32, y: f32, size: f32) {
        if !self.bitmap.is_null() {
            let _ = GdipDrawImageRectI(
                g,
                self.bitmap as *mut GpImage,
                x.round() as i32,
                y.round() as i32,
                size.round() as i32,
                size.round() as i32,
            );
        }
    }
}

impl Drop for WheelBitmap {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                let _ = GdipDisposeImage(self.bitmap as *mut GpImage);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Double-buffered paint target
// ---------------------------------------------------------------------------

pub struct PaintBuffer {
    hwnd: HWND,
    screen_dc: windows::Win32::Graphics::Gdi::HDC,
    mem_dc: windows::Win32::Graphics::Gdi::HDC,
    bmp: windows::Win32::Graphics::Gdi::HBITMAP,
    old: HGDIOBJ,
    w: i32,
    h: i32,
    pub g: *mut GpGraphics,
}

impl PaintBuffer {
    pub unsafe fn begin(hwnd: HWND, w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let screen_dc = GetDC(Some(hwnd));
        if screen_dc.0.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.0.is_null() {
            ReleaseDC(Some(hwnd), screen_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        if bmp.0.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(Some(hwnd), screen_dc);
            return None;
        }
        let old = SelectObject(mem_dc, HGDIOBJ(bmp.0));
        let mut g: *mut GpGraphics = null_mut();
        let status = GdipCreateFromHDC(mem_dc, &mut g);
        if status != Ok || g.is_null() {
            SelectObject(mem_dc, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            DeleteDC(mem_dc);
            ReleaseDC(Some(hwnd), screen_dc);
            return None;
        }
        let _ = GdipSetSmoothingMode(g, SmoothingMode(4)); // AntiAlias
        let _ = GdipSetTextRenderingHint(g, TextRenderingHint(5)); // ClearTypeGridFit
        Some(Self {
            hwnd,
            screen_dc,
            mem_dc,
            bmp,
            old,
            w,
            h,
            g,
        })
    }

    pub unsafe fn finish(self) {
        if !self.g.is_null() {
            let _ = GdipDeleteGraphics(self.g);
        }
        let _ = BitBlt(
            self.screen_dc,
            0,
            0,
            self.w,
            self.h,
            Some(self.mem_dc),
            0,
            0,
            SRCCOPY,
        );
        SelectObject(self.mem_dc, self.old);
        let _ = DeleteObject(HGDIOBJ(self.bmp.0));
        DeleteDC(self.mem_dc);
        ReleaseDC(Some(self.hwnd), self.screen_dc);
    }
}

pub unsafe fn clear(g: *mut GpGraphics, color: u32) {
    let _ = GdipGraphicsClear(g, color);
}
