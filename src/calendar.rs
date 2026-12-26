//! Opens Windows' own calendar for the date in the top bar, which stands in for the Windows clock
//! that used to open it.

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::accent::{self, Accent};
use crate::active_app::program_path;
use crate::screen::class_name;
use crate::taskbar::window_rect;

/// How long to wait for Windows to show the calendar. It is usually there within a tenth of this.
const PATIENCE: Duration = Duration::from_secs(1);
/// Just shown, it is looked at often, because Windows may still size or place it.
const SETTLING: Duration = Duration::from_millis(500);
/// Narrower than this, it doesn't have its size yet.
const NARROWEST: i32 = 100;
/// The corners and the space around it match the dock's.
const RADIUS: i32 = 12;
const GAP: i32 = 8;

/// Opens the calendar floating under `corner`, the bottom right of the top bar, or closes it if it
/// is open.
pub fn open(corner: POINT, dpi: i32) {
    let before = unsafe { GetForegroundWindow() }.0 as isize;
    // Windows' shortcut for its clock and calendar.
    press(&[VK_LWIN, VK_MENU, VK_D]);
    // Windows shows the calendar where its clock was, so it is changed once it is there.
    std::thread::spawn(move || dress(corner, dpi, before));
}

/// Presses the keys in this order and releases them in the opposite one.
fn press(keys: &[VIRTUAL_KEY]) {
    let key = |code: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let down = keys.iter().map(|k| key(*k, KEYBD_EVENT_FLAGS(0)));
    let up = keys.iter().rev().map(|k| key(*k, KEYEVENTF_KEYUP));
    let inputs: Vec<INPUT> = down.chain(up).collect();
    // Windows refuses while a program run as administrator is in front. Then nothing opens.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Moves and shapes the calendar for as long as it is open. `before` was in front when the keys
/// were pressed. If that was the calendar, it is closing now.
fn dress(corner: POINT, dpi: i32, before: isize) {
    let Some(calendar) = wait_for_calendar(before) else {
        return;
    };
    let start = Instant::now();
    let mut shaped = SIZE::default();
    loop {
        let is_settling = start.elapsed() < SETTLING;
        if !is_settling && unsafe { GetForegroundWindow() } != calendar {
            return;
        }
        put(calendar, corner, dpi, &mut shaped);
        // Later it only changes when the user folds a part of it away.
        std::thread::sleep(Duration::from_millis(if is_settling { 5 } else { 50 }));
    }
}

fn wait_for_calendar(before: isize) -> Option<HWND> {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        let front = unsafe { GetForegroundWindow() };
        if front.0 as isize != before && is_calendar(front) {
            return Some(front);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

/// Puts the calendar in its place and rounds its corners, once it has its size.
fn put(calendar: HWND, corner: POINT, dpi: i32, shaped: &mut SIZE) {
    let now = window_rect(calendar);
    let size = SIZE {
        cx: now.right - now.left,
        cy: now.bottom - now.top,
    };
    // It is in front before it is wider than a point.
    if size.cx < NARROWEST {
        return;
    }
    // Takes away the thin line along the sides that faced the screen, which stays square. Windows
    // draws it again while it is still showing the calendar, so it is taken away every time.
    accent::set(calendar, Accent::Disabled);
    if size != *shaped {
        round(calendar, size, RADIUS * dpi / 96);
        *shaped = size;
    }
    let to = place(corner, size.cx, dpi);
    if (now.left, now.top) != (to.x, to.y) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // If Windows says no, the calendar simply stays where it put it.
        unsafe { _ = SetWindowPos(calendar, None, to.x, to.y, 0, 0, flags) };
    }
}

/// Where the top left of a calendar this wide goes.
fn place(corner: POINT, width: i32, dpi: i32) -> POINT {
    let gap = GAP * dpi / 96;
    POINT {
        x: corner.x - gap - width,
        y: corner.y + gap,
    }
}

/// Each opening is a new window, so there is nothing to undo later.
fn round(calendar: HWND, size: SIZE, radius: i32) {
    unsafe {
        // Rounded regions end one pixel early on the right and at the bottom.
        let shape = CreateRoundRectRgn(0, 0, size.cx + 1, size.cy + 1, 2 * radius, 2 * radius);
        // Windows owns the shape once this succeeds.
        if SetWindowRgn(calendar, Some(shape), true) == 0 {
            _ = DeleteObject(shape.into());
        }
    }
}

/// The calendar's title is in the language of Windows, so it is known by its program.
fn is_calendar(h: HWND) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut process)) };
    class_name(h) == "Windows.UI.Core.CoreWindow"
        && program_path(process).is_some_and(|path| {
            let name = Path::new(&path).file_name();
            name.is_some_and(|n| n.eq_ignore_ascii_case("ShellExperienceHost.exe"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_floats_the_same_distance_from_the_bar_and_the_screen_edge() {
        let corner = POINT { x: 2560, y: 35 };
        for (dpi, gap) in [(96, 8), (120, 10), (192, 16)] {
            let to = place(corner, 450, dpi);
            assert_eq!((2560 - (to.x + 450), to.y - 35), (gap, gap));
        }
    }
}
