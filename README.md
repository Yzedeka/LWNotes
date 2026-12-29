<p align="center">
  <img src="logo.png" alt="LW Notes logo" width="160">
</p>

<h1 align="center">LW Notes</h1>

<p align="center">A tiny, native sticky notes app for Windows written in Rust.</p>

<p align="center">
  <a href="https://github.com/Yzedeka/LWNotes/raw/main/dist/LW%20Notes%20Setup%200.2.0.exe">
    <img src="https://img.shields.io/badge/Download-LW%20Notes%20Installer-2ea44f?style=for-the-badge&logo=windows&logoColor=white" alt="Download LW Notes Installer for Windows">
  </a>
  <a href="https://github.com/Yzedeka/LWNotes/archive/refs/heads/main.zip">
    <img src="https://img.shields.io/badge/Download-Source%20Code-4a5568?style=for-the-badge&logo=rust&logoColor=white" alt="Download LW Notes source code">
  </a>
</p>

## Features

- Native Win32 + GDI+ sticky notes in Rust — no Tauri, no WebView2, no browser engine, no helper processes
- Tiny footprint: a single ~0.3 MB executable and ~2 MB private memory with notes open
- Flat golden-yellow notes with black `+`, `−`, `×` icons; drag, resize, and real Windows taskbar buttons
- `+` opens a new cascading note; `−` minimizes; `×` closes the window but keeps the note saved
- Autosaves text, position, size, color, font, and defaults, and reopens every saved note on launch (including closed ones)
- Right-click menu with four actions: **Save as .lw file**, **Settings**, **Duplicate note**, **Delete note**
- Separate resizable **Settings** window: HSV color wheel, hex color code input, brightness slider, nine fonts, text sizes, default color/font, and a live "Zeax Info!" preview
- `.lw` note files: export, import from the tray or command line, and `.lw` file association from the installer
- Tray icon, single-instance relaunch, and optional **Start with Windows**
- Clean native installer with Start Menu/optional desktop shortcuts and an uninstaller

## Download

- **Windows installer:** [LW Notes Setup 0.2.0.exe](https://github.com/Yzedeka/LWNotes/raw/main/dist/LW%20Notes%20Setup%200.2.0.exe)
- **Source code:** [main.zip](https://github.com/Yzedeka/LWNotes/archive/refs/heads/main.zip)
- **Portable executable:** build it with `cargo build --release` (see [Building](#building))

## Shortcuts

| Shortcut | Action |
| --- | --- |
| `+` | Open a new sticky note |
| `−` | Minimize the note |
| `×` / `Alt+F4` | Close the note window (the note stays saved) |
| Right-click | Save as `.lw` file / Settings / Duplicate note / Delete note |
| `Ctrl+N` | Open a new note |
| `Ctrl+S` | Save as a `.lw` file |
| Drag header / edges | Move / resize the note |
| Tray left click | Show all notes |

## Building

Needs Rust stable with the MSVC toolchain on Windows, and NSIS 3.x to compile the installer.

**Windows**

```powershell
cargo build --release
```

This builds `target\release\lw-notes.exe` (about 0.3 MB). To build the executable and compile the installer:

```powershell
.\installer\build.ps1
```

The installer is written to `dist\LW Notes Setup 0.2.0.exe`. It installs per user to `%LOCALAPPDATA%\Programs\LW Notes`, adds Start Menu and optional desktop shortcuts, registers `.lw` files, and includes an uninstaller. Icons can be regenerated with `python scripts\make_icons.py` (requires Pillow).

## License

Licensed under the Zeax Source-Available License v1 (ZSAL v1). See [LICENSE](LICENSE).
