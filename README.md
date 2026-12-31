# Taskbar Music Widget

A tiny always-on-top music controller that sits over the **left edge of the Windows 11 taskbar**. When the taskbar is visible and a music app is open (Spotify, Apple Music, YouTube Music and others), it shows the **album art**, the **song title** (scrolling when too long), and **Previous / Play-Pause / Next** buttons.

It hides when the taskbar auto-hides and when nothing is playing.

## How it works

- **Media** comes from Windows' System Media Transport Controls (SMTC) via the `windows` crate — no login, no OAuth. Only the music apps listed in `MUSIC_APPS` (`src/media.rs`) are shown; YouTube and other browser tabs are ignored.
- **Placement** tracks the `Shell_TrayWnd` taskbar window each frame and puts the widget in free space, reading the taskbar's buttons (weather, Start, apps, tray) through UI Automation so it does not cover them. It shrinks on a crowded bar and hides if nothing fits.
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

Play a song. The widget appears in the leftmost free space on the taskbar.

- **Hover** the widget to swap the artist for a progress bar with the time left. Click or drag the bar to seek.
- **Drag** the widget to move it along the bar; its position is remembered (`%APPDATA%\taskbar_music\config.json`). Double-click it to go back to automatic placement.
- The **tray icon** menu turns the cover photo, song title and artist name on or off. Without the title only the cover and buttons remain; without the artist the progress bar is always shown. It also opens the Windows setting for the weather widget and exits the app.
- The play/pause icon reflects the current state and updates within ~0.5 s of a track change.

## Install

Run `TaskbarMusicSetup.exe`. It installs for the current user (no administrator prompt) and, unless you untick the option, starts the widget when you sign in. Remove it from Settings > Apps.

To build the installer, install [Inno Setup 6](https://jrsoftware.org/isinfo.php), then:

```powershell
cargo build --release
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" installer\taskbar_music.iss
```

The installer lands at `dist\TaskbarMusicSetup.exe`.

## Microsoft Store

The [Riff Music Widget listing in Partner Center](https://partner.microsoft.com/en-us/dashboard/products/9NRTMN486VZR/overview) uses a Windows 11 x64 MSIX. The Store package registers startup as opt-in. Enable it from Windows Settings > Apps > Startup.

Use the Windows SDK x64 tools (`MakeAppx.exe` and `MakePri.exe`). The script also accepts `-SdkBin` for a custom SDK tools directory. Run from the project root and increment the version for updates, keeping the final component zero.

```powershell
$identity = @{
    IdentityName = 'BadOmen.RiffMusicWidget'
    Publisher = 'CN=C84A4C19-23B4-49A2-9DCC-17C4B1052783'
    PublisherDisplayName = 'Bad Omen'
    DisplayName = 'Riff Music Widget'
}
& .\installer\store\build.ps1 @identity -Version '1.0.0.0'
```

The script writes the unsigned Store upload to `dist\store` and verifies the packaged executable against the Rust release build. The Store signs packages for users. Use `-Preview` alone for a local packaging check with a temporary identity.

## Notes / limits

- Primary monitor only (v1).
- If placement looks off on a high-DPI setup, that's the physical-to-logical pixel conversion — open an issue in the code at `src/main.rs` (the `OuterPosition` block).
- Taskbar auto-hide is detected by the bar's rect sliding below the screen bottom.
