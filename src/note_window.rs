//! Native sticky-note windows: borderless frame, drawn header, real EDIT control.

use crate::app::{app, WM_SHOW_ALL};
use crate::gfx::*;
use crate::model::*;
use crate::settings_window;
use crate::winutil::*;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const EDIT_ID: usize = 101;
const MENU_SAVE: usize = 1;
const MENU_SETTINGS: usize = 2;
const MENU_DUPLICATE: usize = 3;
const MENU_DELETE: usize = 4;

const WM_MOUSELEAVE: u32 = 0x02A3;
const EM_SETMARGINS: u32 = 0x00D3;
const EM_SETLIMITTEXT: u32 = 0x00C5;
const EM_SETCUEBANNER: u32 = 0x1501;

pub struct NoteWin {
    pub hwnd: HWND,
    pub edit: HWND,
    pub note_id: String,
    pub bg_brush: HBRUSH,
    pub edit_font: HFONT,
    pub old_edit_proc: isize,
    pub hover: i32,
    pub tracking_mouse: bool,
    pub suppress_edit_change: bool,
    pub drag_mode: i32,
    pub resize_edges: i32,
    pub pressed_button: i32,
    pub drag_start: POINT,
    pub drag_rect: RECT,
}

struct NoteLayout {
    s: f32,
    w: i32,
    h: i32,
    header_h: i32,
    plus: RECT,
    min: RECT,
    close: RECT,
    edit: RECT,
}

fn rect_contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn note_border(s: f32) -> i32 {
    (6.0 * s).round().max(3.0) as i32
}

fn resize_edges(layout: &NoteLayout, x: i32, y: i32) -> i32 {
    let b = note_border(layout.s);
    let mut edges = 0;
    if x < b {
        edges |= 1; // left
    }
    if x >= layout.w - b {
        edges |= 2; // right
    }
    if y < b {
        edges |= 4; // top
    }
    if y >= layout.h - b {
        edges |= 8; // bottom
    }
    edges
}

fn note_layout(hwnd: HWND) -> NoteLayout {
    unsafe {
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let s = scale_of(hwnd);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);
        let header_h = (50.0 * s).round() as i32;
        let border = note_border(s);
        let btn = 36.0 * s;
        let cy = 25.0 * s;
        let plus_cx = 24.0 * s;
        let close_cx = w as f32 - 24.0 * s;
        let min_cx = w as f32 - 60.0 * s;
        let mk = |cx: f32| RECT {
            left: (cx - btn / 2.0).round() as i32,
            top: (cy - btn / 2.0).round() as i32,
            right: (cx + btn / 2.0).round() as i32,
            bottom: (cy + btn / 2.0).round() as i32,
        };
        NoteLayout {
            s,
            w,
            h,
            header_h,
            plus: mk(plus_cx),
            min: mk(min_cx),
            close: mk(close_cx),
            // Keep a thin painted rim around the editor so edge/corner resizing
            // is handled by the frame window even where the edit would cover it.
            edit: RECT {
                left: border,
                top: header_h,
                right: w - border,
                bottom: h - border,
            },
        }
    }
}

