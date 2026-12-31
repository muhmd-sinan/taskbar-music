//! Notification-area icon and its menu, on a thread of their own: an open menu
//! runs a nested message loop, which on the UI thread stops eframe's redraws
//! for good.

use crate::config::Config;
use std::sync::mpsc::{channel, Receiver, Sender};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, TranslateMessage, MSG};

pub enum Action {
    Show {
        cover: bool,
        title: bool,
        artist: bool,
    },
    Exit,
}

/// Starts the tray thread; menu clicks arrive on the returned channel.
pub fn spawn(cfg: &Config) -> Receiver<Action> {
    let (tx, rx) = channel();
    let cfg = cfg.clone();
    std::thread::spawn(move || {
        let Some(tray) = Tray::new(&cfg) else { return };
        let mut msg = MSG::default();
        // 0 is WM_QUIT and -1 an error.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            tray.forward(&tx);
        }
    });
    rx
}

struct Tray {
    /// Dropping it removes the icon.
    _icon: TrayIcon,
    cover: CheckMenuItem,
    title: CheckMenuItem,
    artist: CheckMenuItem,
    weather: MenuItem,
    exit: MenuItem,
}

impl Tray {
    fn new(cfg: &Config) -> Option<Self> {
        let check = |text, on| CheckMenuItem::new(text, true, on, None);
        let cover = check("Show cover photo", cfg.show_cover);
        let title = check("Show song title", cfg.show_title);
        let artist = check("Show artist name", cfg.show_artist);
        let weather = MenuItem::new("Turn off Windows weather widget...", true, None);
        let exit = MenuItem::new("Exit", true, None);
        let menu = Menu::with_items(&[
            &cover,
            &title,
            &artist,
            &PredefinedMenuItem::separator(),
            &weather,
            &PredefinedMenuItem::separator(),
            &exit,
        ])
        .ok()?;

        let png = include_bytes!("../installer/store/Assets/SmallTile.targetsize-256.png");
        let image = image::load_from_memory(png)
            .ok()?
            .resize(32, 32, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let (w, h) = image.dimensions();
        let icon = TrayIconBuilder::new()
            .with_tooltip("Taskbar Music")
            .with_icon(Icon::from_rgba(image.into_raw(), w, h).ok()?)
            .with_menu(Box::new(menu))
            .build()
            .ok()?;

        Some(Self {
            _icon: icon,
            cover,
            title,
            artist,
            weather,
            exit,
        })
    }

    /// Passes menu clicks on to the UI thread.
    fn forward(&self, tx: &Sender<Action>) {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.exit.id() {
                let _ = tx.send(Action::Exit);
            } else if event.id == self.weather.id() {
                // Windows guards this setting against other apps, so open the
                // page where the user can switch "Widgets" off.
                let _ = std::process::Command::new("explorer")
                    .arg("ms-settings:taskbar")
                    .spawn();
            } else {
                let _ = tx.send(Action::Show {
                    cover: self.cover.is_checked(),
                    title: self.title.is_checked(),
                    artist: self.artist.is_checked(),
                });
            }
        }
    }
}
