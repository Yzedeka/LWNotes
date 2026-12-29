//! The separate native Settings window: HSV color wheel, hex field, brightness,
//! font picker, defaults and a live preview matching the reference layout.

use crate::app::{app, bring_window_to_front};
use crate::gfx::*;
use crate::model::*;
use crate::winutil::*;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::GpGraphics;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const HEX_EDIT_ID: usize = 201;

const WM_MOUSELEAVE: u32 = 0x02A3;
const EM_SETSEL: u32 = 0x00B1;
const EM_SETLIMITTEXT: u32 = 0x00C5;

const PREVIEW_TITLE: &str = "Zeax Info!";
const PREVIEW_BODY: &str = "Zeax, ORG better known as Zeax formerly known as DekaStudios is a small software studio started in May 2025 known for Lagu Music Player, Zeit and Pictus v2";

const COL_BG: u32 = 0xFFFC_FBF8;
const COL_CONTROL: u32 = 0xFFF3_F1EC;
const COL_CONTROL_HOVER: u32 = 0xFFEA_E7_E0;
const COL_LINE: u32 = 0xFFD6_D3_CC;
const COL_INK: u32 = 0xFF17_150F;
const COL_MUTED: u32 = 0xFF6C_685F;
const COL_SELECTED: u32 = 0xFF2B_2620;
const COL_WHITE: u32 = 0xFFFF_FFFF;
const COL_RED: u32 = 0xFFB3_261E;

const HOVER_NONE: i32 = 0;
const HOVER_CLOSE: i32 = 1;
const HOVER_DEC: i32 = 2;
const HOVER_INC: i32 = 3;
const HOVER_FONT_BASE: i32 = 10;
const HOVER_DEFAULT_COLOR: i32 = 30;
const HOVER_DEFAULT_FONT: i32 = 31;

const DRAG_NONE: i32 = 0;
const DRAG_WHEEL: i32 = 1;
const DRAG_SLIDER: i32 = 2;

pub struct SettingsWin {
    pub hwnd: HWND,
    pub note_id: String,
    pub hex_edit: HWND,
    pub hex_font: HFONT,
    pub white_brush: HBRUSH,
    pub old_hex_proc: isize,
    pub hsv: Hsv,
    /// Last valid preview color (#RRGGBB).
    pub hex: String,
    pub wheel: Option<WheelBitmap>,
    pub hover: i32,
    pub tracking_mouse: bool,
    pub drag: i32,
    pub suppress_hex: bool,
    pub hex_invalid: bool,
    pub move_mode: i32,
    pub resize_edges: i32,
    pub drag_start: POINT,
    pub drag_rect: RECT,
}

struct SettingsLayout {
    s: f32,
    w: i32,
    h: i32,
    close: RECT,
    wheel: RECT,
    font_x: i32,
    font_w: i32,
    dec: RECT,
    inc: RECT,
    value_rect: RECT,
    font_tiles: [RECT; 9],
    default_font: RECT,
    hex_field: RECT,
    hex_edit: RECT,
    bright_label: RECT,
    bright_hit: RECT,
    bright_track: RECT,
    default_color: RECT,
    preview: RECT,
}

fn r(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

fn inside(rc: &RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

fn center(rc: &RECT) -> (f32, f32) {
    (
        (rc.left + rc.right) as f32 / 2.0,
        (rc.top + rc.bottom) as f32 / 2.0,
    )
}

fn settings_resize_edges(layout: &SettingsLayout, x: i32, y: i32) -> i32 {
    let b = (6.0 * layout.s).round().max(3.0) as i32;
    let mut edges = 0;
    if x < b {
        edges |= 1;
    }
    if x >= layout.w - b {
        edges |= 2;
    }
    if y < b {
        edges |= 4;
    }
    if y >= layout.h - b {
        edges |= 8;
    }
    edges
}

fn settings_layout(hwnd: HWND) -> SettingsLayout {
    unsafe {
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let s = scale_of(hwnd);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);
        let px = |v: f32| (v * s).round() as i32;

        let margin = px(22.0);
        let wheel_size = px(190.0);
        let wheel = r(margin, px(100.0), wheel_size, wheel_size);
        let close = r(w - px(40.0), px(12.0), px(30.0), px(30.0));

        let font_x = margin + wheel_size + px(28.0);
        let font_right = w - margin;
        let font_w = (font_right - font_x).max(60);
        let stepper_w = px(84.0);
        let stepper_top = px(94.0);
        let cell = px(28.0);
        let dec = r(font_right - stepper_w, stepper_top, cell, px(26.0));
        let value_rect = r(dec.right, stepper_top, cell, px(26.0));
        let inc = r(value_rect.right, stepper_top, cell, px(26.0));

        let grid_top = px(128.0);
        let gap = px(5.0);
        let tile_h = px(28.0);
        let tile_w = ((font_w - 2 * gap) / 3).max(20);
        let mut font_tiles = [RECT::default(); 9];
        for i in 0..9 {
            let col = (i % 3) as i32;
            let row = (i / 3) as i32;
            font_tiles[i] = r(
                font_x + col * (tile_w + gap),
                grid_top + row * (tile_h + gap),
                tile_w,
                tile_h,
            );
        }
        let default_font = r(font_x, px(228.0), font_w, px(28.0));

        let hex_field = r(margin, px(318.0), px(214.0), px(42.0));
        let hex_edit = r(
            hex_field.left + px(30.0),
            hex_field.top + (hex_field.bottom - hex_field.top - px(24.0)) / 2,
            hex_field.right - hex_field.left - px(40.0),
            px(24.0),
        );

        let bright_x = hex_field.right + px(24.0);
        let bright_w = (font_right - bright_x).max(60);
        let bright_label = r(bright_x, px(310.0), bright_w, px(17.0));
        let bright_hit = r(bright_x, px(334.0), bright_w, px(34.0));
        let bright_track = r(bright_x, px(346.0), bright_w, px(10.0));

        let default_color = r(margin, px(376.0), (w - 2 * margin).max(80), px(34.0));
        let preview_top = px(424.0);
        let preview = r(margin, preview_top, (w - 2 * margin).max(80), (h - margin - preview_top).max(60));

        SettingsLayout {
            s,
            w,
            h,
            close,
            wheel,
            font_x,
            font_w,
            dec,
            inc,
            value_rect,
            font_tiles,
            default_font,
            hex_field,
            hex_edit,
            bright_label,
            bright_hit,
            bright_track,
            default_color,
            preview,
        }
    }
}

fn client_cursor(hwnd: HWND) -> (i32, i32) {
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = ScreenToClient(hwnd, &mut pt);
        (pt.x, pt.y)
    }
}

