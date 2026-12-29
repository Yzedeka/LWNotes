//! Application state, tray icon, single-instance handling and startup.

use crate::gfx::GdiplusGuard;
use crate::model::*;
use crate::note_window::{self, NoteWin};
use crate::settings_window::{self, SettingsWin};
use crate::winutil::*;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    NOTIFY_ICON_DATA_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_SHOW_ALL: u32 = WM_APP + 20;
const TIMER_SAVE: usize = 1;
const TRAY_ID: u32 = 1;

pub const TRAY_HOST_CLASS: &str = "LWNotesTrayHost";
const NOTE_CLASS: &str = "LWNotesNote";
const SETTINGS_CLASS: &str = "LWNotesSettings";

const MENU_SHOW_ALL: usize = 9001;
const MENU_NEW_NOTE: usize = 9002;
const MENU_OPEN_LW: usize = 9003;
const MENU_AUTOSTART: usize = 9005;
const MENU_QUIT: usize = 9006;

static APP_PTR: OnceLock<usize> = OnceLock::new();

pub fn app() -> &'static mut App {
    let ptr = APP_PTR.get().copied().unwrap_or(0) as *mut App;
    unsafe { &mut *ptr }
}

pub struct App {
    pub store: Store,
    pub hinstance: HINSTANCE,
    pub host: HWND,
    pub icon_big: HICON,
    pub icon_small: HICON,
    pub tray_icon: HICON,
    pub tray_added: bool,
    pub host_class: u16,
    pub note_class: u16,
    pub settings_class: u16,
    pub note_windows: Vec<NoteWin>,
    pub settings_windows: Vec<SettingsWin>,
    pub quitting: bool,
    pub save_timer_active: bool,
    pub gdiplus: GdiplusGuard,
}

impl App {
    fn new(hinstance: HINSTANCE) -> Self {
        Self {
            store: Store::default(),
            hinstance,
            host: HWND(null_mut()),
            icon_big: HICON(null_mut()),
            icon_small: HICON(null_mut()),
            tray_icon: HICON(null_mut()),
            tray_added: false,
            host_class: 0,
            note_class: 0,
            settings_class: 0,
            note_windows: Vec::new(),
            settings_windows: Vec::new(),
            quitting: false,
            save_timer_active: false,
            gdiplus: GdiplusGuard::new(),
        }
    }

    pub fn note(&self, id: &str) -> Option<&Note> {
        self.store.notes.iter().find(|note| note.id == id)
    }

    pub fn note_mut(&mut self, id: &str) -> Option<&mut Note> {
        self.store.notes.iter_mut().find(|note| note.id == id)
    }

    pub fn note_index(&self, id: &str) -> Option<usize> {
        self.store.notes.iter().position(|note| note.id == id)
    }

    pub fn note_window(&self, id: &str) -> Option<&NoteWin> {
        self.note_windows.iter().find(|win| win.note_id == id)
    }

    pub fn note_window_mut(&mut self, id: &str) -> Option<&mut NoteWin> {
        self.note_windows.iter_mut().find(|win| win.note_id == id)
    }

    pub fn settings_window(&self, id: &str) -> Option<&SettingsWin> {
        self.settings_windows.iter().find(|win| win.note_id == id)
    }

    pub fn settings_window_mut(&mut self, id: &str) -> Option<&mut SettingsWin> {
        self.settings_windows.iter_mut().find(|win| win.note_id == id)
    }

    pub fn mark_dirty(&mut self) {
        if self.quitting {
            return;
        }
        unsafe {
            if self.host.0.is_null() {
                return;
            }
            SetTimer(Some(self.host), TIMER_SAVE, 250, None);
            self.save_timer_active = true;
        }
    }

    pub fn save_now(&mut self) {
        unsafe {
            if self.save_timer_active && !self.host.0.is_null() {
                let _ = KillTimer(Some(self.host), TIMER_SAVE);
            }
        }
        self.save_timer_active = false;
        if let Err(err) = save_store(&self.store) {
            eprintln!("LW Notes: {err}");
        }
    }

    pub fn apply_note_style(&mut self, note_id: &str) {
        let Some(note) = self.note(note_id).cloned() else {
            return;
        };
        note_window::apply_style(&note);
        settings_window::invalidate_for_note(note_id);
    }