fn hit_header_button(layout: &NoteLayout, x: i32, y: i32) -> i32 {
    if rect_contains(&layout.plus, x, y) {
        1
    } else if rect_contains(&layout.min, x, y) {
        2
    } else if rect_contains(&layout.close, x, y) {
        3
    } else {
        0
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

pub fn note_id_for_hwnd(hwnd: HWND) -> Option<String> {
    app()
        .note_windows
        .iter()
        .find(|win| win.hwnd == hwnd)
        .map(|win| win.note_id.clone())
}

fn make_edit_font(note: &Note, scale: f32) -> HFONT {
    let px = (normalize_font_size(note.font_size) as f32 * scale).round().max(8.0) as i32;
    let family = normalize_font(&note.font).unwrap_or_else(|| DEFAULT_FONT.to_string());
    let family_w = to_wide(&family);
    unsafe {
        CreateFontW(
            -px,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            pcwstr(&family_w),
        )
    }
}

fn make_bg_brush(note: &Note) -> HBRUSH {
    let rgb = hex_to_rgb(&note.color).unwrap_or(Rgb { r: 251, g: 192, b: 45 });
    unsafe { CreateSolidBrush(COLORREF(rgb.colorref())) }
}

fn layout_edit(win: &NoteWin, layout: &NoteLayout) {
    unsafe {
        let _ = MoveWindow(
            win.edit,
            layout.edit.left,
            layout.edit.top,
            layout.edit.right - layout.edit.left,
            layout.edit.bottom - layout.edit.top,
            true,
        );
        let margin = ((19.0 * layout.s).round() as i32 - note_border(layout.s)).max(0) as isize;
        send(win.edit, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, (margin & 0xFFFF) | ((margin & 0xFFFF) << 16));
    }
}

pub fn open_note_window(note_id: &str, focus: bool) -> Result<HWND, String> {
    let Some(note) = app().note(note_id).cloned() else {
        return Err("That note no longer exists.".to_string());
    };

    let target_scale = system_scale();
    let default_size = (DEFAULT_NOTE_SIZE as f32 * target_scale).round() as i32;
    let _ = default_size;
    let (x, y, w, h) = fit_rect(
        note.x.map(|v| v.round() as i32),
        note.y.map(|v| v.round() as i32),
        note.width.round() as i32,
        note.height.round() as i32,
        MIN_NOTE_SIZE,
        MIN_NOTE_SIZE,
    );

    unsafe {
        let title_w = to_wide("LW Notes");
        // No native frame/caption: the square note is drawn edge to edge by us.
        // Moving and resizing are handled directly so there is no white OS rim.
        let style = WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU | WS_CLIPCHILDREN;
        let exstyle = WS_EX_APPWINDOW;
        let hwnd = CreateWindowExW(
            exstyle,
            PCWSTR(app().note_class as usize as *const u16),
            pcwstr(&title_w),
            style,
            x,
            y,
            w,
            h,
            None,
            None,
            None,
            None,
        )
        .map_err(|err| format!("Could not open the note window: {err}"))?;

        let a = app();
        let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(a.icon_big.0 as isize)));
        let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(a.icon_small.0 as isize)));

        let layout = note_layout(hwnd);
        let bg_brush = make_bg_brush(&note);
        let edit_font = make_edit_font(&note, layout.s);
        let edit_class = w!("EDIT");
        let content_w = to_wide(&note.content);
        let edit_style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WINDOW_STYLE(
                (ES_LEFT | ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32,
            );
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            edit_class,
            pcwstr(&content_w),
            edit_style,
            layout.edit.left,
            layout.edit.top,
            layout.edit.right - layout.edit.left,
            layout.edit.bottom - layout.edit.top,
            Some(hwnd),
            Some(HMENU(EDIT_ID as *mut core::ffi::c_void)),
            Some(a.hinstance),
            None,
        )
        .map_err(|err| format!("Could not create the note editor: {err}"))?;

        let _ = SendMessageW(edit, WM_SETFONT, Some(WPARAM(edit_font.0 as usize)), Some(LPARAM(1)));
        send(edit, EM_SETLIMITTEXT, 1_000_000, 0);
        let old_edit_proc = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_subclass_proc as *const () as usize as isize);
        let cue = to_wide("Write a note…");
        send(edit, EM_SETCUEBANNER, 1, cue.as_ptr() as isize);

        a.note_windows.push(NoteWin {
            hwnd,
            edit,
            note_id: note_id.to_string(),
            bg_brush,
            edit_font,
            old_edit_proc,
            hover: 0,
            tracking_mouse: false,
            suppress_edit_change: false,
            drag_mode: 0,
            resize_edges: 0,
            pressed_button: 0,
            drag_start: POINT::default(),
            drag_rect: RECT::default(),
        });
        if let Some(win) = a.note_window(note_id) {
            let win_ref = win as *const NoteWin;
            layout_edit(&*win_ref, &layout);
        }
        if let Some(win) = a.note_window_mut(note_id) {
            win.suppress_edit_change = false;
        }

        let _ = ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNA });
        if focus {
            let _ = SetForegroundWindow(hwnd);
            let _ = BringWindowToTop(hwnd);
            let _ = SetFocus(Some(edit));
        }
        let _ = WM_SHOW_ALL;
        Ok(hwnd)
    }
}