fn hit_hover(layout: &SettingsLayout, x: i32, y: i32) -> i32 {
    if inside(&layout.close, x, y) {
        HOVER_CLOSE
    } else if inside(&layout.dec, x, y) {
        HOVER_DEC
    } else if inside(&layout.inc, x, y) {
        HOVER_INC
    } else {
        let mut found = HOVER_NONE;
        for (i, tile) in layout.font_tiles.iter().enumerate() {
            if inside(tile, x, y) {
                found = HOVER_FONT_BASE + i as i32;
                break;
            }
        }
        if found != HOVER_NONE {
            found
        } else if inside(&layout.default_font, x, y) {
            HOVER_DEFAULT_FONT
        } else if inside(&layout.default_color, x, y) {
            HOVER_DEFAULT_COLOR
        } else {
            HOVER_NONE
        }
    }
}

fn make_hex_font(scale: f32) -> HFONT {
    let px = (17.0 * scale).round().max(8.0) as i32;
    let family = to_wide("Consolas");
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            pcwstr(&family),
        )
    }
}

fn hex_edit_index(edit: HWND) -> Option<usize> {
    app().settings_windows.iter().position(|win| win.hex_edit == edit)
}

fn window_index(hwnd: HWND) -> Option<usize> {
    app().settings_windows.iter().position(|win| win.hwnd == hwnd)
}

fn position_hex_edit(win: &SettingsWin, layout: &SettingsLayout) {
    unsafe {
        let _ = MoveWindow(
            win.hex_edit,
            layout.hex_edit.left,
            layout.hex_edit.top,
            layout.hex_edit.right - layout.hex_edit.left,
            layout.hex_edit.bottom - layout.hex_edit.top,
            true,
        );
    }
}

pub fn open_settings_window(note_id: &str) -> Result<HWND, String> {
    if let Some(win) = app().settings_window(note_id) {
        let hwnd = win.hwnd;
        unsafe {
            bring_window_to_front(hwnd);
        }
        return Ok(hwnd);
    }

    let Some(note) = app().note(note_id).cloned() else {
        return Err("That note no longer exists.".to_string());
    };

    unsafe {
        let anchor = app()
            .note_window(note_id)
            .map(|win| {
                let mut rc = RECT::default();
                let _ = GetWindowRect(win.hwnd, &mut rc);
                rc
            })
            .unwrap_or(RECT {
                left: 200,
                top: 160,
                right: 540,
                bottom: 500,
            });

        let scale = system_scale();
        let def_w = (SETTINGS_DEFAULT_WIDTH as f32 * scale).round() as i32;
        let def_h = (SETTINGS_DEFAULT_HEIGHT as f32 * scale).round() as i32;
        let (x, y, w, h) = center_on_anchor(anchor, def_w, def_h);

        let title_w = to_wide("Settings — LW Notes");
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            PCWSTR(app().settings_class as usize as *const u16),
            pcwstr(&title_w),
            WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            None,
            None,
            None,
            None,
        )
        .map_err(|err| format!("Could not open the settings window: {err}"))?;

        let a = app();
        let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(a.icon_big.0 as isize)));
        let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(a.icon_small.0 as isize)));

        let layout = settings_layout(hwnd);
        let hex_font = make_hex_font(layout.s);
        let white_brush = CreateSolidBrush(COLORREF(0x00FF_FFFF));
        let edit_class = windows::core::w!("EDIT");
        let empty = to_wide("");
        let hex_edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            edit_class,
            pcwstr(&empty),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | WINDOW_STYLE((ES_LEFT | ES_AUTOHSCROLL | ES_UPPERCASE) as u32),
            layout.hex_edit.left,
            layout.hex_edit.top,
            layout.hex_edit.right - layout.hex_edit.left,
            layout.hex_edit.bottom - layout.hex_edit.top,
            Some(hwnd),
            Some(HMENU(HEX_EDIT_ID as *mut core::ffi::c_void)),
            Some(app().hinstance),
            None,
        )
        .map_err(|err| format!("Could not create the hex field: {err}"))?;

        let _ = SendMessageW(hex_edit, WM_SETFONT, Some(WPARAM(hex_font.0 as usize)), Some(LPARAM(1)));
        send(hex_edit, EM_SETLIMITTEXT, 7, 0);
        let old_hex_proc = SetWindowLongPtrW(hex_edit, GWLP_WNDPROC, hex_subclass_proc as *const () as usize as isize);

        let color = normalize_hex(&note.color).unwrap_or_else(|| DEFAULT_COLOR.to_string());
        let hsv = hex_to_hsv(&color).unwrap_or(Hsv { h: 45.0, s: 1.0, v: 0.98 });
        let hex_text = color.trim_start_matches('#').to_string();

        a.settings_windows.push(SettingsWin {
            hwnd,
            note_id: note_id.to_string(),
            hex_edit,
            hex_font,
            white_brush,
            old_hex_proc,
            hsv,
            hex: color,
            wheel: None,
            hover: HOVER_NONE,
            tracking_mouse: false,
            drag: DRAG_NONE,
            suppress_hex: true,
            hex_invalid: false,
            move_mode: 0,
            resize_edges: 0,
            drag_start: POINT::default(),
            drag_rect: RECT::default(),
        });

        set_window_text(hex_edit, &hex_text);
        if let Some(win) = a.settings_window_mut(note_id) {
            win.suppress_hex = false;
        }
        if let Some(win) = a.settings_window(note_id) {
            position_hex_edit(win, &layout);
        }

        let _ = ShowWindow(hwnd, SW_SHOW);
        bring_window_to_front(hwnd);
        Ok(hwnd)
    }
}

