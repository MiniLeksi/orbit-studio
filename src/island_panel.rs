//! The window of the music panel: it grows out of the song in the top bar, and closes when
//! something else is clicked. It never takes the keyboard.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::card_window::{self, Event, Message};
use crate::island::{self, Progress, RADIUS, Shown};
use crate::layout::Pill;
use crate::look::Look;
use crate::media::{Button, Playing, Song};
use crate::surface::Surface;

const OPENING: Duration = Duration::from_millis(200);
const CLOSING: Duration = Duration::from_millis(140);
/// How often to draw while it grows or shrinks, and to look at the mouse while it stands.
const MOVING: Duration = Duration::from_millis(10);
const STANDING: Duration = Duration::from_millis(30);
/// Between two songs a player may report none for a moment.
const BETWEEN_SONGS: Duration = Duration::from_millis(1500);

/// Everything the picture depends on.
#[derive(PartialEq)]
struct Drawn {
    song: Song,
    cover: Option<u64>,
    hovered: Option<Button>,
    /// In whole seconds.
    progress: Option<Progress>,
    look: Look,
    dpi: i32,
    area: RECT,
}

struct Open {
    /// The capsule it grows from, and where the bar ends below it.
    from: RECT,
    bar_bottom: i32,
    since: Instant,
    closing: Option<Instant>,
    hovered: Option<Button>,
    was_down: bool,
    /// When there was last a song.
    heard: Instant,
    drawn: Option<Drawn>,
    /// The size the blur was last cut to; `None` while there is no blur.
    blurred: Option<SIZE>,
}

pub struct Island {
    surface: Surface,
    open: Option<Open>,
}

impl Island {
    pub fn create(owner: HWND) -> Result<Self> {
        Ok(Self {
            surface: card_window::create_popup(owner)?,
            open: None,
        })
    }

    pub fn window(&self) -> HWND {
        self.surface.paint
    }

    pub fn is_open(&self) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.closing.is_none())
    }

    /// Opens it from the capsule, or closes it. `tick` does the drawing.
    pub fn toggle(&mut self, capsule: RECT, bar_bottom: i32) {
        if self.is_open() {
            self.close();
        } else {
            self.open = Some(Open {
                from: capsule,
                bar_bottom,
                since: Instant::now(),
                closing: None,
                hovered: None,
                was_down: is_any_button_down(),
                heard: Instant::now(),
                drawn: None,
                // Not a real size, so that a blur left from the last time is dealt with.
                blurred: Some(SIZE::default()),
            });
        }
    }

    fn close(&mut self) {
        if let Some(open) = &mut self.open {
            open.closing.get_or_insert_with(Instant::now);
        }
    }

    /// Without the way back, for when the bar itself goes.
    pub fn hide(&mut self) {
        self.open = None;
        self.surface.hide();
    }

    /// Returns a button that was clicked.
    pub fn handle(&mut self, message: Message, playing: &Playing, dpi: i32) -> Option<Button> {
        let open = self.open.as_mut().filter(|open| open.closing.is_none())?;
        let has_progress = playing.timeline.is_some();
        let hit = island::button_at(message.x, message.y, dpi, has_progress);
        let usable = hit.filter(|b| playing.song.as_ref().is_some_and(|s| s.allows(*b)));
        open.hovered = usable.filter(|_| message.event != Event::Leave);
        usable.filter(|_| message.event == Event::Up)
    }

    /// Looks at the mouse and draws what changed. Returns when to be called again, or `None`
    /// once there is nothing on the screen.
    pub fn tick(&mut self, playing: &Playing, look: Look, dpi: i32) -> Option<Duration> {
        let now = Instant::now();
        let open = self.open.as_mut()?;
        let Some(song) = &playing.song else {
            if now - open.heard < BETWEEN_SONGS {
                return Some(STANDING);
            }
            self.hide();
            return None;
        };
        open.heard = now;
        let progress = playing.timeline.map(|timeline| {
            let at = timeline.at(now, song.is_playing);
            (Duration::from_secs(at.as_secs()), timeline.length)
        });
        let size = island::size(dpi, progress.is_some());
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let target = island::place(open.from, open.bar_bottom, size, dpi, screen_width);

        let is_down = is_any_button_down();
        if is_down && !open.was_down && open.closing.is_none() {
            let mut mouse = POINT::default();
            _ = unsafe { GetCursorPos(&mut mouse) };
            if !contains(target, mouse) && !contains(open.from, mouse) {
                open.closing = Some(now);
            }
        }
        open.was_down = is_down;

        let share = |since: Instant, all: Duration| (now - since).as_secs_f32() / all.as_secs_f32();
        let t = match open.closing {
            Some(closing) => 1.0 - share(closing, CLOSING),
            None => share(open.since, OPENING),
        };
        if open.closing.is_some() && t <= 0.0 {
            self.hide();
            return None;
        }
        let is_moving = open.closing.is_some() || t < 1.0;
        let p = island::ease(t);
        let area = island::grow(open.from, target, p);
        let wanted = Drawn {
            song: song.clone(),
            cover: playing.cover.as_ref().map(|c| c.id),
            hovered: open.hovered,
            progress,
            look,
            dpi,
            area,
        };
        if open.drawn.as_ref() != Some(&wanted) {
            let shown = Shown {
                song,
                cover: playing.cover.as_deref(),
                hovered: open.hovered,
                progress,
            };
            let size = SIZE {
                cx: area.right - area.left,
                cy: area.bottom - area.top,
            };
            let round = (open.from.bottom - open.from.top) / 2;
            let radius = island::between(round, RADIUS * dpi / 96, p);
            // The text and cover come once there is some room for them.
            let fade = (p - 0.5) * 2.0;
            // A failed paint is retried with the next change.
            if let Ok(content) = island::content(&shown, look, dpi) {
                let canvas = island::compose(&content, size, radius, look, fade);
                let position = POINT {
                    x: area.left,
                    y: area.top,
                };
                // The blur can't keep up with a moving shape, so it comes when it stands.
                let blurred = (look.is_blurred() && !is_moving).then_some(size);
                let is_new_blur = blurred != open.blurred;
                if self.surface.draw(position, &canvas).is_ok() {
                    if is_new_blur {
                        let whole = [Pill {
                            left: 0,
                            top: 0,
                            right: size.cx,
                            bottom: size.cy,
                        }];
                        if self
                            .surface
                            .set_blur(blurred.is_some(), size, &whole, radius)
                            .is_ok()
                        {
                            open.blurred = blurred;
                        }
                    }
                    if is_new_blur || !self.surface.is_shown() {
                        _ = self.surface.place(HWND_TOPMOST, position);
                    }
                    open.drawn = Some(wanted);
                }
            }
        }
        Some(if is_moving { MOVING } else { STANDING })
    }
}

fn contains(area: RECT, p: POINT) -> bool {
    (area.left..area.right).contains(&p.x) && (area.top..area.bottom).contains(&p.y)
}

fn is_any_button_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .iter()
        .any(|button| unsafe { GetAsyncKeyState(button.0 as i32) } < 0)
}