pub fn destroy_note_window(note_id: &str) {
    if let Some(win) = app().note_window(note_id) {
        let hwnd = win.hwnd;
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

pub fn destroy_all_notes() {
    loop {
        let Some(win) = app().note_windows.last() else {
            break;
        };
        let hwnd = win.hwnd;
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Applies a changed color/font/size to an open note window immediately.
pub fn apply_style(note: &Note) {
    let a = app();
    let Some(idx) = a.note_windows.iter().position(|win| win.note_id == note.id) else {
        return;
    };
    unsafe {
        let (hwnd, edit, scale) = {
            let win = &a.note_windows[idx];
            (win.hwnd, win.edit, scale_of(win.hwnd))
        };

        let new_brush = make_bg_brush(note);
        let new_font = make_edit_font(note, scale);
        {
            let win = &mut a.note_windows[idx];
            let old_brush = win.bg_brush;
            let old_font = win.edit_font;
            win.bg_brush = new_brush;
            win.edit_font = new_font;
            let _ = SendMessageW(edit, WM_SETFONT, Some(WPARAM(new_font.0 as usize)), Some(LPARAM(1)));
            if !old_brush.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(old_brush.0));
            }
            if !old_font.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(old_font.0));
            }
        }
        let _ = InvalidateRect(Some(hwnd), None, true);
        let _ = InvalidateRect(Some(edit), None, true);
        let _ = UpdateWindow(hwnd);
        let _ = UpdateWindow(edit);
    }
}

fn hide_note(hwnd: HWND) {
    app().save_now();
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn export_current(note_id: &str, owner: Option<HWND>) {
    let Some(note) = app().note(note_id).cloned() else {
        return;
    };
    if let Err(err) = export_lw(&note) {
        unsafe {
            show_error(owner, "Couldn't save the .lw file", &err);
        }
    }
}

fn show_note_menu(hwnd: HWND, x: i32, y: i32) {
    let Some(note_id) = note_id_for_hwnd(hwnd) else {
        return;
    };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let add = |text: &str, id: usize, flags: MENU_ITEM_FLAGS| {
            let wide = to_wide(text);
            let _ = AppendMenuW(menu, flags, id, pcwstr(&wide));
        };
        add("Save as .lw file\tCtrl+S", MENU_SAVE, MF_STRING);
        add("Settings", MENU_SETTINGS, MF_STRING);
        add("Duplicate note", MENU_DUPLICATE, MF_STRING);
        let empty = to_wide("");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, pcwstr(&empty));
        add("Delete note", MENU_DELETE, MF_STRING);

        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0,
            x,
            y,
            hwnd,
            None,
        )
        .0 as usize;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        match cmd {
            MENU_SAVE => export_current(&note_id, Some(hwnd)),
            MENU_SETTINGS => {
                if let Err(err) = settings_window::open_settings_window(&note_id) {
                    show_error(Some(hwnd), "Couldn't open settings", &err);
                }
            }
            MENU_DUPLICATE => {
                app().duplicate_note(&note_id);
            }
            MENU_DELETE => {
                if confirm_delete(hwnd) {
                    app().delete_note(&note_id);
                }
            }
            _ => {}
        }
    }
}

fn handle_shortcut(note_hwnd: HWND, vk: u32) -> bool {
    let ctrl = unsafe { (GetKeyState(0x11) as u16 & 0x8000) != 0 };
    if !ctrl {
        return false;
    }
    let note_id = note_id_for_hwnd(note_hwnd);
    match vk {
        0x4E => {
            // Ctrl+N
            app().create_note();
            true
        }
        0x53 => {
            // Ctrl+S
            if let Some(id) = note_id {
                export_current(&id, Some(note_hwnd));
            }
            true
        }
        _ => false,
    }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = GetParent(hwnd).unwrap_or_default();
    if msg == WM_KEYDOWN {
        let vk = wparam.0 as u32;
        if note_id_for_hwnd(parent).is_some() && handle_shortcut(parent, vk) {
            return LRESULT(0);
        }
    }
    if msg == WM_CONTEXTMENU && note_id_for_hwnd(parent).is_some() {
        let (x, y) = if lparam.0 == -1 {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            (pt.x, pt.y)
        } else {
            (signed_x(lparam.0), signed_y(lparam.0))
        };
        show_note_menu(parent, x, y);
        return LRESULT(0);
    }

    let old = app()
        .note_windows
        .iter()
        .find(|win| win.edit == hwnd)
        .map(|win| win.old_edit_proc)
        .unwrap_or(0);
    if old == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let old_proc: WNDPROC = std::mem::transmute(old);
    CallWindowProcW(old_proc, hwnd, msg, wparam, lparam)
}

