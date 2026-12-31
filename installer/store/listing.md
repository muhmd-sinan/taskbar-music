# Riff Music Widget

Control music from the Windows 11 taskbar without switching apps.

## Description

Keep your work in view while you change tracks. Riff puts cover art, the song title, the artist and playback controls at the left of your primary taskbar.

Open Riff and play a song in a supported desktop player such as Spotify or Apple Music. Hover over the artist to see the time remaining. Click or drag the progress bar to jump to another part of the song when your player supports seeking.

Drag the title to move Riff along the taskbar. It remembers your position and hides when the taskbar is hidden or no supported music session is available.

Riff requires Windows 11 and a compatible music app. It uses Windows media controls and ignores ordinary browser tabs. Music and streaming subscriptions are separate.

## Certification notes

Launch Riff on a Windows 11 x64 desktop. Start playback in a supported desktop player and show the primary taskbar. Without an active media session there is no visible window. Check play, pause, previous and next, then hover over the artist and seek within a track. Close the music player to dismiss the widget once Windows removes its session.

The runFullTrust capability supports a native Rust Win32 desktop app that locates the taskbar and positions a topmost window over it. The globalMediaControl capability lets the widget read track metadata and send playback commands through Windows media sessions.
