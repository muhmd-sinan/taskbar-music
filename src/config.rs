use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Persisted widget settings. `offset_x` is where the user dragged the widget,
/// from the taskbar's left edge; `None` means it picks a free spot itself.
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub offset_x: Option<f32>,
    pub show_cover: bool,
    pub show_title: bool,
    /// Off: the progress bar takes the artist's place.
    pub show_artist: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            offset_x: None,
            show_cover: true,
            show_title: true,
            show_artist: true,
        }
    }
}

fn dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    let mut p = PathBuf::from(base);
    p.push("taskbar_music");
    p
}

fn file() -> PathBuf {
    let mut p = dir();
    p.push("config.json");
    p
}

pub fn load() -> Config {
    std::fs::read_to_string(file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(cfg: &Config) {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(s) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(file(), s);
    }
}
