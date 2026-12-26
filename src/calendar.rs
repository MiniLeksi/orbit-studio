//! Opens Windows' own calendar for the date in the top bar, which stands in for the Windows clock
//! that used to open it.

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::active_app::program_path;
use crate::screen::class_name;
use crate::taskbar::window_rect;

/// How long to wait for Windows to show the calendar. It is usually there within a tenth of this.
const PATIENCE: Duration = Duration::from_secs(1);
/// Once there, it is watched this long, because Windows may still size or place it.
const SETTLING: Duration = Duration::from_millis(500);
/// Narrower than this, it doesn't have its size yet.
const NARROWEST: i32 = 100;

/// Opens the calendar with its top right corner at `corner`, or closes it if it is open.
pub fn open(corner: POINT) {
    let before = unsafe { GetForegroundWindow() }.0 as isize;
    // Windows' shortcut for its clock and calendar.
    press(&[VK_LWIN, VK_MENU, VK_D]);
    // Windows shows the calendar where its clock was, so it is moved once it is there.
    std::thread::spawn(move || move_to(corner, before));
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

/// `before` was in front when the keys were pressed. If that was the calendar, it is closing now.
fn move_to(corner: POINT, before: isize) {
    let mut until = Instant::now() + PATIENCE;
    let mut is_found = false;
    while Instant::now() < until {
        let front = unsafe { GetForegroundWindow() };
        if front.0 as isize != before && is_calendar(front) {
            if !is_found {
                is_found = true;
                until = Instant::now() + SETTLING;
            }
            put(front, corner);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Moves the calendar under `corner`, once it has its size.
fn put(calendar: HWND, corner: POINT) {
    let place = window_rect(calendar);
    let width = place.right - place.left;
    let x = corner.x - width;
    // It is in front before it is wider than a point.
    if width < NARROWEST || (place.left, place.top) == (x, corner.y) {
        return;
    }
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // If Windows says no, the calendar simply stays where it put it.
    unsafe { _ = SetWindowPos(calendar, None, x, corner.y, 0, 0, flags) };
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
