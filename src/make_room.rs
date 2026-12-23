//! Moves windows out from under the top bar. Windows does this for maximized and snapped windows
//! only; one that a program puts back where it remembers it would keep its title bar out of reach.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

use crate::screen::is_cloaked;
use crate::taskbar::window_rect;

/// A program that keeps putting its window back wins after this many tries.
const MAX_TRIES: u8 = 3;
/// A busy program moves its window late; asking again meanwhile would waste the tries.
const PATIENCE: Duration = Duration::from_secs(1);
/// Coming back to the same place after this long is a new event, such as leaving full size.
const FORGET_AFTER: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct MakeRoom {
    /// The last move of each window.
    tried: Vec<Try>,
}

struct Try {
    window: HWND,
    from: RECT,
    count: u8,
    at: Instant,
}

impl MakeRoom {
    /// `floor` is where the room for windows ends at the bottom.
    pub fn below(&mut self, bar: RECT, floor: i32) {
        self.tried
            .retain(|t| unsafe { IsWindow(Some(t.window)) }.as_bool());
        for window in windows_under(bar) {
            let Some(to) = place_below(&bar, floor, &window) else {
                continue;
            };
            if !is_being_dragged(window.handle)
                && self.may_try(window.handle, window.outer, Instant::now())
            {
                // Programs with administrator rights refuse; they keep their place.
                unsafe {
                    _ = SetWindowPos(
                        window.handle,
                        None,
                        to.left,
                        to.top,
                        to.right - to.left,
                        to.bottom - to.top,
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
                    )
                };
            }
        }
    }

    fn may_try(&mut self, window: HWND, from: RECT, now: Instant) -> bool {
        let known = self.tried.iter().position(|t| t.window == window);
        let last = known.map(|index| self.tried.swap_remove(index));
        let (allowed, count, at) = match last {
            Some(t) if t.from == from => {
                let waited = now - t.at;
                if t.count >= MAX_TRIES || waited < PATIENCE {
                    (false, t.count, t.at)
                } else if waited > FORGET_AFTER {
                    (true, 1, now)
                } else {
                    (true, t.count + 1, now)
                }
            }
            _ => (true, 1, now),
        };
        self.tried.push(Try {
            window,
            from,
            count,
            at,
        });
        allowed
    }
}

#[derive(Clone, Copy, Debug)]
struct Placed {
    handle: HWND,
    /// Includes the invisible resize border.
    outer: RECT,
    seen: RECT,
    is_resizable: bool,
}

/// `None` when the window's top edge is already clear of the bar.
fn place_below(bar: &RECT, floor: i32, window: &Placed) -> Option<RECT> {
    let seen = window.seen;
    let is_under = seen.top < bar.bottom
        && seen.bottom > bar.top
        && seen.left < bar.right
        && seen.right > bar.left;
    if !is_under {
        return None;
    }
    let down = bar.bottom - seen.top;
    let mut to = window.outer;
    to.top += down;
    to.bottom += down;
    if window.is_resizable && seen.bottom + down > floor {
        // A window that only just fitted would otherwise reach under the dock.
        let cut = seen.bottom + down - floor;
        let height = to.bottom - to.top;
        to.bottom -= cut.min(height / 2);
    }
    Some(to)
}

fn windows_under(bar: RECT) -> Vec<Placed> {
    struct Search {
        bar: RECT,
        found: Vec<Placed>,
    }
    unsafe extern "system" fn look(h: HWND, search: LPARAM) -> BOOL {
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let outer = window_rect(h);
        // The cheap checks come first: this runs for every window on every change.
        if outer.top < search.bar.bottom && is_ordinary(h) {
            search.found.push(Placed {
                handle: h,
                outer,
                seen: seen_rect(h).unwrap_or(outer),
                is_resizable: style(h) & WS_THICKFRAME.0 != 0,
            });
        }
        true.into()
    }
    let mut search = Search { bar, found: vec![] };
    unsafe { _ = EnumWindows(Some(look), LPARAM(&raw mut search as isize)) };
    search.found
}

fn style(h: HWND) -> u32 {
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 }
}

