use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Persisted widget settings. Only the horizontal offset from the taskbar's
/// left edge is remembered so the widget returns to where the user dragged it.
#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    pub offset_x: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self { offset_x: 0.0 }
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
