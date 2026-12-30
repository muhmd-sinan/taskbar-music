use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetAncestor, GetSystemMetrics, GetWindowRect, SetWindowPos, WindowFromPoint, GA_ROOT,
    HWND_TOPMOST, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
};

/// Physical-pixel bounds of the primary taskbar plus whether it is currently
/// shown. When auto-hide slides the bar off-screen its rect moves below the
/// bottom edge of the screen; we treat that as hidden.
#[derive(Clone, Copy)]
pub struct Taskbar {
    pub visible: bool,
    pub left: i32,
    pub top: i32,
    pub height: i32,
}

pub fn query() -> Option<Taskbar> {
    unsafe {
        let hwnd: HWND = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok()?;
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).ok()?;

        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let width = r.right - r.left;
        let height = r.bottom - r.top;

        // Auto-hidden: a bottom bar slides down so its top sits at (or below)
        // the screen bottom, leaving only a 1-2px sliver on screen.
        let visible = r.top < screen_h - 2 && width > 0 && height > 0;

        Some(Taskbar {
            visible,
            left: r.left,
            top: r.top,
            height,
        })
    }
}

/// The taskbar is topmost too, so using it puts it above the widget, where it
/// hides it and takes its clicks. Raise the widget again when that happens.
pub fn keep_above(title: PCWSTR) {
    unsafe {
        let (Ok(bar), Ok(own)) = (
            FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()),
            FindWindowW(PCWSTR::null(), title),
        ) else {
            return;
        };
        let mut r = RECT::default();
        if GetWindowRect(own, &mut r).is_err() {
            return;
        }
        let center = POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        };
        if GetAncestor(WindowFromPoint(center), GA_ROOT) == bar {
            let _ = SetWindowPos(
                own,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}