/// Has a title bar to reach and a place of its own. Fullscreen games and videos have no title
/// bar, and Windows looks after maximized windows.
fn is_ordinary(h: HWND) -> bool {
    let is_placed =
        unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !IsZoomed(h).as_bool() };
    let is_tool = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW.0 != 0;
    is_placed && !is_tool && style(h) & WS_CAPTION.0 == WS_CAPTION.0 && !is_cloaked(h)
}

fn seen_rect(h: HWND) -> Option<RECT> {
    let mut seen = RECT::default();
    let size = size_of::<RECT>() as u32;
    let to = (&raw mut seen).cast();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, to, size) }.ok()?;
    (seen.bottom > seen.top).then_some(seen)
}

/// Moving a window out of the user's hand would feel broken; it is moved after they let go.
fn is_being_dragged(h: HWND) -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let known = unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(h, None), &mut info) }.is_ok();
    known && info.flags.contains(GUI_INMOVESIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: RECT = rect(0, 0, 2560, 35);
    const FLOOR: i32 = 1390;

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    /// With the invisible border Windows 10 adds on the left, right and bottom.
    fn window(seen: RECT) -> Placed {
        Placed {
            handle: HWND::default(),
            outer: rect(seen.left - 9, seen.top, seen.right + 9, seen.bottom + 9),
            seen,
            is_resizable: true,
        }
    }

    #[test]
    fn a_remembered_split_moves_below_the_bar_and_keeps_clear_of_the_dock() {
        let discord = window(rect(9, 0, 1530, 1393));
        let to = place_below(&BAR, FLOOR, &discord).unwrap();
        assert_eq!(to, rect(0, 35, 1539, FLOOR + 9));
    }

    #[test]
    fn a_window_that_still_fits_keeps_its_size() {
        let to = place_below(&BAR, FLOOR, &window(rect(100, 10, 800, 500))).unwrap();
        assert_eq!(to, rect(91, 35, 809, 534));
    }

    #[test]
    fn a_fixed_size_window_is_never_resized() {
        let fixed = Placed {
            is_resizable: false,
            ..window(rect(0, 0, 1000, 1390))
        };
        let to = place_below(&BAR, FLOOR, &fixed).unwrap();
        assert_eq!(to.bottom - to.top, fixed.outer.bottom - fixed.outer.top);
    }

    #[test]
    fn a_window_clear_of_the_bar_stays() {
        for seen in [
            rect(0, 35, 1280, 1390),
            rect(300, 200, 900, 700),
            rect(2560, 0, 4480, 1080), // on a second screen
            rect(0, -1080, 1920, 0),
        ] {
            assert_eq!(place_below(&BAR, FLOOR, &window(seen)), None, "{seen:?}");
        }
    }

    #[test]
    fn a_moved_window_needs_no_second_move() {
        for top in -30..35 {
            for bottom in [100, 700, 1390, 1440] {
                let before = window(rect(0, top, 1280, bottom));
                let to = place_below(&BAR, FLOOR, &before).unwrap();
                let after = window(rect(to.left + 9, to.top, to.right - 9, to.bottom - 9));
                assert_eq!(place_below(&BAR, FLOOR, &after), None);
                assert!(to.bottom > to.top);
            }
        }
    }

    /// How many of the moves at these seconds are allowed.
    fn allowed(seconds: &[f32]) -> usize {
        let mut room = MakeRoom::default();
        let (start, place) = (Instant::now(), rect(0, 0, 1280, 1390));
        let mut ask = |s: &f32| {
            let now = start + Duration::from_secs_f32(*s);
            room.may_try(HWND::default(), place, now)
        };
        seconds.iter().filter(|s| ask(s)).count()
    }

    #[test]
    fn a_program_that_insists_on_its_place_wins() {
        assert_eq!(allowed(&[0., 2., 4., 6., 8., 30., 60.]), 3);
    }

    #[test]
    fn a_busy_program_does_not_use_up_the_tries() {
        assert_eq!(allowed(&[0., 0.1, 0.2, 0.3, 0.4, 2.]), 2);
    }

    #[test]
    fn a_window_that_returns_later_is_moved_every_time() {
        assert_eq!(allowed(&[0., 60., 120., 180., 240.]), 5);
    }
}
