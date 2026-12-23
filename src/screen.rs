//! What the other windows are doing, and what that means for the dock.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

use crate::settings::WhenMaximized;
use crate::taskbar::window_rect;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Screen {
    pub maximized: bool,
    pub fullscreen: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockState {
    Shown,
    /// Off screen until the mouse touches the bottom edge.
    SlidAway,
    /// Behind a fullscreen app.
    Covered,
}

pub fn dock_state(setting: WhenMaximized, screen: Screen) -> DockState {
    match (screen, setting) {
        (
            Screen {
                fullscreen: true, ..
            },
            _,
        ) => DockState::Covered,
        (
            Screen {
                maximized: true, ..
            },
            WhenMaximized::HideDock,
        ) => DockState::SlidAway,
        _ => DockState::Shown,
    }
}

pub fn observe() -> Screen {
    let mut maximized = false;
    // EnumWindows reports an error when the callback stops early, which is how "found" ends.
    unsafe { _ = EnumWindows(Some(find_maximized), LPARAM(&raw mut maximized as isize)) };
    Screen {
        maximized,
        fullscreen: is_fullscreen(unsafe { GetForegroundWindow() }),
    }
}

unsafe extern "system" fn find_maximized(h: HWND, found: LPARAM) -> BOOL {
    unsafe {
        let shown = IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !is_cloaked(h);
        if shown && IsZoomed(h).as_bool() {
            *(found.0 as *mut bool) = true;
            return false.into();
        }
    }
    true.into()
}

/// Suspended Store apps and windows on other virtual desktops count as visible but are cloaked.
pub fn is_cloaked(h: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        _ = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
    }
    cloaked != 0
}

/// Parts of Windows itself that fill the screen without being a fullscreen app: the desktop,
/// Start, search and task view.
const SHELL_CLASSES: [&str; 5] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Windows.UI.Core.CoreWindow",
    "MultitaskingViewFrame",
];

fn is_fullscreen(h: HWND) -> bool {
    if h.is_invalid() || SHELL_CLASSES.contains(&class_name(h).as_str()) {
        return false;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let known = unsafe {
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
    };
    // While the dock is slid away a maximized window fills the screen too, but keeps its frame.
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
    let framed = unsafe { IsZoomed(h) }.as_bool() && style & WS_THICKFRAME.0 != 0;
    known && !framed && covers(&window_rect(h), &info.rcMonitor)
}

fn covers(window: &RECT, monitor: &RECT) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

pub fn class_name(h: HWND) -> String {
    let mut buffer = [0u16; 64];
    let length = unsafe { GetClassNameW(h, &mut buffer) };
    String::from_utf16_lossy(&buffer[..length as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_reacts_to_windows_and_setting() {
        use DockState::*;
        use WhenMaximized::*;
        let table = [
            (HideDock, false, false, Shown),
            (HideDock, true, false, SlidAway),
            (HideDock, false, true, Covered),
            (HideDock, true, true, Covered),
            (KeepDock, false, false, Shown),
            (KeepDock, true, false, Shown),
            (KeepDock, false, true, Covered),
            (KeepDock, true, true, Covered),
        ];
        for (setting, maximized, fullscreen, expected) in table {
            let screen = Screen {
                maximized,
                fullscreen,
            };
            assert_eq!(
                dock_state(setting, screen),
                expected,
                "{setting:?} {screen:?}"
            );
        }
    }

    #[test]
    fn only_a_window_filling_the_whole_monitor_covers_it() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let monitor = rect(0, 0, 2560, 1440);
        assert!(covers(&rect(0, 0, 2560, 1440), &monitor));
        assert!(covers(&rect(-8, -8, 2568, 1448), &monitor));
        assert!(!covers(&rect(0, 0, 2560, 1390), &monitor));
        assert!(!covers(&rect(1280, 0, 2560, 1440), &monitor));
    }
}
