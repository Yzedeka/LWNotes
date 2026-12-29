//! Data model, color math, and persistence for LW Notes.
//!
//! The on-disk format is compatible with earlier LW Notes builds, so existing
//! `notes.json` files and `.lw` exports keep working.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const STORE_VERSION: u32 = 1;
pub const LW_FORMAT: &str = "lw-note";
pub const LW_VERSION: u32 = 1;
pub const MAX_LW_FILE_BYTES: u64 = 4 * 1024 * 1024;

pub const DEFAULT_COLOR: &str = "#FBC02D";
pub const DEFAULT_FONT: &str = "Segoe UI";
pub const DEFAULT_FONT_SIZE: f64 = 18.0;

pub const DEFAULT_NOTE_SIZE: i32 = 340;
pub const MIN_NOTE_SIZE: i32 = 240;
pub const MAX_NOTE_SIZE: i32 = 1600;
pub const CASCADE_OFFSET: i32 = 28;
pub const MIN_FONT_SIZE: i32 = 12;
pub const MAX_FONT_SIZE: i32 = 32;

pub const SETTINGS_DEFAULT_WIDTH: i32 = 440;
pub const SETTINGS_DEFAULT_HEIGHT: i32 = 690;
pub const SETTINGS_MIN_WIDTH: i32 = 400;
pub const SETTINGS_MIN_HEIGHT: i32 = 600;

#[derive(Clone, Copy, Debug)]
pub struct FontDef {
    pub name: &'static str,
    pub label: &'static str,
}

/// Keep in sync with the font validation below.
pub const FONTS: [FontDef; 9] = [
    FontDef { name: "Segoe UI", label: "Segoe UI" },
    FontDef { name: "Arial", label: "Arial" },
    FontDef { name: "Verdana", label: "Verdana" },
    FontDef { name: "Georgia", label: "Georgia" },
    FontDef { name: "Cambria", label: "Cambria" },
    FontDef { name: "Trebuchet MS", label: "Trebuchet" },
    FontDef { name: "Comic Sans MS", label: "Comic Sans" },
    FontDef { name: "Courier New", label: "Courier" },
    FontDef { name: "Consolas", label: "Consolas" },
];

pub fn font_label(name: &str) -> &'static str {
    FONTS
        .iter()
        .find(|font| font.name.eq_ignore_ascii_case(name))
        .map(|font| font.label)
        .unwrap_or("Segoe UI")
}

pub fn normalize_font(input: &str) -> Option<String> {
    let wanted = input.trim();
    FONTS
        .iter()
        .find(|font| font.name.eq_ignore_ascii_case(wanted))
        .map(|font| font.name.to_string())
}

fn default_color() -> String {
    DEFAULT_COLOR.to_string()
}

fn default_font() -> String {
    DEFAULT_FONT.to_string()
}

fn default_font_size() -> f64 {
    DEFAULT_FONT_SIZE
}

fn default_width() -> f64 {
    DEFAULT_NOTE_SIZE as f64
}

fn default_height() -> f64 {
    DEFAULT_NOTE_SIZE as f64
}

fn default_version() -> u32 {
    STORE_VERSION
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

static ID_COUNTER: AtomicU32 = AtomicU32::new(0);

pub fn new_id() -> String {
    let count = ID_COUNTER.fetch_add(1, Ordering::Relaxed) as u64;
    format!(
        "{:012x}{:06x}{:04x}",
        now_ms() & 0xFFFF_FFFF_FFFF,
        std::process::id() & 0xFFFF,
        count & 0xFFFF
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub content: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_font")]
    pub font: String,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default = "default_width")]
    pub width: f64,
    #[serde(default = "default_height")]
    pub height: f64,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_color")]
    pub default_color: String,
    #[serde(default = "default_font")]
    pub default_font: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_color: default_color(),
            default_font: default_font(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            version: STORE_VERSION,
            settings: Settings::default(),
            notes: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LwDocument {
    pub format: String,
    pub version: u32,
    pub exported_at: u64,
    pub note: Note,
}

// ---------------------------------------------------------------------------
// Color helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Hsv {
    /// 0..360
    pub h: f32,
    /// 0..1
    pub s: f32,
    /// 0..1
    pub v: f32,
}

impl Rgb {
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// GDI COLORREF (0x00BBGGRR).
    pub fn colorref(self) -> u32 {
        (self.r as u32) | ((self.g as u32) << 8) | ((self.b as u32) << 16)
    }

    /// GDI+ ARGB (0xAARRGGBB).
    pub fn argb(self) -> u32 {
        0xFF00_0000 | ((self.r as u32) << 16) | ((self.g as u32) << 8) | self.b as u32
    }
}

/// Accepts #RGB, RGB, #RRGGBB and RRGGBB; returns #RRGGBB uppercase.
pub fn normalize_hex(value: &str) -> Option<String> {
    let raw = value.trim().trim_start_matches('#');
    let hex = if raw.len() == 3 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        raw.chars()
            .flat_map(|c| [c.to_ascii_uppercase(), c.to_ascii_uppercase()])
            .collect::<String>()
    } else if raw.len() == 6 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        raw.to_ascii_uppercase()
    } else {
        return None;
    };
    Some(format!("#{hex}"))
}