    /// Creates a blank note, saves it, shows its window and focuses the editor.
    pub fn create_note(&mut self) -> Option<String> {
        let scale = system_scale();
        let default_size = (DEFAULT_NOTE_SIZE as f32 * scale).round() as i32;
        let offset = (CASCADE_OFFSET as f32 * scale).round() as i32;
        let prev = self.store.notes.last().cloned();
        let base_x = prev.as_ref().and_then(|p| p.x).map(|x| x as i32 + offset);
        let base_y = prev.as_ref().and_then(|p| p.y).map(|y| y as i32 + offset);
        let (x, y, w, h) = fit_rect(base_x, base_y, default_size, default_size, 240, 240);
        let note = blank_note(&self.store.settings, x, y, w, h);
        let id = note.id.clone();
        self.store.notes.push(note);
        self.save_now();
        if let Err(err) = note_window::open_note_window(&id, true) {
            eprintln!("LW Notes: {err}");
        }
        Some(id)
    }

    pub fn duplicate_note(&mut self, note_id: &str) -> Option<String> {
        let scale = system_scale();
        let offset = (CASCADE_OFFSET as f32 * scale).round() as i32;
        let source = self.note(note_id)?.clone();
        let base_x = source.x.map(|x| x as i32 + offset);
        let base_y = source.y.map(|y| y as i32 + offset);
        let (x, y, w, h) = fit_rect(
            base_x,
            base_y,
            source.width.round() as i32,
            source.height.round() as i32,
            240,
            240,
        );
        let duplicate = make_note(
            source.content,
            source.color,
            source.font,
            source.font_size,
            x,
            y,
            w,
            h,
        );
        let id = duplicate.id.clone();
        self.store.notes.push(duplicate);
        self.save_now();
        if let Err(err) = note_window::open_note_window(&id, true) {
            eprintln!("LW Notes: {err}");
        }
        Some(id)
    }

    pub fn delete_note(&mut self, note_id: &str) -> bool {
        let before = self.store.notes.len();
        self.store.notes.retain(|note| note.id != note_id);
        if self.store.notes.len() == before {
            return false;
        }

        let mut replacement: Option<String> = None;
        if self.store.notes.is_empty() {
            let scale = system_scale();
            let size = (DEFAULT_NOTE_SIZE as f32 * scale).round() as i32;
            let (x, y) = center_on_primary(size, size);
            let fresh = blank_note(&self.store.settings, x, y, size, size);
            let id = fresh.id.clone();
            self.store.notes.push(fresh);
            replacement = Some(id);
        }

        self.save_now();

        if let Some(new_id) = &replacement {
            if let Err(err) = note_window::open_note_window(new_id, true) {
                eprintln!("LW Notes: {err}");
            }
        }
        note_window::destroy_note_window(note_id);
        settings_window::destroy_settings_window(note_id);
        true
    }

    pub fn show_all_notes(&mut self) {
        if self.store.notes.is_empty() {
            self.create_note();
            return;
        }
        let ids: Vec<String> = self.store.notes.iter().map(|note| note.id.clone()).collect();
        let mut last: Option<HWND> = None;
        for id in &ids {
            if let Some(win) = self.note_window(id) {
                let hwnd = win.hwnd;
                unsafe {
                    ShowWindow(hwnd, SW_SHOW);
                    if IsIconic(hwnd).as_bool() {
                        ShowWindow(hwnd, SW_RESTORE);
                    }
                }
                last = Some(hwnd);
            } else if let Err(err) = note_window::open_note_window(id, false) {
                eprintln!("LW Notes: {err}");
            } else if let Some(win) = self.note_window(id) {
                last = Some(win.hwnd);
            }
        }
        if let Some(hwnd) = last {
            bring_window_to_front(hwnd);
        }
    }

    pub fn import_lw(&mut self, path: &std::path::Path) -> Result<String, String> {
        let imported = read_lw(path)?;
        let scale = system_scale();
        let default_size = (DEFAULT_NOTE_SIZE as f32 * scale).round() as i32;
        let offset = (CASCADE_OFFSET as f32 * scale).round() as i32;
        let prev = self.store.notes.last().cloned();
        let base_x = prev.as_ref().and_then(|p| p.x).map(|x| x as i32 + offset);
        let base_y = prev.as_ref().and_then(|p| p.y).map(|y| y as i32 + offset);
        let (x, y, w, h) = fit_rect(
            base_x,
            base_y,
            imported.width.round() as i32,
            imported.height.round() as i32,
            240,
            240,
        );
        let _ = default_size;
        let color = normalize_hex(&imported.color).unwrap_or_else(|| self.store.settings.default_color.clone());
        let font = normalize_font(&imported.font).unwrap_or_else(|| self.store.settings.default_font.clone());
        let note = make_note(imported.content, color, font, imported.font_size, x, y, w, h);
        let id = note.id.clone();
        self.store.notes.push(note);
        self.save_now();
        note_window::open_note_window(&id, true)?;
        Ok(id)
    }

