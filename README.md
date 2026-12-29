# LW Notes

A tiny, native sticky notes app for Windows written in **Rust** with **Win32 + GDI+** — no Tauri, no WebView2, no Electron, no browser engine. It is a single ~0.33 MB executable.

| Note | Right-click menu | Settings window |
| --- | --- | --- |
| <img src="docs/note.png" width="230" alt="Native LW sticky note" /> | <img src="docs/menu.png" width="230" alt="LW Notes four-item right-click menu" /> | <img src="docs/settings.png" width="230" alt="LW Notes native Settings window" /> |

## Features

- **Native sticky-note windows** — flat golden yellow `#FBC02D` by default, black `+`, `−`, `×`, borderless and square. Dragging, resizing, hover effects, and shadows are drawn/handled directly in Rust + Win32 (no white OS frame).
- **Shows in the Windows taskbar** — each note has `WS_EX_APPWINDOW`, its own taskbar button, and the LW Notes icon. Clicking a taskbar button restores/minimizes its note like a normal window.
- **New notes with `+`** — opens another cascading note. `−` minimizes. `×` closes the note window but keeps the note saved. Closing the window through the taskbar or Alt+F4 does the same.
- **Right-click menu (exactly four actions)**
  1. **Save as .lw file** (`Ctrl+S`)
  2. **Settings** — opens a separate native Settings window
  3. **Duplicate note**
  4. **Delete note** — asks for confirmation
- **Native Settings window** (separate top-level window, resizable, own taskbar button):
  - HSV **color wheel** with no drop shadow. Click or drag inside the disc to pick hue + saturation; arrow keys work too.
  - **Brightness** slider (black → full-brightness hue).
  - **Hex color code** field: type `#RGB`, `RGB`, `#RRGGBB`, or `RRGGBB`. Valid 3/6-digit values preview immediately; six digits apply as you finish typing. Invalid text shows a red border and reverts on Enter/blur/Escape.
  - **Font** picker with nine typefaces, each tile previewed in its own font, plus `A−`/`A+` text size (12–32 px).
  - **Defaults**: *Use as default for new notes* for both color and font. Changing defaults affects new notes only; the current note keeps its style.
  - **Live preview card** with the exact text:

    > **Zeax Info!**
    > Zeax, ORG better known as Zeax formerly known as DekaStudios is a small software studio started in May 2025 known for Lagu Music Player, Zeit and Pictus v2

    The preview follows the current color, font, and size and auto-fits the text so all of it stays visible. Changes recolor/re-font the open note instantly.
- **Always saved** — text, position, size, color, font, and defaults autosave to `%APPDATA%\com.lwnotes.desktop\notes.json` (same compatible format as earlier builds). Atomic write via a temporary file.
- **Reopens everything** — on launch every saved note reopens with its position, size, text, and style, including notes that were closed with `×` in the previous session. Closing all notes keeps LW Notes alive in the tray; launch LW Notes again (single-instance) or click the tray icon to show them all.
- **Tray icon** — left click: show all notes; right click: Show all notes, New note, Open .lw file…, Start with Windows, Quit LW Notes.
- **`.lw` files** — export a note as `.lw` JSON, reopen it from the tray, by launching LW Notes with the file as an argument, or by double-clicking a `.lw` file after installing (file association registered by the installer).
- **Delete behavior** — deleting a note also closes its Settings window; deleting the last note opens a fresh blank one with your default color/font so the app is never left empty.
- **Keyboard shortcuts** — `Ctrl+N` new note, `Ctrl+S` save as `.lw`.

## Memory

Measured on this machine (release build, Windows 11, with one note open and again with the Settings window open):

| State | Working set – private (Task Manager "Memory") | Private bytes (commit) | Total working set (incl. shared system DLLs) |
| --- | --- | --- | --- |
| One note open | **~1.8 MB** | **~3.0 MB** | ~15 MB |
| One note + Settings window | **~2.9 MB** | **~4.5 MB** | ~23 MB |

The previous Tauri/WebView2 build needed ~100–130 MB private memory and spawned several `msedgewebview2.exe` processes. Now there is only `lw-notes.exe`: 6 threads, no helper processes. The executable is ~0.33 MB; the installer is ~0.26 MB.

## Build from source

Requirements: Rust stable with the MSVC toolchain on Windows, and NSIS 3.x only if you want to rebuild the installer.

```powershell
cargo build --release
# -> target\release\lw-notes.exe
```

Installer:

```powershell
# from the installer folder; requires makensis (NSIS 3.x) on PATH
cd installer
.\build.ps1
# -> ..\dist\LW Notes Setup 0.2.0.exe
```

`installer\build.ps1` runs `cargo build --release` and then compiles `installer\LWNotes.nsi` with `makensis`. The script also looks for the NSIS binary bundled by Tauri tooling (`%LOCALAPPDATA%\tauri\NSIS-3.13\makensis.exe`) or a standard NSIS install.

Prebuilt output included in this repository:

- `dist\LW Notes Setup 0.2.0.exe` — per-user installer (~0.26 MB), installs to `%LOCALAPPDATA%\Programs\LW Notes`, creates Start Menu/optional desktop shortcuts, registers `.lw` file association and an Add/Remove Programs entry, ships an uninstaller.
- `target\release\lw-notes.exe` — standalone executable, built locally (not tracked in git).

To regenerate icons: `python scripts\make_icons.py` (requires Pillow).

## Notes on behavior

- **Data location:** `%APPDATA%\com.lwnotes.desktop\notes.json`. If the file is unreadable it is backed up as `notes.corrupt-<timestamp>.json` instead of being overwritten.
- **Portable/testing override:** set `LW_NOTES_DATA_DIR` to a folder to use `<folder>\notes.json` instead of `%APPDATA%`.
- **Start with Windows:** tray menu toggle; adds/removes `LW Notes` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` pointing at the current executable. The uninstaller removes it too.
- **Single instance:** launching `lw-notes.exe` while it is already running sends Show all notes (and any `.lw` argument) to the running instance via a local mutex + hidden tray-host window, then exits.
- **Taskbar close vs. Quit:** the taskbar/Alt+F4 close path hides the note (same as `×`); **Quit LW Notes** in the tray menu is the real quit and flushes notes first.
- **Settings window:** per note, reopened with its previous default size 440 × 690 (minimum 400 × 600), draggable by its header and resizable from its edges. It has no native OS title bar or frame; the clean rounded look comes from the custom GDI+ drawing.
- **`.lw` format:** unchanged from before — pretty JSON with `format: "lw-note"`, `version: 1`, `exportedAt`, and a `note` object. Import creates a new note ID and cascade position; content, color, font, font size, and size are kept. Files over 4 MB or with an unknown version are rejected.

## Project layout

```text
LWNotes/
├─ Cargo.toml / Cargo.lock / build.rs
├─ assets/
│  ├─ app.manifest          # comctl32 v6 + PerMonitorV2 DPI awareness
│  ├─ icon.ico / icon.png   # app + installer icon
│  └─ tray.ico / tray.png   # bold tray / small icon
├─ src/
│  ├─ main.rs               # entry point
│  ├─ app.rs                # app state, tray host, single-instance, startup, quit
│  ├─ model.rs              # notes/settings JSON model, hex/HSV math, .lw files
│  ├─ gfx.rs                # GDI+ helpers + software HSV wheel bitmap
│  ├─ note_window.rs        # native note window: edit control, header, resize/drag, menu
│  ├─ settings_window.rs    # native Settings window: layout, wheel/slider/hex/font/preview
│  └─ winutil.rs            # Win32 helpers: DPI, monitors, dialogs, autostart
├─ installer/
│  ├─ LWNotes.nsi           # NSIS installer / uninstaller
│  └─ build.ps1
├─ dist/
│  └─ LW Notes Setup 0.2.0.exe
├─ docs/                    # screenshots used above
├─ scripts/make_icons.py
├─ LICENSE                  # MIT
└─ README.md
```

## Tech notes

- **UI:** raw `windows` crate bindings (Win32 + GDI+), double-buffered painting on a memory bitmap, anti-aliased GDI+ shapes/text, native multiline `EDIT` control for note text (real caret, selection, clipboard, IME, undo, wheel scrolling). No frontend runtime, no HTML/CSS/JS, no WebView2.
- **Dependencies:** `windows`, `serde`, `serde_json`, `rfd` (native file dialogs), `winreg`; `tauri-winres` at build time only for the icon/version/manifest resource (not Tauri runtime).
- **Note text colors:** the editor gets its background/text color through `WM_CTLCOLOREDIT`; dark colors automatically use light ink.
- **GDI+ resources:** fonts/wheel bitmap/brushes are recreated when style or size changes and released with the window; editing/dragging stays on the UI thread.
- **Window management:** all note and settings windows use `WS_POPUP` with custom hit-testing, moving, sizing, and taskbar presence (`WS_EX_APPWINDOW`).

## License

MIT — see [LICENSE](LICENSE).