fn update_geometry_from_window(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return;
        }
        let note_id = note_id_for_hwnd(hwnd);
        let Some(note_id) = note_id else {
            return;
        };
        let mut rc = RECT::default();
        if GetWindowRect(hwnd, &mut rc).is_err() {
            return;
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < 100 || h < 100 {
            return;
        }
        let mut changed = false;
        if let Some(note) = app().note_mut(&note_id) {
            let nx = rc.left as f64;
            let ny = rc.top as f64;
            let nw = w as f64;
            let nh = h as f64;
            if note.x != Some(nx) || note.y != Some(ny) {
                note.x = Some(nx);
                note.y = Some(ny);
                changed = true;
            }
            if note.width != nw || note.height != nh {
                note.width = nw;
                note.height = nh;
                changed = true;
            }
        }
        if changed {
            app().mark_dirty();
        }
    }
}

unsafe fn paint_note(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let _ = BeginPaint(hwnd, &mut ps);
    let layout = note_layout(hwnd);
    let data = app()
        .note_windows
        .iter()
        .find(|win| win.hwnd == hwnd)
        .and_then(|win| app().note(&win.note_id).cloned().map(|note| (note, win.hover)));

    if let Some(buf) = PaintBuffer::begin(hwnd, layout.w, layout.h) {
        let g = buf.g;
        if let Some((note, hover)) = data {
            let bg = argb_hex(&note.color);
            let ink = note_ink(&note.color);
            let dark = is_dark(&note.color);
            clear(g, bg);

            let s = layout.s;
            let hover_color = with_alpha(ink, if dark { 34 } else { 24 });

            if hover == 1 {
                fill_circle(g, layout.plus.left as f32 + (layout.plus.right - layout.plus.left) as f32 / 2.0,
                    layout.plus.top as f32 + (layout.plus.bottom - layout.plus.top) as f32 / 2.0,
                    18.0 * s, hover_color);
            } else if hover == 2 {
                fill_circle(g, layout.min.left as f32 + (layout.min.right - layout.min.left) as f32 / 2.0,
                    layout.min.top as f32 + (layout.min.bottom - layout.min.top) as f32 / 2.0,
                    18.0 * s, hover_color);
            } else if hover == 3 {
                fill_circle(g, layout.close.left as f32 + (layout.close.right - layout.close.left) as f32 / 2.0,
                    layout.close.top as f32 + (layout.close.bottom - layout.close.top) as f32 / 2.0,
                    18.0 * s, hover_color);
            }

            // Plus (top-left)
            let plus_cx = 24.0 * s;
            let plus_cy = 25.0 * s;
            let arm = 12.0 * s;
            let stroke = 2.7 * s;
            draw_line(g, plus_cx - arm, plus_cy, plus_cx + arm, plus_cy, ink, stroke, true);
            draw_line(g, plus_cx, plus_cy - arm, plus_cx, plus_cy + arm, ink, stroke, true);

            // Minus (top-right group)
            let close_cx = layout.w as f32 - 24.0 * s;
            let min_cx = layout.w as f32 - 60.0 * s;
            let cy = 25.0 * s;
            let half_minus = 9.4 * s;
            draw_line(g, min_cx - half_minus, cy, min_cx + half_minus, cy, ink, stroke, true);

            // Close X
            let half_x = 8.7 * s;
            draw_line(g, close_cx - half_x, cy - half_x, close_cx + half_x, cy + half_x, ink, stroke, true);
            draw_line(g, close_cx + half_x, cy - half_x, close_cx - half_x, cy + half_x, ink, stroke, true);
        }
        buf.finish();
    }
    let _ = EndPaint(hwnd, &ps);
}