pub fn hex_to_rgb(hex: &str) -> Option<Rgb> {
    let n = normalize_hex(hex)?;
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&n[range], 16).ok();
    Some(Rgb {
        r: channel(1..3)?,
        g: channel(3..5)?,
        b: channel(5..7)?,
    })
}

pub fn rgb_to_hex(r: f32, g: f32, b: f32) -> String {
    let c = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    format!("#{:02X}{:02X}{:02X}", c(r), c(g), c(b))
}

pub fn rgb_to_hsv(rgb: Rgb) -> Hsv {
    let r = rgb.r as f32 / 255.0;
    let g = rgb.g as f32 / 255.0;
    let b = rgb.b as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let mut h = 0.0;
    if delta > 0.0 {
        if max == r {
            h = ((g - b) / delta) % 6.0;
        } else if max == g {
            h = (b - r) / delta + 2.0;
        } else {
            h = (r - g) / delta + 4.0;
        }
        h *= 60.0;
        if h < 0.0 {
            h += 360.0;
        }
    }
    Hsv {
        h,
        s: if max == 0.0 { 0.0 } else { delta / max },
        v: max,
    }
}

pub fn hsv_to_rgb(hsv: Hsv) -> Rgb {
    let h = ((hsv.h % 360.0) + 360.0) % 360.0;
    let s = hsv.s.clamp(0.0, 1.0);
    let v = hsv.v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;

    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    Rgb {
        r: (((r + m) * 255.0).round().clamp(0.0, 255.0)) as u8,
        g: (((g + m) * 255.0).round().clamp(0.0, 255.0)) as u8,
        b: (((b + m) * 255.0).round().clamp(0.0, 255.0)) as u8,
    }
}

pub fn hex_to_hsv(hex: &str) -> Option<Hsv> {
    hex_to_rgb(hex).map(rgb_to_hsv)
}

pub fn hsv_to_hex(hsv: Hsv) -> String {
    hsv_to_rgb(hsv).to_hex()
}

pub fn is_dark(hex: &str) -> bool {
    let Some(rgb) = hex_to_rgb(hex) else {
        return false;
    };
    let linear = |channel: u8| {
        let c = channel as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance =
        0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b);
    luminance < 0.3
}

// ---------------------------------------------------------------------------
// Store helpers
// ---------------------------------------------------------------------------

pub fn normalize_font_size(size: f64) -> f64 {
    if !size.is_finite() {
        return DEFAULT_FONT_SIZE;
    }
    size.round().clamp(MIN_FONT_SIZE as f64, MAX_FONT_SIZE as f64)
}

fn valid_note_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn sanitize_store(store: &mut Store) {
    store.version = STORE_VERSION;
    store.settings.default_color =
        normalize_hex(&store.settings.default_color).unwrap_or_else(default_color);
    store.settings.default_font =
        normalize_font(&store.settings.default_font).unwrap_or_else(default_font);

    let settings = store.settings.clone();
    let mut seen = std::collections::HashSet::new();
    for note in &mut store.notes {
        if !valid_note_id(&note.id) || !seen.insert(note.id.clone()) {
            note.id = new_id();
            seen.insert(note.id.clone());
        }
        note.color = normalize_hex(&note.color).unwrap_or_else(|| settings.default_color.clone());
        note.font = normalize_font(&note.font).unwrap_or_else(|| settings.default_font.clone());
        note.font_size = normalize_font_size(note.font_size);
        note.width = if note.width.is_finite() {
            note.width.clamp(MIN_NOTE_SIZE as f64, MAX_NOTE_SIZE as f64)
        } else {
            DEFAULT_NOTE_SIZE as f64
        };
        note.height = if note.height.is_finite() {
            note.height.clamp(MIN_NOTE_SIZE as f64, MAX_NOTE_SIZE as f64)
        } else {
            DEFAULT_NOTE_SIZE as f64
        };
        if note.x.map(|v| !v.is_finite()).unwrap_or(false) {
            note.x = None;
        }
        if note.y.map(|v| !v.is_finite()).unwrap_or(false) {
            note.y = None;
        }
        if note.created_at == 0 {
            note.created_at = now_ms();
        }
        if note.updated_at == 0 {
            note.updated_at = note.created_at;
        }
    }
}

