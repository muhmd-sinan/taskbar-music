use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::core::Result;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Storage::Streams::{DataReader, InputStreamOptions};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

/// Decoded album art: raw RGBA8 pixels plus dimensions.
#[derive(Clone)]
pub struct Art {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Shared snapshot of the current media session, written by the poll thread
/// and read by the UI each frame.
#[derive(Default)]
pub struct MediaState {
    pub has_session: bool,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Bumped whenever `art` changes so the UI knows to re-upload the texture.
    pub art_generation: u64,
    pub art: Option<Art>,
    /// Seconds played when `sampled`, and track length (0 if unknown).
    pub position: f64,
    pub duration: f64,
    pub sampled: Option<Instant>,
}

impl MediaState {
    /// Seconds played as of now.
    pub fn elapsed(&self) -> f64 {
        let since = match self.sampled {
            Some(t) if self.playing => t.elapsed().as_secs_f64(),
            _ => 0.0,
        };
        (self.position + since).min(self.duration)
    }
}

/// Playback commands sent from the UI thread to the poll thread (which owns
/// the WinRT session objects).
pub enum Command {
    Prev,
    PlayPause,
    Next,
    /// Seconds from the start of the track.
    Seek(f64),
}

pub type Shared = Arc<Mutex<MediaState>>;

pub fn spawn() -> (Shared, Sender<Command>) {
    let shared: Shared = Arc::new(Mutex::new(MediaState::default()));
    let (tx, rx) = std::sync::mpsc::channel::<Command>();
    let worker = shared.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let _ = run(worker, rx);
    });
    (shared, tx)
}

/// Players the widget shows and controls, matched against the lowercase app id.
/// Browser tabs report only the browser's id, so they are left out.
const MUSIC_APPS: &[&str] = &[
    "spotify",
    "music.youtube",
    "applemusic",
    "itunes",
    "zunemusic",
    "amazonmusic",
    "amazon music",
    "tidal",
    "deezer",
    "foobar2000",
    "musicbee",
    "aimp",
];

fn is_music_app(id: &str) -> bool {
    let id = id.to_lowercase();
    MUSIC_APPS.iter().any(|app| id.contains(app))
}

fn is_music(session: &Session) -> bool {
    session
        .SourceAppUserModelId()
        .map(|id| is_music_app(&id.to_string()))
        .unwrap_or(false)
}

fn is_playing(session: &Session) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|i| i.PlaybackStatus())
        .map(|s| s == PlaybackStatus::Playing)
        .unwrap_or(false)
}

/// The music session to show: a playing one, else Windows' current one, else any.
fn music_session(manager: &SessionManager) -> Option<Session> {
    let music: Vec<Session> = manager.GetSessions().ok()?.into_iter().filter(is_music).collect();
    music
        .iter()
        .find(|s| is_playing(s))
        .cloned()
        .or_else(|| manager.GetCurrentSession().ok().filter(is_music))
        .or_else(|| music.first().cloned())
}