pub unsafe extern "system" fn note_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam.0 as *mut MINMAXINFO);
            let s = scale_of(hwnd);
            let min = (MIN_NOTE_SIZE as f32 * s).round() as i32;
            info.ptMinTrackSize.x = min;
            info.ptMinTrackSize.y = min;
            info.ptMaxTrackSize.x = 2400;
            info.ptMaxTrackSize.y = 1800;
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_note(hwnd);
            LRESULT(0)
        }
        WM_SIZE => {
            if let Some(win) = app().note_windows.iter().find(|win| win.hwnd == hwnd) {
                let layout = note_layout(hwnd);
                layout_edit(win, &layout);
            }
            update_geometry_from_window(hwnd);
            LRESULT(0)
        }
        WM_MOVE => {
            update_geometry_from_window(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(win) = app().note_windows.iter().find(|win| win.hwnd == hwnd) {
                let mode = win.drag_mode;
                if mode == 1 || mode == 2 {
                    let mut cur = POINT::default();
                    let _ = GetCursorPos(&mut cur);
                    let dx = cur.x - win.drag_start.x;
                    let dy = cur.y - win.drag_start.y;
                    if mode == 1 {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            win.drag_rect.left + dx,
                            win.drag_rect.top + dy,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    } else {
                        let s = scale_of(hwnd);
                        let min_size = (MIN_NOTE_SIZE as f32 * s).round() as i32;
                        let mut rc = win.drag_rect;
                        let edges = win.resize_edges;
                        if edges & 1 != 0 {
                            rc.left = (rc.left + dx).min(rc.right - min_size);
                        }
                        if edges & 2 != 0 {
                            rc.right = (rc.right + dx).max(rc.left + min_size);
                        }
                        if edges & 4 != 0 {
                            rc.top = (rc.top + dy).min(rc.bottom - min_size);
                        }
                        if edges & 8 != 0 {
                            rc.bottom = (rc.bottom + dy).max(rc.top + min_size);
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
            }

            let x = signed_x(lparam.0);
            let y = signed_y(lparam.0);
            let layout = note_layout(hwnd);
            let button = hit_header_button(&layout, x, y);
            let mut need_track = false;
            if let Some(win) = app().note_windows.iter_mut().find(|win| win.hwnd == hwnd) {
                if win.hover != button {
                    win.hover = button;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                if !win.tracking_mouse {
                    win.tracking_mouse = true;
                    need_track = true;
                }
            }
            if need_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = signed_x(lparam.0);
            let y = signed_y(lparam.0);
            let layout = note_layout(hwnd);
            let button = hit_header_button(&layout, x, y);
            let edges = resize_edges(&layout, x, y);
            let header = y < layout.header_h;
            let mut cur = POINT::default();
            let _ = GetCursorPos(&mut cur);
            let mut rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rc);
            if let Some(win) = app().note_windows.iter_mut().find(|win| win.hwnd == hwnd) {
                win.pressed_button = button;
                win.drag_start = cur;
                win.drag_rect = rc;
                win.resize_edges = 0;
                win.drag_mode = 0;
                if button == 0 && edges != 0 {
                    win.drag_mode = 2;
                    win.resize_edges = edges;
                    let _ = SetCapture(hwnd);
                } else if button == 0 && header {
                    win.drag_mode = 1;
                    let _ = SetCapture(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if let Some(win) = app().note_windows.iter_mut().find(|win| win.hwnd == hwnd) {
                win.tracking_mouse = false;
                if win.hover != 0 {
                    win.hover = 0;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = signed_x(lparam.0);
            let y = signed_y(lparam.0);
            let layout = note_layout(hwnd);
            let (mode, pressed) = app()
                .note_windows
                .iter()
                .find(|win| win.hwnd == hwnd)
                .map(|win| (win.drag_mode, win.pressed_button))
                .unwrap_or((0, 0));
            if mode != 0 {
                let _ = ReleaseCapture();
                if let Some(win) = app().note_windows.iter_mut().find(|win| win.hwnd == hwnd) {
                    win.drag_mode = 0;
                    win.resize_edges = 0;
                    win.pressed_button = 0;
                }
                app().save_now();
                return LRESULT(0);
            }
            if pressed != 0 && hit_header_button(&layout, x, y) == pressed {
                match pressed {
                    1 => {
                        app().create_note();
                    }
                    2 => {
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                    }
                    3 => hide_note(hwnd),
                    _ => {}
                }
            }
            if let Some(win) = app().note_windows.iter_mut().find(|win| win.hwnd == hwnd) {
                win.pressed_button = 0;
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if let Some(win) = app().note_windows.iter_mut().find(|win| win.hwnd == hwnd) {
                win.drag_mode = 0;
                win.resize_edges = 0;
                win.pressed_button = 0;
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if loword(lparam.0) as u32 == HTCLIENT {
                let (x, y) = client_cursor(hwnd);
                let layout = note_layout(hwnd);
                let edges = resize_edges(&layout, x, y);
                let cursor = match edges {
                    5 | 10 => LoadCursorW(None, IDC_SIZENWSE),
                    6 | 9 => LoadCursorW(None, IDC_SIZENESW),
                    1 | 2 => LoadCursorW(None, IDC_SIZEWE),
                    4 | 8 => LoadCursorW(None, IDC_SIZENS),
                    _ => LoadCursorW(None, IDC_ARROW),
                };
                if let Ok(cur) = cursor {
                    SetCursor(Some(cur));
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CONTEXTMENU => {
            let (x, y) = if lparam.0 == -1 {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                (pt.x, pt.y)
            } else {
                (signed_x(lparam.0), signed_y(lparam.0))
            };
            show_note_menu(hwnd, x, y);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = loword(wparam.0 as isize) as usize;
            let code = hiword(wparam.0 as isize) as u32;
            if id == EDIT_ID && code == EN_CHANGE {
                let Some(edit) = app().note_windows.iter().find(|win| win.hwnd == hwnd).map(|win| win.edit) else {
                    return LRESULT(0);
                };
                let Some(note_id) = note_id_for_hwnd(hwnd) else {
                    return LRESULT(0);
                };
                if app().note_windows.iter().any(|win| win.hwnd == hwnd && win.suppress_edit_change) {
                    return LRESULT(0);
                }
                let text = get_window_text(edit);
                let mut changed = false;
                if let Some(note) = app().note_mut(&note_id) {
                    if note.content != text {
                        note.content = text;
                        note.updated_at = now_ms();
                        changed = true;
                    }
                }
                if changed {
                    app().mark_dirty();
                }
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            let is_edit = app()
                .note_windows
                .iter()
                .any(|win| win.hwnd == hwnd && win.edit.0 == lparam.0 as *mut core::ffi::c_void);
            if is_edit {
                let (brush, rgb, ink) = {
                    let win = app().note_windows.iter().find(|win| win.hwnd == hwnd).unwrap();
                    let note = app().note(&win.note_id);
                    let rgb = note
                        .and_then(|n| hex_to_rgb(&n.color))
                        .unwrap_or(Rgb { r: 251, g: 192, b: 45 });
                    let ink = note.map(|n| note_ink(&n.color)).unwrap_or(0xFF18_160F);
                    (win.bg_brush, rgb, ink)
                };
                let ink_rgb = Rgb {
                    r: ((ink >> 16) & 0xFF) as u8,
                    g: ((ink >> 8) & 0xFF) as u8,
                    b: (ink & 0xFF) as u8,
                };
                let _ = SetBkColor(hdc, COLORREF(rgb.colorref()));
                let _ = SetTextColor(hdc, COLORREF(ink_rgb.colorref()));
                return LRESULT(brush.0 as isize);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u32;
            if handle_shortcut(hwnd, vk) {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            if app().quitting {
                let _ = DestroyWindow(hwnd);
            } else {
                hide_note(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let removed = {
                let a = app();
                if let Some(idx) = a.note_windows.iter().position(|win| win.hwnd == hwnd) {
                    Some(a.note_windows.remove(idx))
                } else {
                    None
                }
            };
            if let Some(win) = removed {
                let _ = DeleteObject(HGDIOBJ(win.bg_brush.0));
                let _ = DeleteObject(HGDIOBJ(win.edit_font.0));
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
            if let Some(note_id) = note_id_for_hwnd(hwnd) {
                if let Some(note) = app().note(&note_id).cloned() {
                    apply_style(&note);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