pub fn make_note(
    content: String,
    color: String,
    font: String,
    font_size: f64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Note {
    let now = now_ms();
    Note {
        id: new_id(),
        content,
        color,
        font,
        font_size: normalize_font_size(font_size),
        x: Some(x as f64),
        y: Some(y as f64),
        width: width as f64,
        height: height as f64,
        created_at: now,
        updated_at: now,
    }
}

pub fn blank_note(settings: &Settings, x: i32, y: i32, width: i32, height: i32) -> Note {
    make_note(
        String::new(),
        settings.default_color.clone(),
        settings.default_font.clone(),
        DEFAULT_FONT_SIZE,
        x,
        y,
        width,
        height,
    )
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

pub fn store_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("LW_NOTES_DATA_DIR") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("notes.json");
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("com.lwnotes.desktop").join("notes.json")
}

pub fn load_store() -> Store {
    let path = store_path();
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Store>(&text) {
            Ok(mut store) => {
                sanitize_store(&mut store);
                store
            }
            Err(err) => {
                eprintln!("LW Notes: notes.json could not be read ({err}); starting fresh.");
                let backup = path.with_file_name(format!("notes.corrupt-{}.json", now_ms()));
                let _ = fs::rename(&path, backup);
                Store::default()
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Store::default(),
        Err(err) => {
            eprintln!("LW Notes: could not open notes.json ({err}); starting fresh.");
            Store::default()
        }
    }
}

/// Writes the store atomically (temp file + rename, replacing the old file).
pub fn save_store(store: &Store) -> Result<(), String> {
    let path = store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Could not create the app data folder: {err}"))?;
    }
    let data = serde_json::to_vec_pretty(store)
        .map_err(|err| format!("Could not prepare notes.json: {err}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &data).map_err(|err| format!("Could not write notes.json: {err}"))?;
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&path);
        fs::rename(&tmp, &path).map_err(|err| format!("Could not replace notes.json: {err}"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// .lw files
// ---------------------------------------------------------------------------

fn sanitize_file_stem(note: &Note) -> String {
    let line = note
        .content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("Sticky Note");
    let cleaned: String = line
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .take(40)
        .collect();
    let mut base = cleaned.trim().trim_matches('.').trim().to_string();
    if base.is_empty() {
        base = "Sticky Note".to_string();
    }
    let upper = base.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit());
    if reserved {
        base = format!("Note {base}");
    }
    base
}

pub fn export_lw(note: &Note) -> Result<Option<PathBuf>, String> {
    let suggested = format!("{}.lw", sanitize_file_stem(note));
    let Some(mut path) = rfd::FileDialog::new()
        .set_title("Save note as .lw")
        .add_filter("LW Note", &["lw"])
        .set_file_name(&suggested)
        .save_file()
    else {
        return Ok(None);
    };

    let has_lw = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("lw"))
        .unwrap_or(false);
    if !has_lw {
        path.set_extension("lw");
    }

    let document = LwDocument {
        format: LW_FORMAT.to_string(),
        version: LW_VERSION,
        exported_at: now_ms(),
        note: note.clone(),
    };
    let json = serde_json::to_string_pretty(&document)
        .map_err(|err| format!("Could not prepare the .lw file: {err}"))?;
    fs::write(&path, json).map_err(|err| format!("Could not write the .lw file: {err}"))?;
    Ok(Some(path))
}

pub fn read_lw(path: &Path) -> Result<Note, String> {
    let metadata = fs::metadata(path).map_err(|err| format!("Couldn't read the file: {err}"))?;
    if metadata.len() > MAX_LW_FILE_BYTES {
        return Err("That .lw file is larger than 4 MB.".to_string());
    }
    let text = fs::read_to_string(path).map_err(|err| format!("Couldn't read the file: {err}"))?;
    let document: LwDocument = serde_json::from_str(&text)
        .map_err(|_| "That file isn't a valid LW Note file.".to_string())?;
    if document.format != LW_FORMAT {
        return Err("That file isn't an LW Note file.".to_string());
    }
    if document.version == 0 || document.version > LW_VERSION {
        return Err("That .lw file was made by a newer version of LW Notes.".to_string());
    }
    Ok(document.note)
}

pub fn lw_path_from_args(args: &[String], cwd: Option<&str>) -> Option<PathBuf> {
    for arg in args.iter().skip(1) {
        let trimmed = arg.trim().trim_matches('"');
        if trimmed.is_empty() || trimmed.starts_with('-') {
            continue;
        }
        let raw = PathBuf::from(trimmed);
        let candidate = if raw.is_relative() {
            match cwd {
                Some(dir) if !dir.is_empty() => Path::new(dir).join(raw),
                _ => raw,
            }
        } else {
            raw
        };
        let is_lw = candidate
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("lw"))
            .unwrap_or(false);
        if is_lw && candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