pub fn destroy_settings_window(note_id: &str) {
    if let Some(win) = app().settings_window(note_id) {
        let hwnd = win.hwnd;
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

pub fn destroy_all_settings() {
    loop {
        let Some(win) = app().settings_windows.last() else {
            break;
        };
        let hwnd = win.hwnd;
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Repaints the Settings window for a note after its style changed elsewhere.
pub fn invalidate_for_note(note_id: &str) {
    if let Some(win) = app().settings_window(note_id) {
        unsafe {
            let _ = InvalidateRect(Some(win.hwnd), None, false);
        }
    }
}

/// Recreates the rendered wheel bitmap when its size or brightness changed.
unsafe fn ensure_wheel(index: usize) {
    let Some(win) = app().settings_windows.get(index) else {
        return;
    };
    let s = scale_of(win.hwnd);
    let diameter = (190.0 * s).round().max(16.0) as i32;
    let v_milli = (win.hsv.v.clamp(0.0, 1.0) * 1000.0).round() as i32;
    let needs_new = match &win.wheel {
        Some(wheel) => wheel.diameter != diameter || wheel.v_milli != v_milli,
        None => true,
    };
    if needs_new {
        let bitmap = WheelBitmap::new(diameter, win.hsv.v);
        if let Some(win) = app().settings_windows.get_mut(index) {
            win.wheel = bitmap;
        }
    }
}

/// Applies a new preview color + HSV to the settings state and live note.
unsafe fn apply_color_state(index: usize, hex: String, hsv: Hsv, sync_edit: Option<String>) {
    let Some((edit, note_id, hwnd)) = app()
        .settings_windows
        .get(index)
        .map(|win| (win.hex_edit, win.note_id.clone(), win.hwnd))
    else {
        return;
    };

    {
        let Some(win) = app().settings_windows.get_mut(index) else {
            return;
        };
        win.hex = hex.clone();
        win.hsv = hsv;
        win.hex_invalid = false;
        if let Some(text) = sync_edit {
            win.suppress_hex = true;
            set_window_text(edit, &text);
            win.suppress_hex = false;
        }
    }

    let mut changed = false;
    {
        let a = app();
        if let Some(note) = a.note_mut(&note_id) {
            if note.color != hex {
                note.color = hex.clone();
                note.updated_at = now_ms();
                changed = true;
            }
        }
    }
    if changed {
        app().apply_note_style(&note_id);
        app().mark_dirty();
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}

unsafe fn set_hsv(index: usize, hsv: Hsv) {
    let hex = hsv_to_hex(hsv);
    apply_color_state(index, hex.clone(), hsv, Some(hex.trim_start_matches('#').to_string()));
}

unsafe fn update_wheel_from_point(index: usize, x: i32, y: i32) {
    let Some((hwnd, current_v)) = app()
        .settings_windows
        .get(index)
        .map(|win| (win.hwnd, win.hsv.v))
    else {
        return;
    };
    let layout = settings_layout(hwnd);
    let (cx, cy) = center(&layout.wheel);
    let radius = (layout.wheel.right - layout.wheel.left) as f32 / 2.0;
    let dx = x as f32 - cx;
    let dy = y as f32 - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    let s = (dist / radius).clamp(0.0, 1.0);
    let h = (dx.atan2(-dy).to_degrees() + 360.0) % 360.0;
    set_hsv(index, Hsv { h, s, v: current_v });
}

unsafe fn update_slider_from_point(index: usize, x: i32) {
    let Some((hwnd, h, s)) = app()
        .settings_windows
        .get(index)
        .map(|win| (win.hwnd, win.hsv.h, win.hsv.s))
    else {
        return;
    };
    let layout = settings_layout(hwnd);
    let travel = (layout.bright_track.right - layout.bright_track.left) as f32 - 18.0 * layout.s;
    let start = layout.bright_track.left as f32 + 9.0 * layout.s;
    let v = if travel > 0.0 {
        ((x as f32 - start) / travel).clamp(0.0, 1.0)
    } else {
        1.0
    };
    set_hsv(index, Hsv { h, s, v });
}

unsafe fn choose_font(index: usize, font_name: &str) {
    let Some(note_id) = app().settings_windows.get(index).map(|win| win.note_id.clone()) else {
        return;
    };
    let mut changed = false;
    {
        let a = app();
        if let Some(note) = a.note_mut(&note_id) {
            if note.font != font_name {
                note.font = font_name.to_string();
                note.updated_at = now_ms();
                changed = true;
            }
        }
    }
    if changed {
        app().apply_note_style(&note_id);
        app().mark_dirty();
    }
    if let Some(win) = app().settings_windows.get(index) {
        let _ = InvalidateRect(Some(win.hwnd), None, false);
    }
}

unsafe fn change_font_size(index: usize, delta: f64) {
    let Some(note_id) = app().settings_windows.get(index).map(|win| win.note_id.clone()) else {
        return;
    };
    let mut changed = false;
    {
        let a = app();
        if let Some(note) = a.note_mut(&note_id) {
            let current = normalize_font_size(note.font_size);
            let next = (current + delta).clamp(MIN_FONT_SIZE as f64, MAX_FONT_SIZE as f64);
            if (next - current).abs() > 0.01 {
                note.font_size = next;
                note.updated_at = now_ms();
                changed = true;
            }
        }
    }
    if changed {
        app().apply_note_style(&note_id);
        app().mark_dirty();
    }
    if let Some(win) = app().settings_windows.get(index) {
        let _ = InvalidateRect(Some(win.hwnd), None, false);
    }
}

unsafe fn make_default_color(index: usize) {
    let Some(note_id) = app().settings_windows.get(index).map(|win| win.note_id.clone()) else {
        return;
    };
    let color = {
        let Some(note) = app().note(&note_id) else {
            return;
        };
        normalize_hex(&note.color).unwrap_or_else(|| DEFAULT_COLOR.to_string())
    };
    if app().store.settings.default_color == color {
        return;
    }
    app().store.settings.default_color = color;
    app().save_now();
    if let Some(win) = app().settings_windows.get(index) {
        let _ = InvalidateRect(Some(win.hwnd), None, false);
    }
}

unsafe fn make_default_font(index: usize) {
    let Some(note_id) = app().settings_windows.get(index).map(|win| win.note_id.clone()) else {
        return;
    };
    let font = {
        let Some(note) = app().note(&note_id) else {
            return;
        };
        normalize_font(&note.font).unwrap_or_else(|| DEFAULT_FONT.to_string())
    };
    if app().store.settings.default_font == font {
        return;
    }
    app().store.settings.default_font = font;
    app().save_now();
    if let Some(win) = app().settings_windows.get(index) {
        let _ = InvalidateRect(Some(win.hwnd), None, false);
    }
}

unsafe fn sanitize_hex_text(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(6)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Called on Enter / focus loss / Escape in the hex edit.
unsafe fn finish_hex_edit(index: usize, force_revert: bool) {
    let Some((edit, text, last_hex, was_invalid)) = app().settings_windows.get(index).map(|win| {
        (
            win.hex_edit,
            get_window_text(win.hex_edit),
            win.hex.clone(),
            win.hex_invalid,
        )
    }) else {
        return;
    };

    let cleaned = sanitize_hex_text(&text);
    if !force_revert && (cleaned.len() == 3 || cleaned.len() == 6) && !was_invalid {
        if let Some(hex) = normalize_hex(&cleaned) {
            let six = hex.trim_start_matches('#').to_string();
            let hsv = hex_to_hsv(&hex).unwrap_or(Hsv { h: 0.0, s: 0.0, v: 1.0 });
            apply_color_state(index, hex, hsv, Some(six.clone()));
            let _ = edit;
            return;
        }
    }

    // Revert to the last valid color.
    let hsv = hex_to_hsv(&last_hex).unwrap_or(Hsv { h: 0.0, s: 0.0, v: 1.0 });
    apply_color_state(
        index,
        last_hex.clone(),
        hsv,
        Some(last_hex.trim_start_matches('#').to_string()),
    );
    if let Some(win) = app().settings_windows.get(index) {
        let _ = InvalidateRect(Some(win.hwnd), None, false);
    }
}

unsafe fn on_hex_changed(index: usize) {
    if app().settings_windows.get(index).map(|win| win.suppress_hex).unwrap_or(true) {
        return;
    }
    let Some(edit) = app().settings_windows.get(index).map(|win| win.hex_edit) else {
        return;
    };
    let raw = get_window_text(edit);
    let cleaned = sanitize_hex_text(&raw);
    if cleaned != raw {
        if let Some(win) = app().settings_windows.get_mut(index) {
            win.suppress_hex = true;
            set_window_text(edit, &cleaned);
            win.suppress_hex = false;
        }
        send(edit, EM_SETSEL, cleaned.len(), cleaned.len() as isize);
    }

    let len = cleaned.len();
    if len == 3 || len == 6 {
        if let Some(hex) = normalize_hex(&cleaned) {
            let hsv = hex_to_hsv(&hex).unwrap_or(Hsv { h: 0.0, s: 0.0, v: 1.0 });
            apply_color_state(index, hex, hsv, None);
        }
    } else if let Some(win) = app().settings_windows.get_mut(index) {
        win.hex_invalid = true;
        let _ = InvalidateRect(Some(win.hwnd), None, false);
    }
}

unsafe extern "system" fn hex_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let index = hex_edit_index(hwnd);
    if let Some(idx) = index {
        match msg {
            WM_KEYDOWN => {
                let vk = wparam.0 as u32;
                if vk == 0x0D {
                    // Enter
                    finish_hex_edit(idx, false);
                    return LRESULT(0);
                }
                if vk == 0x1B {
                    // Escape
                    finish_hex_edit(idx, true);
                    return LRESULT(0);
                }
            }
            WM_KILLFOCUS => {
                finish_hex_edit(idx, false);
            }
            _ => {}
        }
        let old = app()
            .settings_windows
            .get(idx)
            .map(|win| win.old_hex_proc)
            .unwrap_or(0);
        if old != 0 {
            let old_proc: WNDPROC = std::mem::transmute(old);
            return CallWindowProcW(old_proc, hwnd, msg, wparam, lparam);
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn draw_star(g: *mut GpGraphics, cx: f32, cy: f32, outer: f32, color: u32, width: f32) {
    let inner = outer * 0.46;
    let mut pts: [(f32, f32); 10] = [(0.0, 0.0); 10];
    for (i, pt) in pts.iter_mut().enumerate() {
        let radius = if i % 2 == 0 { outer } else { inner };
        let angle = (-90.0 + i as f32 * 36.0).to_radians();
        *pt = (cx + angle.cos() * radius, cy + angle.sin() * radius);
    }
    unsafe {
        for i in 0..10 {
            let a = pts[i];
            let b = pts[(i + 1) % 10];
            draw_line(g, a.0, a.1, b.0, b.1, color, width, true);
        }
    }
}

/// A light-gray pill button with an outline star and centered label.
unsafe fn draw_default_button(
    g: *mut GpGraphics,
    rc: &RECT,
    label: &str,
    s: f32,
    enabled: bool,
    hovered: bool,
) -> bool {
    let bg = if enabled && hovered {
        COL_CONTROL_HOVER
    } else {
        COL_CONTROL
    };
    fill_round_rect(
        g,
        rc.left as f32,
        rc.top as f32,
        (rc.right - rc.left) as f32,
        (rc.bottom - rc.top) as f32,
        9.0 * s,
        bg,
    );
    let color = if enabled { COL_INK } else { COL_MUTED };
    let font_px = 11.2 * s;
    let text_w = measure_text_width(g, label, "Segoe UI", font_px, false);
    let star_r = 6.2 * s;
    let gap = 5.0 * s;
    let total = star_r * 2.0 + gap + text_w;
    let start_x = (rc.left + rc.right) as f32 / 2.0 - total / 2.0;
    let cy = (rc.top + rc.bottom) as f32 / 2.0;
    draw_star(g, start_x + star_r, cy, star_r, color, 1.15 * s);
    draw_text(
        g,
        label,
        start_x + star_r * 2.0 + gap,
        rc.top as f32,
        text_w + 8.0 * s,
        (rc.bottom - rc.top) as f32,
        "Segoe UI",
        font_px,
        false,
        color,
        ALIGN_NEAR,
        VALIGN_CENTER,
        false,
    );
    true
}

unsafe fn draw_preview_text(
    g: *mut GpGraphics,
    rc: &RECT,
    family: &str,
    base_px: f32,
    ink: u32,
) {
    let pad_x = 22.0 * 1.0;
    let _ = pad_x;
    // Padding scales with the preview height relative to the 244 px design.
    let h = (rc.bottom - rc.top) as f32;
    let scale = (h / 244.0).clamp(0.75, 1.6);
    let pad_x = 22.0 * scale;
    let pad_y = 18.0 * scale;
    let avail_w = ((rc.right - rc.left) as f32 - 2.0 * pad_x).max(40.0);
    let avail_h = (h - 2.0 * pad_y).max(30.0);

    let mut px = base_px.max(8.0);
    let min_px = 7.0;
    let mut title_h;
    let mut body_h;
    loop {
        title_h = measure_text_height(g, PREVIEW_TITLE, avail_w, family, px, true, false);
        body_h = measure_text_height(g, PREVIEW_BODY, avail_w, family, px, false, true);
        let gap = (px * 0.12).max(1.0);
        if title_h + gap + body_h <= avail_h || px <= min_px {
            break;
        }
        px -= 0.5;
    }
    let gap = (px * 0.12).max(1.0);
    let total = title_h + gap + body_h;
    let start_y = rc.top as f32 + ((h - total) / 2.0).max(pad_y * 0.5);
    let text_x = rc.left as f32 + pad_x;

    draw_text(
        g,
        PREVIEW_TITLE,
        text_x,
        start_y,
        avail_w,
        title_h + 4.0,
        family,
        px,
        true,
        ink,
        ALIGN_NEAR,
        VALIGN_NEAR,
        false,
    );
    draw_text(
        g,
        PREVIEW_BODY,
        text_x,
        start_y + title_h + gap,
        avail_w,
        body_h + 8.0,
        family,
        px,
        false,
        ink,
        ALIGN_NEAR,
        VALIGN_NEAR,
        true,
    );
}

unsafe fn paint_settings(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let _ = BeginPaint(hwnd, &mut ps);

    let Some(index) = window_index(hwnd) else {
        let _ = EndPaint(hwnd, &ps);
        return;
    };
    ensure_wheel(index);
    let layout = settings_layout(hwnd);

    if let Some(buf) = PaintBuffer::begin(hwnd, layout.w, layout.h) {
        let g = buf.g;
        clear(g, COL_BG);

        let s = layout.s;
        let (note, settings, win_hex, win_hsv, win_hover, win_invalid) = {
            let a = app();
            let win = &a.settings_windows[index];
            (
                a.note(&win.note_id).cloned(),
                a.store.settings.clone(),
                win.hex.clone(),
                win.hsv,
                win.hover,
                win.hex_invalid,
            )
        };
        let Some(note) = note else {
            buf.finish();
            let _ = EndPaint(hwnd, &ps);
            return;
        };

        // Header
        draw_text(
            g,
            "Settings",
            22.0 * s,
            14.0 * s,
            300.0 * s,
            34.0 * s,
            "Segoe UI",
            21.0 * s,
            true,
            COL_INK,
            ALIGN_NEAR,
            VALIGN_CENTER,
            false,
        );
        {
            let (cx, cy) = center(&layout.close);
            if win_hover == HOVER_CLOSE {
                fill_circle(g, cx, cy, 15.0 * s, COL_CONTROL);
            }
            let half = 6.2 * s;
            draw_line(g, cx - half, cy - half, cx + half, cy + half, COL_INK, 1.8 * s, true);
            draw_line(g, cx + half, cy - half, cx - half, cy + half, COL_INK, 1.8 * s, true);
        }

        // Section labels
        draw_text(
            g,
            "Background color",
            22.0 * s,
            58.0 * s,
            300.0 * s,
            28.0 * s,
            "Segoe UI",
            18.5 * s,
            false,
            COL_INK,
            ALIGN_NEAR,
            VALIGN_CENTER,
            false,
        );
        draw_text(
            g,
            "Font",
            layout.font_x as f32,
            93.0 * s,
            90.0 * s,
            26.0 * s,
            "Segoe UI",
            18.5 * s,
            false,
            COL_INK,
            ALIGN_NEAR,
            VALIGN_CENTER,
            false,
        );

        // Color wheel (no shadow, no drop ring — just the wheel itself).
        if let Some(win) = app().settings_windows.get(index) {
            if let Some(wheel) = &win.wheel {
                wheel.draw(
                    g,
                    layout.wheel.left as f32,
                    layout.wheel.top as f32,
                    (layout.wheel.right - layout.wheel.left) as f32,
                );
            }
        }
        {
            let (cx, cy) = center(&layout.wheel);
            let radius = (layout.wheel.right - layout.wheel.left) as f32 / 2.0;
            let angle = win_hsv.h.to_radians();
            let dist = win_hsv.s.clamp(0.0, 1.0) * radius;
            let mx = cx + angle.sin() * dist;
            let my = cy - angle.cos() * dist;
            stroke_circle(g, mx, my, 9.7 * s, with_alpha(0xFF00_0000, 120), 1.2 * s);
            stroke_circle(g, mx, my, 8.8 * s, COL_WHITE, 2.3 * s);
            fill_circle(g, mx, my, 8.4 * s, argb_hex(&win_hex));
        }

        // Size stepper
        {
            let r_dec = &layout.dec;
            let r_inc = &layout.inc;
            if win_hover == HOVER_DEC {
                fill_round_rect(g, r_dec.left as f32, r_dec.top as f32, (r_dec.right - r_dec.left) as f32, (r_dec.bottom - r_dec.top) as f32, 6.0 * s, COL_CONTROL);
            }
            if win_hover == HOVER_INC {
                fill_round_rect(g, r_inc.left as f32, r_inc.top as f32, (r_inc.right - r_inc.left) as f32, (r_inc.bottom - r_inc.top) as f32, 6.0 * s, COL_CONTROL);
            }
            draw_text(g, "A−", r_dec.left as f32, r_dec.top as f32, (r_dec.right - r_dec.left) as f32, (r_dec.bottom - r_dec.top) as f32, "Segoe UI", 10.8 * s, false, COL_INK, ALIGN_CENTER, VALIGN_CENTER, false);
            draw_text(g, "A+", r_inc.left as f32, r_inc.top as f32, (r_inc.right - r_inc.left) as f32, (r_inc.bottom - r_inc.top) as f32, "Segoe UI", 10.8 * s, false, COL_INK, ALIGN_CENTER, VALIGN_CENTER, false);
            let size_text = format!("{}", normalize_font_size(note.font_size) as i32);
            draw_text(g, &size_text, layout.value_rect.left as f32, layout.value_rect.top as f32, (layout.value_rect.right - layout.value_rect.left) as f32, (layout.value_rect.bottom - layout.value_rect.top) as f32, "Segoe UI", 11.0 * s, false, COL_MUTED, ALIGN_CENTER, VALIGN_CENTER, false);
        }

        // Font tiles
        let selected_font = normalize_font(&note.font).unwrap_or_else(|| DEFAULT_FONT.to_string());
        for (i, font) in FONTS.iter().enumerate() {
            let tile = &layout.font_tiles[i];
            let selected = font.name == selected_font;
            let hovered = win_hover == HOVER_FONT_BASE + i as i32;
            let bg = if selected {
                COL_SELECTED
            } else if hovered {
                COL_CONTROL_HOVER
            } else {
                COL_CONTROL
            };
            fill_round_rect(g, tile.left as f32, tile.top as f32, (tile.right - tile.left) as f32, (tile.bottom - tile.top) as f32, 6.0 * s, bg);
            let color = if selected { 0xFFFF_FFF8 } else { COL_INK };
            draw_text(
                g,
                font.label,
                tile.left as f32,
                tile.top as f32,
                (tile.right - tile.left) as f32,
                (tile.bottom - tile.top) as f32,
                font.name,
                8.7 * s,
                selected,
                color,
                ALIGN_CENTER,
                VALIGN_CENTER,
                false,
            );
        }

        // Default font button
        let font_is_default = selected_font == settings.default_font;
        draw_default_button(
            g,
            &layout.default_font,
            if font_is_default { "Default font for new notes" } else { "Use as default for new notes" },
            s,
            !font_is_default,
            win_hover == HOVER_DEFAULT_FONT,
        );

        // Hex field (child EDIT draws the digits on top)
        {
            let f = &layout.hex_field;
            fill_round_rect(g, f.left as f32, f.top as f32, (f.right - f.left) as f32, (f.bottom - f.top) as f32, 10.0 * s, COL_WHITE);
            let border = if win_invalid { COL_RED } else { COL_LINE };
            stroke_round_rect(g, f.left as f32 + 0.5, f.top as f32 + 0.5, (f.right - f.left) as f32 - 1.0, (f.bottom - f.top) as f32 - 1.0, 10.0 * s, border, if win_invalid { 1.6 * s } else { 1.0 * s });
            draw_text(g, "#", f.left as f32 + 14.0 * s, f.top as f32, 16.0 * s, (f.bottom - f.top) as f32, "Segoe UI", 16.0 * s, false, COL_MUTED, ALIGN_NEAR, VALIGN_CENTER, false);
        }

        // Brightness slider
        {
            draw_text(g, "Brightness", layout.bright_label.left as f32, layout.bright_label.top as f32, (layout.bright_label.right - layout.bright_label.left) as f32, (layout.bright_label.bottom - layout.bright_label.top) as f32, "Segoe UI", 11.0 * s, false, COL_INK, ALIGN_NEAR, VALIGN_CENTER, false);
            let t = &layout.bright_track;
            let hue_rgb = hsv_to_rgb(Hsv { h: win_hsv.h, s: 1.0, v: 1.0 });
            let right_color = hue_rgb.argb();
            fill_round_rect_gradient(
                g,
                t.left as f32,
                t.top as f32,
                (t.right - t.left) as f32,
                (t.bottom - t.top) as f32,
                5.0 * s,
                0xFF00_0000,
                right_color,
            );
            let travel = (t.right - t.left) as f32 - 18.0 * s;
            let thumb_x = t.left as f32 + 9.0 * s + win_hsv.v.clamp(0.0, 1.0) * travel;
            let thumb_y = (t.top + t.bottom) as f32 / 2.0;
            fill_circle(g, thumb_x, thumb_y, 8.8 * s, COL_WHITE);
            stroke_circle(g, thumb_x, thumb_y, 8.8 * s, COL_INK, 1.8 * s);
        }

        // Default color button
        let color_is_default = normalize_hex(&note.color).unwrap_or_else(|| DEFAULT_COLOR.to_string()) == settings.default_color;
        draw_default_button(
            g,
            &layout.default_color,
            if color_is_default { "Default color for new notes" } else { "Use as default for new notes" },
            s,
            !color_is_default,
            win_hover == HOVER_DEFAULT_COLOR,
        );

        // Preview card
        {
            let p = &layout.preview;
            fill_round_rect(g, p.left as f32, p.top as f32, (p.right - p.left) as f32, (p.bottom - p.top) as f32, 14.0 * s, argb_hex(&win_hex));
            let ink = note_ink(&win_hex);
            let family = normalize_font(&note.font).unwrap_or_else(|| DEFAULT_FONT.to_string());
            draw_preview_text(g, p, &family, (note.font_size as f32) * s, ink);
        }

        buf.finish();
    }
    let _ = EndPaint(hwnd, &ps);
}

fn handle_button_down(index: usize, layout: &SettingsLayout, x: i32, y: i32) -> bool {
    let Some((note_font, note_color, default_font, default_color, hwnd)) =
        app().settings_windows.get(index).and_then(|win| {
            let note = app().note(&win.note_id)?.clone();
            let settings = app().store.settings.clone();
            Some((
                normalize_font(&note.font).unwrap_or_else(|| DEFAULT_FONT.to_string()),
                normalize_hex(&note.color).unwrap_or_else(|| DEFAULT_COLOR.to_string()),
                settings.default_font,
                settings.default_color,
                win.hwnd,
            ))
        })
    else {
        return false;
    };
    let _ = hwnd;

    if inside(&layout.close, x, y) {
        unsafe {
            let _ = DestroyWindow(app().settings_windows[index].hwnd);
        }
        return true;
    }
    if inside(&layout.dec, x, y) {
        unsafe {
            change_font_size(index, -2.0);
        }
        return true;
    }
    if inside(&layout.inc, x, y) {
        unsafe {
            change_font_size(index, 2.0);
        }
        return true;
    }
    for (i, tile) in layout.font_tiles.iter().enumerate() {
        if inside(tile, x, y) {
            if FONTS[i].name != note_font {
                unsafe {
                    choose_font(index, FONTS[i].name);
                }
            }
            return true;
        }
    }
    if inside(&layout.default_font, x, y) {
        if note_font != default_font {
            unsafe {
                make_default_font(index);
            }
        }
        return true;
    }
    if inside(&layout.default_color, x, y) {
        if note_color != default_color {
            unsafe {
                make_default_color(index);
            }
        }
        return true;
    }
    if inside(&layout.wheel, x, y) {
        unsafe {
            let _ = SetCapture(hwnd_of(index));
            if let Some(win) = app().settings_windows.get_mut(index) {
                win.drag = DRAG_WHEEL;
            }
            update_wheel_from_point(index, x, y);
        }
        return true;
    }
    if inside(&layout.bright_hit, x, y) {
        unsafe {
            let _ = SetCapture(hwnd_of(index));
            if let Some(win) = app().settings_windows.get_mut(index) {
                win.drag = DRAG_SLIDER;
            }
            update_slider_from_point(index, x);
        }
        return true;
    }
    false
}

fn hwnd_of(index: usize) -> HWND {
    app()
        .settings_windows
        .get(index)
        .map(|win| win.hwnd)
        .unwrap_or_default()
}

unsafe fn set_hover(hwnd: HWND, index: usize, hover: i32) {
    let mut changed = false;
    if let Some(win) = app().settings_windows.get_mut(index) {
        if win.hover != hover {
            win.hover = hover;
            changed = true;
        }
    }
    if changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam.0 as *mut MINMAXINFO);
            let s = scale_of(hwnd);
            info.ptMinTrackSize.x = (SETTINGS_MIN_WIDTH as f32 * s).round() as i32;
            info.ptMinTrackSize.y = (SETTINGS_MIN_HEIGHT as f32 * s).round() as i32;
            info.ptMaxTrackSize.x = 2400;
            info.ptMaxTrackSize.y = 1800;
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_settings(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            if let Some(index) = window_index(hwnd) {
                let layout = settings_layout(hwnd);
                if let Some(win) = app().settings_windows.get(index) {
                    position_hex_edit(win, &layout);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let Some(index) = window_index(hwnd) else {
                return LRESULT(0);
            };
            let mode = app().settings_windows[index].move_mode;
            if mode == 1 || mode == 2 {
                let (start, rc0, edges) = {
                    let w = &app().settings_windows[index];
                    (w.drag_start, w.drag_rect, w.resize_edges)
                };
                let mut cur = POINT::default();
                let _ = GetCursorPos(&mut cur);
                let dx = cur.x - start.x;
                let dy = cur.y - start.y;
                if mode == 1 {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        rc0.left + dx,
                        rc0.top + dy,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                } else {
                    let s = scale_of(hwnd);
                    let minw = (SETTINGS_MIN_WIDTH as f32 * s).round() as i32;
                    let minh = (SETTINGS_MIN_HEIGHT as f32 * s).round() as i32;
                    let mut rc = rc0;
                    if edges & 1 != 0 {
                        rc.left = (rc.left + dx).min(rc.right - minw);
                    }
                    if edges & 2 != 0 {
                        rc.right = (rc.right + dx).max(rc.left + minw);
                    }
                    if edges & 4 != 0 {
                        rc.top = (rc.top + dy).min(rc.bottom - minh);
                    }
                    if edges & 8 != 0 {
                        rc.bottom = (rc.bottom + dy).max(rc.top + minh);
                    }
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        rc.left,
                        rc.top,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                return LRESULT(0);
            }

            let x = signed_x(lparam.0);
            let y = signed_y(lparam.0);
            let drag = app().settings_windows[index].drag;
            if drag == DRAG_WHEEL {
                update_wheel_from_point(index, x, y);
            } else if drag == DRAG_SLIDER {
                update_slider_from_point(index, x);
            } else {
                let layout = settings_layout(hwnd);
                let hover = hit_hover(&layout, x, y);
                set_hover(hwnd, index, hover);
                let need_track = {
                    let win = &mut app().settings_windows[index];
                    if !win.tracking_mouse {
                        win.tracking_mouse = true;
                        true
                    } else {
                        false
                    }
                };
                if need_track {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(index) = window_index(hwnd) {
                if let Some(win) = app().settings_windows.get_mut(index) {
                    win.tracking_mouse = false;
                }
                set_hover(hwnd, index, HOVER_NONE);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let Some(index) = window_index(hwnd) else {
                return LRESULT(0);
            };
            let x = signed_x(lparam.0);
            let y = signed_y(lparam.0);
            let layout = settings_layout(hwnd);
            if handle_button_down(index, &layout, x, y) {
                return LRESULT(0);
            }
            let edges = settings_resize_edges(&layout, x, y);
            let header = y < (50.0 * layout.s) as i32;
            let mut cur = POINT::default();
            let _ = GetCursorPos(&mut cur);
            let mut rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rc);
            if let Some(win) = app().settings_windows.get_mut(index) {
                win.drag_start = cur;
                win.drag_rect = rc;
                win.resize_edges = 0;
                win.move_mode = 0;
                if header && edges == 0 {
                    win.move_mode = 1;
                    let _ = SetCapture(hwnd);
                } else if edges != 0 {
                    win.move_mode = 2;
                    win.resize_edges = edges;
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if let Some(index) = window_index(hwnd) {
                let (was_dragging, was_moving) = {
                    let w = &app().settings_windows[index];
                    (w.drag != DRAG_NONE, w.move_mode != 0)
                };
                if let Some(win) = app().settings_windows.get_mut(index) {
                    win.drag = DRAG_NONE;
                    win.move_mode = 0;
                    win.resize_edges = 0;
                }
                if was_dragging || was_moving {
                    let _ = ReleaseCapture();
                    app().save_now();
                }
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if loword(lparam.0) as u32 == HTCLIENT {
                if let Some(_index) = window_index(hwnd) {
                    let (x, y) = client_cursor(hwnd);
                    let layout = settings_layout(hwnd);
                    let edges = settings_resize_edges(&layout, x, y);
                    let cursor = match edges {
                        5 | 10 => LoadCursorW(None, IDC_SIZENWSE),
                        6 | 9 => LoadCursorW(None, IDC_SIZENESW),
                        1 | 2 => LoadCursorW(None, IDC_SIZEWE),
                        4 | 8 => LoadCursorW(None, IDC_SIZENS),
                        _ => {
                            if inside(&layout.wheel, x, y) {
                                LoadCursorW(None, IDC_CROSS)
                            } else if inside(&layout.bright_hit, x, y)
                                || hit_hover(&layout, x, y) != HOVER_NONE
                            {
                                LoadCursorW(None, IDC_HAND)
                            } else {
                                LoadCursorW(None, IDC_ARROW)
                            }
                        }
                    };
                    if let Ok(cur) = cursor {
                        SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = loword(wparam.0 as isize) as usize;
            let code = hiword(wparam.0 as isize) as u32;
            if id == HEX_EDIT_ID {
                if code == EN_CHANGE {
                    if let Some(index) = window_index(hwnd) {
                        on_hex_changed(index);
                    }
                }
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            let is_hex = window_index(hwnd)
                .map(|idx| app().settings_windows[idx].hex_edit.0 == lparam.0 as *mut core::ffi::c_void)
                .unwrap_or(false);
            if is_hex {
                let _ = SetBkColor(hdc, COLORREF(0x00FF_FFFF));
                let _ = SetTextColor(hdc, COLORREF(0x0017_150F));
                if let Some(win) = window_index(hwnd).and_then(|idx| app().settings_windows.get(idx)) {
                    return LRESULT(win.white_brush.0 as isize);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let removed = {
                let a = app();
                if let Some(idx) = a.settings_windows.iter().position(|win| win.hwnd == hwnd) {
                    Some(a.settings_windows.remove(idx))
                } else {
                    None
                }
            };
            if let Some(win) = removed {
                let _ = DeleteObject(HGDIOBJ(win.hex_font.0));
                let _ = DeleteObject(HGDIOBJ(win.white_brush.0));
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if let Some(index) = window_index(hwnd) {
                let layout = settings_layout(hwnd);
                let new_font = make_hex_font(layout.s);
                if let Some(win) = app().settings_windows.get_mut(index) {
                    let old = win.hex_font;
                    win.hex_font = new_font;
                    let _ = SendMessageW(win.hex_edit, WM_SETFONT, Some(WPARAM(new_font.0 as usize)), Some(LPARAM(1)));
                    if !old.0.is_null() {
                        let _ = DeleteObject(HGDIOBJ(old.0));
                    }
                    win.wheel = None;
                    position_hex_edit(win, &layout);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
