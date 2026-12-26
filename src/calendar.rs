//! Opens Windows' own calendar for the date in the top bar, which stands in for the Windows clock
//! that used to open it.

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::accent::{self, Accent};
use crate::active_app::program_path;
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
    let old: Vec<isize> = shell_windows().map(|h| h.0 as isize).collect();
    // Windows' shortcut for its clock and calendar.
    press(&[VK_LWIN, VK_MENU, VK_D]);
    // Windows shows the calendar where its clock was, so it is changed as it appears.
    std::thread::spawn(move || dress(corner, dpi, &old));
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

/// Moves and shapes the calendar for as long as it is open. `old` are the windows that were there
/// before the keys were pressed; when they close the calendar, no new one appears.
fn dress(corner: POINT, dpi: i32, old: &[isize]) {
    let Some(calendar) = wait_for_calendar(old) else {
        return;
    };
    let start = Instant::now();
    let mut shaped = SIZE::default();
    loop {
        let is_settling = start.elapsed() < SETTLING;
        if !is_settling && unsafe { GetForegroundWindow() } != calendar {
            return;
        }
        take_line_away(calendar);
        put(calendar, corner, dpi, &mut shaped);
        // Later it only changes when the user folds a part of it away.
        std::thread::sleep(Duration::from_millis(if is_settling { 1 } else { 50 }));
    }
}

/// Windows makes a new window each time, hidden at first, and the line has to be off before it
/// starts sliding in. So new windows of the shell lose it at once, and the one that comes to the
/// front is the calendar.
fn wait_for_calendar(old: &[isize]) -> Option<HWND> {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        for h in shell_windows().filter(|h| !old.contains(&(h.0 as isize))) {
            if is_shell_experience(h) {
                take_line_away(h);
                if unsafe { GetForegroundWindow() } == h {
                    return Some(h);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    None
}

/// The windows of the kind the calendar is, hidden ones too.
fn shell_windows() -> impl Iterator<Item = HWND> {
    let next = |after: Option<HWND>| {
        let class = w!("Windows.UI.Core.CoreWindow");
        unsafe { FindWindowExW(None, after, class, None) }.ok()
    };
    // The limit is for the case that windows change places while they are walked through.
    std::iter::successors(next(None), move |h| next(Some(*h))).take(500)
}

/// The thin line along the sides that faced the screen stays square. Windows draws it again while
/// it is showing the calendar, so it is taken away again and again.
fn take_line_away(calendar: HWND) {
    accent::set(calendar, Accent::Disabled);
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
fn is_shell_experience(h: HWND) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut process)) };
    program_path(process).is_some_and(|path| {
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