    fn add_tray_icon(&mut self) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.host;
            nid.uID = TRAY_ID;
            nid.uFlags = NOTIFY_ICON_DATA_FLAGS(NIF_MESSAGE.0 | NIF_ICON.0 | NIF_TIP.0);
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = self.tray_icon;
            let tip: Vec<u16> = "LW Notes — click to show all notes"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let count = tip.len().min(nid.szTip.len());
            nid.szTip[..count].copy_from_slice(&tip[..count]);
            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                self.tray_added = true;
            }
        }
    }

    fn remove_tray_icon(&mut self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.host;
            nid.uID = TRAY_ID;
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.tray_added = false;
    }

    pub fn quit(&mut self) {
        if self.quitting {
            return;
        }
        self.quitting = true;
        self.save_now();
        self.remove_tray_icon();
        settings_window::destroy_all_settings();
        note_window::destroy_all_notes();
        if !self.host.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.host);
            }
        }
        unsafe {
            PostQuitMessage(0);
        }
    }
}

pub fn bring_window_to_front(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = BringWindowToTop(hwnd);
        if let Some(win) = app().note_windows.iter().find(|win| win.hwnd == hwnd) {
            let _ = SetFocus(Some(win.edit));
        }
    }
}

// ---------------------------------------------------------------------------
// Tray host window
// ---------------------------------------------------------------------------

