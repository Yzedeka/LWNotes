//! Windows helpers shared by the note and settings windows.

use crate::model::{hex_to_rgb, normalize_hex, DEFAULT_COLOR};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowTextLengthW, GetWindowTextW, MessageBoxW, SendMessageW,
    SetWindowTextW, MB_DEFBUTTON2, MB_ICONWARNING, MB_OK, MB_YESNO, MESSAGEBOX_STYLE,
    MESSAGEBOX_RESULT, IDYES,
};

pub fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn pcwstr(wide: &[u16]) -> PCWSTR {
    PCWSTR(wide.as_ptr())
}

pub unsafe fn send(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    SendMessageW(hwnd, msg, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0
}

pub fn loword(lparam: isize) -> i32 {
    (lparam & 0xFFFF) as u16 as i32
}

pub fn hiword(lparam: isize) -> i32 {
    ((lparam >> 16) & 0xFFFF) as u16 as i32
}

pub fn signed_x(lparam: isize) -> i32 {
    loword(lparam) as i16 as i32
}

pub fn signed_y(lparam: isize) -> i32 {
    hiword(lparam) as i16 as i32
}

pub unsafe fn get_window_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = GetWindowTextW(hwnd, &mut buf);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

pub unsafe fn set_window_text(hwnd: HWND, text: &str) {
    let wide = to_wide(text);
    let _ = SetWindowTextW(hwnd, pcwstr(&wide));
}

pub unsafe fn dpi_of(hwnd: HWND) -> u32 {
    let dpi = GetDpiForWindow(hwnd);
    if dpi == 0 {
        96
    } else {
        dpi
    }
}

pub fn system_dpi() -> u32 {
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 {
        96
    } else {
        dpi
    }
}

pub fn system_scale() -> f32 {
    system_dpi() as f32 / 96.0
}

pub unsafe fn scale_of(hwnd: HWND) -> f32 {
    dpi_of(hwnd) as f32 / 96.0
}

fn work_area_for_rect(rect: &RECT) -> RECT {
    unsafe {
        let monitor = MonitorFromRect(rect as *const RECT, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 800,
            }
        }
    }
}

fn primary_work_area() -> RECT {
    unsafe {
        let monitor = MonitorFromPoint(
            POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 800,
            }
        }
    }
}

pub fn center_on_primary(width: i32, height: i32) -> (i32, i32) {
    let work = primary_work_area();
    let w = width.min(work.right - work.left);
    let h = height.min(work.bottom - work.top);
    (
        work.left + ((work.right - work.left) - w) / 2,
        work.top + ((work.bottom - work.top) - h) / 2,
    )
}

/// Keeps a window rectangle on-screen and inside sane size limits.
pub fn fit_rect(
    x: Option<i32>,
    y: Option<i32>,
    width: i32,
    height: i32,
    min_width: i32,
    min_height: i32,
) -> (i32, i32, i32, i32) {
    let mut w = width.clamp(min_width, 2400);
    let mut h = height.clamp(min_height, 1800);

    let (mut px, mut py) = match (x, y) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            let work = primary_work_area();
            w = w.min(work.right - work.left).max(120);
            h = h.min(work.bottom - work.top).max(120);
            (
                work.left + ((work.right - work.left) - w) / 2,
                work.top + ((work.bottom - work.top) - h) / 2,
            )
        }
    };

    let rect = RECT {
        left: px,
        top: py,
        right: px + w,
        bottom: py + h,
    };
    let work = work_area_for_rect(&rect);
    let work_w = (work.right - work.left).max(1);
    let work_h = (work.bottom - work.top).max(1);
    w = w.min(work_w);
    h = h.min(work_h);
    px = px.clamp(work.left, work.right - w);
    py = py.clamp(work.top, work.bottom - h);
    (px, py, w, h)
}

/// Centers a window of the given size on the monitor that contains `anchor`.
pub fn center_on_anchor(anchor: RECT, width: i32, height: i32) -> (i32, i32, i32, i32) {
    let work = work_area_for_rect(&anchor);
    let work_w = work.right - work.left;
    let work_h = work.bottom - work.top;
    let w = width.min(work_w);
    let h = height.min(work_h);
    let ax = (anchor.left + anchor.right) / 2;
    let ay = (anchor.top + anchor.bottom) / 2;
    let x = (ax - w / 2).clamp(work.left, work.right - w);
    let y = (ay - h / 2).clamp(work.top, work.bottom - h);
    (x, y, w, h)
}

pub fn note_ink(hex: &str) -> u32 {
    let normalized = normalize_hex(hex).unwrap_or_else(|| DEFAULT_COLOR.to_string());
    let rgb = hex_to_rgb(&normalized).unwrap_or(crate::model::Rgb {
        r: 24,
        g: 22,
        b: 15,
    });
    if crate::model::is_dark(&normalized) {
        0xFFF8_F1DE
    } else {
        rgb.argb() & 0xFF00_0000 | 0x0018_160F
    }
}

pub unsafe fn message_box(hwnd: Option<HWND>, text: &str, title: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let text_w = to_wide(text);
    let title_w = to_wide(title);
    MessageBoxW(hwnd, pcwstr(&text_w), pcwstr(&title_w), style)
}

pub unsafe fn show_error(hwnd: Option<HWND>, title: &str, message: &str) {
    let _ = message_box(hwnd, message, title, MB_OK | windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR);
}

pub unsafe fn confirm_delete(hwnd: HWND) -> bool {
    let result = message_box(
        Some(hwnd),
        "This can’t be undone. The note will be removed from your saved notes for good.",
        "Delete this note?",
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
    );
    result == IDYES
}

// ---------------------------------------------------------------------------
// Start with Windows (HKCU\...\Run)
// ---------------------------------------------------------------------------

#[cfg(windows)]
const AUTOSTART_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const AUTOSTART_NAME: &str = "LW Notes";

pub fn autostart_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(AUTOSTART_KEY)
        .and_then(|key| key.get_value::<String, _>(AUTOSTART_NAME))
        .is_ok()
}

pub fn set_autostart(enable: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(AUTOSTART_KEY)
        .map_err(|err| format!("Couldn't open the Windows startup list: {err}"))?;
    if enable {
        let exe = std::env::current_exe()
            .map_err(|err| format!("Couldn't find the LW Notes executable: {err}"))?;
        let command = format!("\"{}\"", exe.display());
        key.set_value(AUTOSTART_NAME, &command)
            .map_err(|err| format!("Couldn't add LW Notes to the Windows startup list: {err}"))?;
    } else if key.get_value::<String, _>(AUTOSTART_NAME).is_ok() {
        key.delete_value(AUTOSTART_NAME)
            .map_err(|err| format!("Couldn't remove LW Notes from the Windows startup list: {err}"))?;
    }
    Ok(())
}
