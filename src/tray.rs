//! Notification-area icon and its menu, on a thread of their own: an open menu
//! runs a nested message loop, which on the UI thread stops eframe's redraws
//! for good.

use crate::config::Config;
use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, Sender};
use tray_icon::menu::{CheckMenuItem, ContextMenu, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMenuState, GetMessageW, MenuItemFromPoint,
    SetWindowsHookExW, TranslateMessage, WindowFromPoint, HMENU, MF_BYPOSITION, MF_HILITE, MSG,
    MSGF_MENU, WH_MSGFILTER, WM_KEYDOWN, WM_LBUTTONUP,
};

pub enum Action {
    Show {
        cover: bool,
        title: bool,
        artist: bool,
    },
    Exit,
}

/// What the menu hook needs; lives on the tray thread.
struct Toggles {
    menu: HMENU,
    /// Cover, title, artist: the first items of the menu, in that order.
    items: [CheckMenuItem; 3],
    tx: Sender<Action>,
}

thread_local! {
    static TOGGLES: RefCell<Option<Toggles>> = const { RefCell::new(None) };
}

impl Toggles {
    fn flip(&self, index: usize) {
        let item = &self.items[index];
        item.set_checked(!item.is_checked());
        let [cover, title, artist] = &self.items;
        let _ = self.tx.send(Action::Show {
            cover: cover.is_checked(),
            title: title.is_checked(),
            artist: artist.is_checked(),
        });
    }
}

/// Windows closes a menu as soon as an item is chosen. For the check items,
/// swallow the choosing click or Enter and toggle here, so the menu stays open.
unsafe extern "system" fn keep_open(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == MSGF_MENU as i32 {
        let msg = &*(lparam.0 as *const MSG);
        let enter = msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D;
        let handled = TOGGLES.with_borrow(|t| {
            let Some(t) = t else { return false };
            let index = if msg.message == WM_LBUTTONUP {
                usize::try_from(MenuItemFromPoint(HWND::default(), t.menu, msg.pt)).ok()
            } else if enter {
                (0..t.items.len()).find(|&i| {
                    GetMenuState(t.menu, i as u32, MF_BYPOSITION) & MF_HILITE.0 != 0
                })
            } else {
                None
            };
            let Some(index) = index.filter(|&i| i < t.items.len()) else {
                return false;
            };
            t.flip(index);
            // The open menu does not repaint its check mark by itself.
            let window = if enter { msg.hwnd } else { WindowFromPoint(msg.pt) };
            let _ = InvalidateRect(window, None, true);
            true
        });
        if handled {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Starts the tray thread; menu clicks arrive on the returned channel.
pub fn spawn(cfg: &Config) -> Receiver<Action> {
    let (tx, rx) = channel();
    let cfg = cfg.clone();
    std::thread::spawn(move || {
        let Some(tray) = Tray::new(&cfg, tx.clone()) else {
            return;
        };
        unsafe {
            let thread = GetCurrentThreadId();
            let _ = SetWindowsHookExW(WH_MSGFILTER, Some(keep_open), None, thread);
        }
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
    weather: MenuItem,
    exit: MenuItem,
}

impl Tray {
    fn new(cfg: &Config, tx: Sender<Action>) -> Option<Self> {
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
        let handle = HMENU(menu.hpopupmenu() as _);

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
        TOGGLES.set(Some(Toggles {
            menu: handle,
            items: [cover, title, artist],
            tx,
        }));

        Some(Self {
            _icon: icon,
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
            }
        }
    }
}
