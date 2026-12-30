# Taskbar Music Widget

A tiny always-on-top music controller that sits over the **left edge of the Windows 11 taskbar**. When the taskbar is visible and a music app is open (Spotify, Apple Music, YouTube Music and others), it shows the **album art**, the **song title** (scrolling when too long), and **Previous / Play-Pause / Next** buttons.

It hides when the taskbar auto-hides and when nothing is playing.

## How it works

- **Media** comes from Windows' System Media Transport Controls (SMTC) via the `windows` crate — no login, no OAuth. Only the music apps listed in `MUSIC_APPS` (`src/media.rs`) are shown; YouTube and other browser tabs are ignored.
- **Placement** tracks the `Shell_TrayWnd` taskbar window each frame and pins the widget to its top-left corner (plus your saved drag offset).
- **UI** is an `egui`/`eframe` borderless, transparent, topmost window with no taskbar button.

## Build

Requires Rust (this project was set up with the GNU toolchain so no Visual Studio is needed):

```powershell
rustup default stable-x86_64-pc-windows-gnu
cargo build --release
```

The binary lands at `target\release\taskbar_music.exe`.

> If you later install the Visual Studio C++ Build Tools, you can switch to the MSVC toolchain with `rustup default stable-x86_64-pc-windows-msvc` and rebuild.

## Run

```powershell
target\release\taskbar_music.exe
```

Play a song. The widget appears at the left end of the taskbar.

- **Hover** the widget to swap the artist for a progress bar with the time left. Click or drag the bar to seek.
- **Drag** the title area to move it along the bar; its position is remembered (`%APPDATA%\taskbar_music\config.json`).
- The play/pause icon reflects the current state and updates within ~0.5 s of a track change.

## Autostart (optional)

Run it automatically at login via the Startup folder:

1. Press `Win+R`, type `shell:startup`, Enter.
2. Create a shortcut in that folder pointing to `target\release\taskbar_music.exe`.

Or with Task Scheduler: create a task "At log on" that starts the exe (tick *Run only when user is logged on*).

## Notes / limits

- Primary monitor only (v1).
- If placement looks off on a high-DPI setup, that's the physical-to-logical pixel conversion — open an issue in the code at `src/main.rs` (the `OuterPosition` block).
- Taskbar auto-hide is detected by the bar's rect sliding below the screen bottom.