fn run(shared: Shared, rx: Receiver<Command>) -> Result<()> {
    let manager = SessionManager::RequestAsync()?.get()?;
    let mut last_key = String::new();
    let mut generation: u64 = 0;
    let mut misses = 0;

    loop {
        // Drain any pending commands (with a short wait that also paces polling).
        match rx.recv_timeout(Duration::from_millis(400)) {
            Ok(cmd) => {
                if let Some(session) = music_session(&manager) {
                    let _ = exec(&session, cmd);
                }
                // Drain the rest without waiting.
                while let Ok(cmd) = rx.try_recv() {
                    if let Some(session) = music_session(&manager) {
                        let _ = exec(&session, cmd);
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }

        match music_session(&manager) {
            Some(session) => {
                misses = 0;
                poll_session(&session, &shared, &mut last_key, &mut generation)
            }
            // Players drop their session for a moment while changing tracks, so
            // keep showing the last one until it has been gone for about 2 s.
            None if misses < 5 => misses += 1,
            None => {
                let mut s = shared.lock().unwrap();
                s.has_session = false;
                s.playing = false;
                last_key.clear();
            }
        }
    }
    Ok(())
}

fn poll_session(session: &Session, shared: &Shared, last_key: &mut String, generation: &mut u64) {
    let (title, artist) = match session.TryGetMediaPropertiesAsync().and_then(|op| op.get()) {
        Ok(props) => (
            props.Title().map(|h| h.to_string()).unwrap_or_default(),
            props.Artist().map(|h| h.to_string()).unwrap_or_default(),
        ),
        Err(_) => (String::new(), String::new()),
    };

    let playing = is_playing(session);

    let (position, duration) = timeline(session, playing).unwrap_or_default();

    let key = format!("{title}\u{1}{artist}");
    let changed = key != *last_key;

    // Only fetch/decode the thumbnail when the track changes — it is the
    // expensive part of the loop.
    let new_art = if changed {
        fetch_art(session)
    } else {
        None
    };

    let mut s = shared.lock().unwrap();
    s.has_session = true;
    s.title = title;
    s.artist = artist;
    s.playing = playing;
    s.position = position;
    s.duration = duration;
    s.sampled = Some(Instant::now());
    if changed {
        *generation += 1;
        s.art_generation = *generation;
        s.art = new_art;
    }
    *last_key = key;
}

/// Timeline values are in 100 ns ticks.
const TICKS: f64 = 10_000_000.0;

/// Position and length of the track in seconds. Players report the position only
/// now and then, so while playing, add the time since their last report.
fn timeline(session: &Session, playing: bool) -> Result<(f64, f64)> {
    let t = session.GetTimelineProperties()?;
    let start = t.StartTime()?.Duration;
    let duration = ((t.EndTime()?.Duration - start) as f64 / TICKS).max(0.0);
    let mut position = (t.Position()?.Duration - start) as f64 / TICKS;
    let updated = t.LastUpdatedTime()?.UniversalTime; // ticks since 1601
    if playing && updated > 0 {
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        position += (unix + 11_644_473_600.0 - updated as f64 / TICKS).max(0.0);
    }
    Ok((position.clamp(0.0, duration), duration))
}

fn fetch_art(session: &Session) -> Option<Art> {
    let bytes = read_thumbnail(session).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (width, height) = (img.width() as usize, img.height() as usize);
    Some(Art {
        width,
        height,
        rgba: img.into_raw(),
    })
}

fn read_thumbnail(session: &Session) -> Result<Vec<u8>> {
    let props = session.TryGetMediaPropertiesAsync()?.get()?;
    let thumb = props.Thumbnail()?;
    let stream = thumb.OpenReadAsync()?.get()?;
    let size = stream.Size()?;
    let reader = DataReader::CreateDataReader(&stream)?;
    reader.SetInputStreamOptions(InputStreamOptions::ReadAhead)?;
    let loaded = reader.LoadAsync(size as u32)?.get()?;
    let mut buf = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buf)?;
    Ok(buf)
}

fn exec(session: &Session, cmd: Command) -> Result<()> {
    match cmd {
        Command::Prev => {
            session.TrySkipPreviousAsync()?.get()?;
        }
        Command::PlayPause => {
            session.TryTogglePlayPauseAsync()?.get()?;
        }
        Command::Next => {
            session.TrySkipNextAsync()?.get()?;
        }
        Command::Seek(seconds) => {
            let start = session.GetTimelineProperties()?.StartTime()?.Duration;
            session
                .TryChangePlaybackPositionAsync(start + (seconds * TICKS) as i64)?
                .get()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_music_app;

    #[test]
    fn only_music_apps_match() {
        assert!(is_music_app("Spotify.exe"));
        assert!(is_music_app("open.spotify.com-D55111A4_nwqr74yvdh6rj!App"));
        assert!(is_music_app("music.youtube.com-1234!App"));
        assert!(!is_music_app("www.youtube.com-54E21B02_pd8mbgmqs65xy!App"));
        assert!(!is_music_app("chrome.exe"));
        assert!(!is_music_app("MSEdge"));
    }
}