#[repr(C)]
struct CopyData {
    dw_data: usize,
    cb_data: u32,
    lp_data: *const c_void,
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match wparam.0 as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => app().show_all_notes(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_tray_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_SHOW_ALL => {
            app().show_all_notes();
            LRESULT(0)
        }
        WM_COPYDATA => {
            let cds = &*(lparam.0 as *const CopyData);
            if cds.dw_data == 0x4C57 && cds.cb_data > 0 && !cds.lp_data.is_null() {
                let len = cds.cb_data as usize / 2;
                let slice = std::slice::from_raw_parts(cds.lp_data as *const u16, len);
                let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
                let path = String::from_utf16_lossy(&slice[..end]);
                let _ = app().import_lw(std::path::Path::new(&path));
            }
            LRESULT(1)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SAVE {
                let a = app();
                unsafe {
                    let _ = KillTimer(Some(a.host), TIMER_SAVE);
                }
                a.save_timer_active = false;
                a.save_now();
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            app().save_now();
            LRESULT(1)
        }
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                let a = app();
                a.quitting = true;
                a.save_now();
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // The hidden tray host stays alive until Quit is chosen.
            if app().quitting {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let add = |text: &str, id: usize, flags: MENU_ITEM_FLAGS| {
        let wide = to_wide(text);
        let _ = AppendMenuW(menu, flags, id, pcwstr(&wide));
    };

    add("Show all notes", MENU_SHOW_ALL, MF_STRING);
    add("New note", MENU_NEW_NOTE, MF_STRING);
    add("Open .lw file…", MENU_OPEN_LW, MF_STRING);
    {
        let wide = to_wide("");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, pcwstr(&wide));
    }
    let auto_flags = if autostart_enabled() {
        MF_STRING | MF_CHECKED
    } else {
        MF_STRING | MF_UNCHECKED
    };
    add("Start with Windows", MENU_AUTOSTART, auto_flags);
    {
        let wide = to_wide("");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, pcwstr(&wide));
    }
    add("Quit LW Notes", MENU_QUIT, MF_STRING);

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenuEx(
        menu,
        (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0,
        pt.x,
        pt.y,
        hwnd,
        None,
    )
    .0 as usize;
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);

    match cmd {
        MENU_SHOW_ALL => app().show_all_notes(),
        MENU_NEW_NOTE => {
            app().create_note();
        }
        MENU_OPEN_LW => {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Open LW Note")
                .add_filter("LW Note", &["lw"])
                .pick_file()
            {
                if let Err(err) = app().import_lw(&path) {
                    show_error(Some(hwnd), "Couldn't open that .lw file", &format!("{}\n\n{err}", path.display()));
                }
            }
        }
        MENU_AUTOSTART => {
            let enable = !autostart_enabled();
            if let Err(err) = set_autostart(enable) {
                show_error(Some(hwnd), "Couldn't change the startup setting", &err);
            }
        }
        MENU_QUIT => app().quit(),
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Startup and message loop
// ---------------------------------------------------------------------------

unsafe fn register_class(
    class_name: &str,
    wndproc: WNDPROC,
    hinstance: HINSTANCE,
    cursor: HCURSOR,
    icon: HICON,
    icon_small: HICON,
) -> u16 {
    let name = to_wide(class_name);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: wndproc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon,
        hCursor: cursor,
        hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(null_mut()),
        lpszMenuName: PCWSTR(null_mut()),
        lpszClassName: pcwstr(&name),
        hIconSm: icon_small,
    };
    RegisterClassExW(&wc)
}

fn send_show_all_to_existing(lw_path: Option<&PathBuf>) -> bool {
    let class_w = to_wide(TRAY_HOST_CLASS);
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut host = HWND(null_mut());
        for _ in 0..30 {
            if let Ok(found) = FindWindowW(pcwstr(&class_w), None) {
                if !found.0.is_null() {
                    host = found;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        if host.0.is_null() {
            return false;
        }
        if let Some(path) = lw_path {
            let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            let cds = CopyData {
                dw_data: 0x4C57,
                cb_data: (wide.len() * 2) as u32,
                lp_data: wide.as_ptr() as *const c_void,
            };
            let _ = SendMessageW(
                host,
                WM_COPYDATA,
                None,
                Some(LPARAM(&cds as *const CopyData as isize)),
            );
        }
        let _ = PostMessageW(Some(host), WM_SHOW_ALL, WPARAM(0), LPARAM(0));
        true
    }
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir()
        .ok()
        .map(|dir| dir.to_string_lossy().into_owned());
    let lw_arg = lw_path_from_args(&args, cwd.as_deref());

    if std::env::var_os("LW_NOTES_SINGLE_INSTANCE").is_none() {
        let mutex_name = to_wide("Local\\LWNotesNativeSingleInstance");
        let mutex = unsafe { CreateMutexW(None, false, pcwstr(&mutex_name)) };
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            let _ = send_show_all_to_existing(lw_arg.as_ref());
            return;
        }
        // Keep the mutex handle alive for the lifetime of the process.
        std::mem::forget(mutex);
    }

    let hinstance = unsafe { let module = GetModuleHandleW(None).unwrap_or_default(); HINSTANCE(module.0) };
    let app_box = Box::new(App::new(hinstance));
    let _ = APP_PTR.set(Box::into_raw(app_box) as usize);

    unsafe {
        let icon_big = LoadIconW(Some(hinstance), PCWSTR(1 as *const u16)).unwrap_or_default();
        let icon_small = LoadIconW(Some(hinstance), PCWSTR(2 as *const u16)).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        {
            let a = app();
            a.icon_big = icon_big;
            a.icon_small = icon_small;
            a.tray_icon = icon_small;
        }

        let host_ok = register_class(TRAY_HOST_CLASS, Some(host_proc), hinstance, cursor, HICON(null_mut()), HICON(null_mut()));
        let note_ok = register_class(NOTE_CLASS, Some(note_window::note_proc), hinstance, cursor, icon_big, icon_small);
        let settings_ok = register_class(SETTINGS_CLASS, Some(settings_window::settings_proc), hinstance, cursor, icon_big, icon_small);
        if host_ok == 0 || note_ok == 0 || settings_ok == 0 {
            eprintln!("LW Notes: class registration failed host={host_ok} note={note_ok} settings={settings_ok}");
            return;
        }
        {
            let a = app();
            a.host_class = host_ok;
            a.note_class = note_ok;
            a.settings_class = settings_ok;
        }

        // Hidden tray host window (class atom in the low word, as Win32 expects).
        let host_title = to_wide("LW Notes Host");
        let host = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(host_ok as usize as *const u16),
            pcwstr(&host_title),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(err) => {
                eprintln!("LW Notes: could not create tray host: {err}");
                return;
            }
        };

        {
            let a = app();
            a.host = host;
            a.store = load_store();
            if a.store.notes.is_empty() {
                let scale = system_scale();
                let size = (DEFAULT_NOTE_SIZE as f32 * scale).round() as i32;
                let (x, y) = center_on_primary(size, size);
                let note = blank_note(&a.store.settings, x, y, size, size);
                a.store.notes.push(note);
                a.save_now();
            }
            a.add_tray_icon();
        }

        // Reopen every saved note (including ones closed with X earlier).
        let ids: Vec<String> = app().store.notes.iter().map(|note| note.id.clone()).collect();
        let mut last: Option<HWND> = None;
        for id in &ids {
            if let Err(err) = note_window::open_note_window(id, false) {
                eprintln!("LW Notes: {err}");
            } else if let Some(win) = app().note_window(id) {
                last = Some(win.hwnd);
            }
        }
        if let Some(hwnd) = last {
            bring_window_to_front(hwnd);
        }

        if let Some(path) = &lw_arg {
            if let Err(err) = app().import_lw(path) {
                show_error(Some(host), "Couldn't open that .lw file", &format!("{}\n\n{err}", path.display()));
            }
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
