//! Reads the taskbar and what is behind it for the icon effect. Both can take several
//! milliseconds, longer than one screen refresh, so this has its own thread.

use std::ops::Range;
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::canvas::{Canvas, Paper};
use crate::icon_meter::IconFinder;
use crate::magnifier::{Background, Item, Strip, background};
use crate::taskbar::{Taskbar, window_rect};

pub struct Request {
    /// Where the taskbar should be.
    pub bar: RECT,
    /// Buttons our own drawing covers on the screen.
    pub covered: Vec<Item>,
}

#[derive(Default)]
pub struct Answer {
    pub items: Vec<Item>,
    /// `None` if something moved or covered the dock meanwhile, so the picture can't be trusted.
    pub picture: Option<Picture>,
}

pub struct Picture {
    /// The taskbar as Explorer draws it, see-through where it is.
    pub bar: Canvas,
    /// What is behind each button, by its id. Estimated for the covered ones.
    pub behind: Vec<(u64, Background)>,
}

pub struct Camera {
    requests: Sender<Request>,
    answers: Receiver<Answer>,
}

impl Camera {
    pub fn start() -> Self {
        let (requests, waiting) = channel::<Request>();
        let (answer, answers) = channel();
        std::thread::spawn(move || {
            // Without a camera there are no answers, and the icons simply keep their size.
            let Ok(mut lens) = Lens::new() else { return };
            while let Ok(request) = waiting.recv() {
                if answer
                    .send(lens.look(&request).unwrap_or_default())
                    .is_err()
                {
                    break;
                }
            }
        });
        Self { requests, answers }
    }

    pub fn request(&self, request: Request) {
        _ = self.requests.send(request);
    }

    pub fn answer(&self) -> Option<Answer> {
        self.answers.try_recv().ok()
    }
}

struct Lens {
    taskbar: Taskbar,
    finder: IconFinder,
    /// Kept between pictures: one for the taskbar, one for the screen.
    papers: [Option<Paper>; 2],
}

impl Lens {
    fn new() -> Result<Self> {
        Ok(Self {
            taskbar: Taskbar::find()?,
            finder: IconFinder::new()?,
            papers: [None, None],
        })
    }

    /// Relative to the taskbar at `bar`.
    fn items(&self, bar: &RECT) -> Result<Vec<Item>> {
        let dpi = unsafe { GetDpiForWindow(self.taskbar.window) } as i32;
        let buttons = self.taskbar.buttons();
        let mut places: Vec<(u64, RECT)> = buttons
            .iter()
            .map(|h| (h.0 as u64, window_rect(*h)))
            .collect();
        places.extend(self.finder.icons(self.taskbar.icon_list)?);
        let items = places.into_iter().filter_map(|(id, place)| {
            let button = RECT {
                left: place.left - bar.left,
                top: place.top - bar.top,
                right: place.right - bar.left,
                bottom: place.bottom - bar.top,
            };
            Item::new(id, button, dpi)
        });
        Ok(items.collect())
    }

    fn look(&mut self, request: &Request) -> Result<Answer> {
        let (window, at) = (self.taskbar.window, &request.bar);
        let before = self.items(at)?;
        let was_uncovered = is_uncovered(window, at, &before);
        let (left, right) = span(&before);
        // One column more on both sides: the background of a covered button is estimated from there.
        let (left, width) = (left - 1, right - left + 2);
        let height = at.bottom - at.top;
        let [bar, screen] = &mut self.papers;
        let bar = photograph(bar, at.right - at.left, height, |dc| unsafe {
            _ = PrintWindow(window, dc, PRINT_WINDOW_FLAGS(0));
        })?;
        let pixels = photograph(screen, width, height, |dc| unsafe {
            let from = GetDC(None);
            let (x, y) = (at.left + left, at.top);
            _ = BitBlt(dc, 0, 0, width, height, Some(from), x, y, SRCCOPY);
            ReleaseDC(None, from);
        })?;
        let items = self.items(at)?;
        let is_same = before == items && window_rect(window) == *at;
        if !is_same || !was_uncovered || !is_uncovered(window, at, &items) {
            return Ok(Answer {
                items,
                picture: None,
            });
        }
        let screen = Strip { left, pixels };
        let covered: Vec<Range<i32>> = request.covered.iter().map(Item::columns).collect();
        let behind = items
            .iter()
            .filter_map(|item| Some((item.id, background(&screen, &bar, item, &covered)?)))
            .collect();
        Ok(Answer {
            items,
            picture: Some(Picture { bar, behind }),
        })
    }
}

/// Lets Windows draw on an empty paper of this size and returns the pixels.
fn photograph(
    paper: &mut Option<Paper>,
    width: i32,
    height: i32,
    draw: impl FnOnce(HDC),
) -> Result<Canvas> {
    let size = SIZE {
        cx: width,
        cy: height,
    };
    let sheet = match paper.take().filter(|p| p.size == size) {
        Some(sheet) => sheet,
        None => Paper::new(width, height)?,
    };
    let sheet = paper.insert(sheet);
    sheet.clear();
    draw(sheet.dc);
    Ok(sheet.read())
}

/// From the first to the last button.
pub fn span(items: &[Item]) -> (i32, i32) {
    let left = items.iter().map(|i| i.button.left).min();
    let right = items.iter().map(|i| i.button.right).max();
    (left.unwrap_or(0), right.unwrap_or(1))
}

/// Whether the taskbar at `bar` is the frontmost window at all of these buttons. Our own window
/// doesn't count, because the mouse goes through it.
pub fn is_uncovered(taskbar: HWND, bar: &RECT, items: &[Item]) -> bool {
    items.iter().all(|item| {
        let (button, x, y) = (item.button, bar.left, bar.top);
        front_window_at(POINT {
            x: x + (button.left + button.right) / 2,
            y: y + (button.top + button.bottom) / 2,
        }) == taskbar
    })
}

pub fn front_window_at(point: POINT) -> HWND {
    unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) }
}
