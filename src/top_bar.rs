//! The bar along the top of the screen. It reserves its space the way the taskbar does, so
//! maximized windows start below it.

use std::ops::Range;

use windows::Win32::Foundation::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::active_app::ActiveApp;
use crate::canvas::{Canvas, Font};
use crate::clock::Clock;
use crate::layout::Pill;
use crate::look::Look;
use crate::media::{Button, Song};
use crate::parts::{Part, Parts};
use crate::surface::Surface;
use crate::system_load::{Load, LoadMeter};

/// Explorer tells the owner window about changes to the reserved space with this message.
pub const MESSAGE: u32 = WM_APP + 6;
const HEIGHT: i32 = 28;
const FONT_SIZE: i32 = 12;
const SYMBOL_SIZE: i32 = 11;
/// Room around the date that reacts to the mouse too.
const DATE_PADDING: i32 = 8;

#[derive(Clone, PartialEq, Debug)]
struct Content {
    /// Like the other texts: `None` when switched off.
    app: Option<String>,
    song: Option<Song>,
    /// What a click would do where the mouse is.
    hovered: Option<Click>,
    /// Empty until the first measurement, but the room is already kept.
    cpu: Option<String>,
    memory: Option<String>,
    clock: Option<String>,
    ground: Ground,
}

/// What a click in the bar asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Click {
    Music(Button),
    /// The date and clock.
    Calendar,
}

/// What the painted background depends on. It rarely changes, unlike the text.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Ground {
    look: Look,
    area: RECT,
    dpi: i32,
}

pub struct TopBar {
    owner: HWND,
    surface: Surface,
    active_app: ActiveApp,
    clock: Clock,
    hovered: Option<Click>,
    /// Where the music was drawn last, to know what a click hits.
    music: Option<MusicSlots>,
    /// The columns where a click opens the calendar, as drawn last.
    calendar: Option<Range<i32>>,
    load_meter: LoadMeter,
    load: Option<Load>,
    is_reserved: bool,
    area: RECT,
    background: Option<(Ground, Canvas)>,
    drawn: Option<Content>,
}

impl TopBar {
    pub fn create(owner: HWND) -> Result<Self> {
        Ok(Self {
            owner,
            surface: Surface::create(w!("Orbit Studio top bar"), Some(owner))?,
            active_app: ActiveApp::new(),
            clock: Clock::new(),
            hovered: None,
            music: None,
            calendar: None,
            load_meter: LoadMeter::new(),
            load: None,
            is_reserved: false,
            area: RECT::default(),
            background: None,
            drawn: None,
        })
    }

    pub fn dpi(&self) -> i32 {
        unsafe { GetDpiForWindow(self.surface.paint) as i32 }
    }

    /// Asks Explorer for the space if we don't have it. Fails while Explorer isn't running, so
    /// it is called again later.
    pub fn reserve(&mut self) {
        if !self.is_reserved {
            self.is_reserved = self.appbar(ABM_NEW, RECT::default()).0 != 0;
            // Whatever we had before, a new registration starts without any space.
            self.area = RECT::default();
            self.claim_area();
        }
    }

    /// Gives the space back. Also right after Explorer announces itself: a new one knows nothing
    /// about our space, but it sends the same message without having restarted, and then the old
    /// registration would block a new one.
    pub fn release(&mut self) {
        self.surface.hide();
        if self.is_reserved {
            self.appbar(ABM_REMOVE, RECT::default());
            self.is_reserved = false;
        }
    }

    /// Also called when the screen or another bar changed.
    pub fn claim_area(&mut self) {
        let height = HEIGHT * self.dpi() / 96;
        let mut wanted = RECT {
            left: 0,
            top: 0,
            right: unsafe { GetSystemMetrics(SM_CXSCREEN) },
            bottom: height,
        };
        if self.is_reserved {
            // Explorer moves the area down if another bar is already at the top.
            wanted.top = self.appbar(ABM_QUERYPOS, wanted).1.top;
            wanted.bottom = wanted.top + height;
            // Claiming the same area again would announce another change, without end.
            if wanted != self.area {
                self.appbar(ABM_SETPOS, wanted);
            }
        }
        self.area = wanted;
    }

    /// Where the bar covers other windows, or `None` while it has no space of its own.
    pub fn reserved_area(&self) -> Option<RECT> {
        self.is_reserved.then_some(self.area)
    }

    fn appbar(&self, message: u32, area: RECT) -> (usize, RECT) {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.owner,
            uCallbackMessage: MESSAGE,
            uEdge: ABE_TOP,
            rc: area,
            ..Default::default()
        };
        let result = unsafe { SHAppBarMessage(message, &mut data) };
        (result, data.rc)
    }

    pub fn hide(&mut self) {
        self.surface.hide();
    }

    /// Reacts to the mouse; `x` counts from the left end of the bar. Returns what was clicked.
    pub fn mouse(&mut self, message: u32, x: i32) -> Option<Click> {
        let hit = self.music.and_then(|music| music.button_at(x));
        let song = self.drawn.as_ref().and_then(|d| d.song.as_ref());
        let button = hit.filter(|b| song.is_some_and(|s| s.allows(*b)));
        let is_on_date = self.calendar.as_ref().is_some_and(|c| c.contains(&x));
        let usable = button
            .map(Click::Music)
            .or(is_on_date.then_some(Click::Calendar));
        self.hovered = usable.filter(|_| message != WM_MOUSELEAVE);
        usable.filter(|_| message == WM_LBUTTONUP)
    }

    /// Where something opened from the date belongs: under the right end of the bar.
    pub fn under_date(&self) -> POINT {
        POINT {
            x: self.area.right,
            y: self.area.bottom,
        }
    }

    /// Needs a steady rhythm: over a very short time the processor looks either idle or full.
    pub fn measure_load(&mut self) {
        self.load = self.load_meter.measure().or(self.load);
    }

    /// Redraws only when something visible changed.
    pub fn show(&mut self, look: Look, parts: Parts, song: Option<Song>) -> Result<()> {
        let percent = |part: Part, value: fn(&Load) -> u8| {
            let text = |load| format!("{} {}%", part.label(), value(load));
            let measured = self.load.as_ref().map(text);
            parts.shows(part).then(|| measured.unwrap_or_default())
        };
        let (cpu, memory) = (
            percent(Part::Cpu, |load| load.cpu),
            percent(Part::Memory, |load| load.memory),
        );
        let app_name = parts.shows(Part::AppName);
        let content = Content {
            app: app_name.then(|| self.active_app.name().to_owned()),
            song: song.filter(|_| parts.shows(Part::Music)),
            hovered: self.hovered,
            cpu,
            memory,
            clock: parts.shows(Part::Clock).then(|| self.clock.text()),
            ground: Ground {
                look,
                area: self.area,
                dpi: self.dpi(),
            },
        };
        let is_new = self.drawn.as_ref() != Some(&content);
        if is_new {
            self.draw(&content)?;
        }
        if is_new || !self.surface.is_shown() {
            let position = POINT {
                x: self.area.left,
                y: self.area.top,
            };
            self.surface.place(HWND_TOPMOST, position)?;
        }
        self.drawn = Some(content);
        Ok(())
    }

    fn draw(&mut self, content: &Content) -> Result<()> {
        let Ground { look, area, dpi } = content.ground;
        let mut canvas = self.background(content.ground)?;

        let font_size = FONT_SIZE * dpi / 96;
        let (bold, normal) = (Font::new(font_size, true), Font::new(font_size, false));
        let widths = Widths {
            bar: canvas.width,
            app: content.app.as_ref().map(|t| bold.width(t)),
            song: content.song.as_ref().map(|s| normal.width(&s.text())),
            // Room for the widest number, so nothing moves when the numbers change.
            cpu: content.cpu.as_ref().map(|_| normal.width("CPU 100%")),
            memory: content.memory.as_ref().map(|_| normal.width("Memory 100%")),
            clock: content.clock.as_ref().map(|t| normal.width(t)),
        };
        let slots = arrange(widths, dpi);
        let color = look.color.contrast();
        self.calendar = slots.clock.map(|slot| around_date(slot, canvas.width, dpi));
        if content.hovered == Some(Click::Calendar)
            && let Some(slot) = slots.clock
        {
            let px = |v: i32| v * dpi / 96;
            let area = Pill {
                left: slot.x - px(DATE_PADDING),
                top: px(3),
                right: slot.x + slot.width + px(DATE_PADDING),
                bottom: canvas.height - px(3),
            };
            canvas.highlight(&area, px(5), color, 20);
        }
        for (text, font, slot) in [
            (&content.app, &bold, slots.app),
            (&content.cpu, &normal, slots.cpu),
            (&content.memory, &normal, slots.memory),
            (&content.clock, &normal, slots.clock),
        ] {
            if let (Some(text), Some(slot)) = (text, slot) {
                canvas.text(text, font, slot.x, slot.width, color)?;
            }
        }
        if let (Some(song), Some(music)) = (&content.song, &slots.music) {
            let place = music.text;
            canvas.text(&song.text(), &normal, place.x, place.width, color)?;
            draw_buttons(&mut canvas, content, song, music)?;
        }
        self.music = slots.music;
        let position = POINT {
            x: area.left,
            y: area.top,
        };
        self.surface.draw(position, &canvas)
    }

    /// An empty bar to write on, painted anew only when its look or size changed.
    fn background(&mut self, ground: Ground) -> Result<Canvas> {
        if let Some((painted, canvas)) = &self.background
            && *painted == ground
        {
            return Ok(canvas.clone());
        }
        let area = ground.area;
        let size = SIZE {
            cx: area.right - area.left,
            cy: area.bottom - area.top,
        };
        let whole = [Pill {
            left: 0,
            top: 0,
            right: size.cx,
            bottom: size.cy,
        }];
        let mut canvas = Canvas::new(size.cx, size.cy);
        canvas.fill(&whole, 0, ground.look);
        self.surface
            .set_blur(ground.look.is_blurred(), size, &whole, 0)?;
        self.background = Some((ground, canvas.clone()));
        Ok(canvas)
    }
}

fn draw_buttons(
    canvas: &mut Canvas,
    content: &Content,
    song: &Song,
    music: &MusicSlots,
) -> Result<()> {
    let Ground { look, dpi, .. } = content.ground;
    let px = |v: i32| v * dpi / 96;
    let symbols = Font::symbols(px(SYMBOL_SIZE));
    let color = look.color.contrast();
    for (button, slot) in Button::ALL.into_iter().zip(music.buttons) {
        if content.hovered == Some(Click::Music(button)) {
            let area = Pill {
                left: slot.x,
                top: px(3),
                right: slot.x + slot.width,
                bottom: canvas.height - px(3),
            };
            canvas.highlight(&area, px(5), color, 20);
        }
        let symbol = button.symbol(song.is_playing);
        let shade = if song.allows(button) {
            color
        } else {
            color.mix(look.color, 60)
        };
        let width = symbols.width(symbol);
        canvas.text(
            symbol,
            &symbols,
            slot.x + (slot.width - width) / 2,
            width,
            shade,
        )?;
    }
    Ok(())
}

impl Drop for TopBar {
    fn drop(&mut self) {
        self.release();
    }
}

/// `None` for a part that isn't shown.
#[derive(Clone, Copy)]
struct Widths {
    bar: i32,
    app: Option<i32>,
    song: Option<i32>,
    cpu: Option<i32>,
    memory: Option<i32>,
    clock: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Slot {
    x: i32,
    width: i32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Slots {
    app: Option<Slot>,
    music: Option<MusicSlots>,
    cpu: Option<Slot>,
    memory: Option<Slot>,
    clock: Option<Slot>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct MusicSlots {
    buttons: [Slot; 3],
    text: Slot,
}

impl MusicSlots {
    fn button_at(&self, x: i32) -> Option<Button> {
        let hit = |slot: &Slot| (slot.x..slot.x + slot.width).contains(&x);
        let index = self.buttons.iter().position(hit)?;
        Some(Button::ALL[index])
    }
}

/// Up to the very end of the bar, so that a click in the corner of the screen counts.
fn around_date(date: Slot, bar: i32, dpi: i32) -> Range<i32> {
    date.x - DATE_PADDING * dpi / 96..bar
}

/// CPU, memory and clock line up from the right. The music sits in the middle of the screen, or
/// as close to it as the others allow. The app name on the left gives way when music plays.
fn arrange(widths: Widths, dpi: i32) -> Slots {
    let px = |v: i32| v * dpi / 96;
    let (margin, gap) = (px(14), px(20));
    // Where the next part from the right may end.
    let mut to = widths.bar - margin;
    let mut from_right = |width: Option<i32>| {
        width.map(|width| {
            let slot = Slot {
                x: to - width,
                width,
            };
            to = slot.x - gap;
            slot
        })
    };
    let clock = from_right(widths.clock);
    let memory = from_right(widths.memory);
    let cpu = from_right(widths.cpu);

    let limit = if widths.song.is_some() {
        widths.bar / 4
    } else {
        to - margin
    };
    let app = widths.app.map(|width| Slot {
        x: margin,
        width: width.min(limit).max(0),
    });
    let from = app.map_or(margin, |app| app.x + app.width + gap);
    let music = widths
        .song
        .and_then(|song| arrange_music(widths.bar, from, to, song, dpi));
    Slots {
        app,
        music,
        cpu,
        memory,
        clock,
    }
}

/// `None` when there is too little room between `from` and `to` to read anything.
fn arrange_music(bar: i32, from: i32, to: i32, song: i32, dpi: i32) -> Option<MusicSlots> {
    let px = |v: i32| v * dpi / 96;
    let (button, gap) = (px(28), px(8));
    let around = 3 * button + gap;
    let room = to - from - around;
    if room < px(60) {
        return None;
    }
    let text = song.min(px(360)).min(room);
    let width = around + text;
    let x = ((bar - width) / 2).clamp(from, to - width);
    Some(MusicSlots {
        buttons: [0, 1, 2].map(|i| Slot {
            x: x + i * button,
            width: button,
        }),
        text: Slot {
            x: x + around,
            width: text,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(bar: i32, app: i32, song: Option<i32>) -> Widths {
        Widths {
            bar,
            app: Some(app),
            song,
            cpu: Some(60),
            memory: Some(90),
            clock: Some(130),
        }
    }

    fn assert_valid(widths: Widths, dpi: i32) {
        let slots = arrange(widths, dpi);
        let mut order: Vec<Slot> = slots.app.into_iter().collect();
        if let Some(music) = slots.music {
            order.extend(music.buttons);
            order.push(music.text);
        }
        order.extend([slots.cpu, slots.memory, slots.clock].into_iter().flatten());
        for pair in order.windows(2) {
            let end = pair[0].x + pair[0].width;
            assert!(end <= pair[1].x, "{} {:?} at {dpi}", widths.bar, widths.app);
        }
        assert!(order.iter().all(|s| s.x > 0 && s.width >= 0));
        assert!(order.iter().all(|s| s.x + s.width < widths.bar));
    }

    #[test]
    fn every_switch_combination_gives_a_valid_layout() {
        for parts in Parts::every_combination() {
            for (dpi, bar) in [(96, 800), (96, 2560), (120, 1280), (144, 800), (144, 2560)] {
                for app in [0, 80, 400, 5000] {
                    for song in [None, Some(10), Some(200), Some(5000)] {
                        let all = widths(bar, app, song);
                        let only =
                            |part: Part, width: Option<i32>| width.filter(|_| parts.shows(part));
                        let shown = Widths {
                            bar,
                            app: only(Part::AppName, all.app),
                            song: only(Part::Music, all.song),
                            cpu: only(Part::Cpu, all.cpu),
                            memory: only(Part::Memory, all.memory),
                            clock: only(Part::Clock, all.clock),
                        };
                        assert_valid(shown, dpi);
                        let slots = arrange(shown, dpi);
                        assert_eq!(slots.cpu.is_some(), parts.shows(Part::Cpu));
                        assert_eq!(slots.clock.is_some(), parts.shows(Part::Clock));
                        assert!(slots.music.is_none() || parts.shows(Part::Music));
                    }
                }
            }
        }
    }

    #[test]
    fn parts_move_up_to_the_right_edge_when_others_are_off() {
        let all = arrange(widths(2560, 100, None), 96);
        let without_clock = Widths {
            clock: None,
            ..widths(2560, 100, None)
        };
        let end = |slot: Option<Slot>| slot.map(|s| s.x + s.width);
        assert_eq!(end(arrange(without_clock, 96).memory), end(all.clock));
    }

    #[test]
    fn music_is_centered_when_there_is_room_and_only_shown_with_a_song() {
        let music = arrange(widths(2560, 100, Some(200)), 96).music.unwrap();
        let end = music.text.x + music.text.width;
        assert!((music.buttons[0].x + end - 2560).abs() <= 1);
        assert_eq!(arrange(widths(2560, 100, None), 96).music, None);
    }

    #[test]
    fn the_date_reacts_up_to_the_corner_and_not_over_its_neighbor() {
        for dpi in [96, 120, 192] {
            let slots = arrange(widths(2560, 100, Some(200)), dpi);
            let date = around_date(slots.clock.unwrap(), 2560, dpi);
            let memory = slots.memory.unwrap();
            assert!(date.contains(&2559) && date.contains(&slots.clock.unwrap().x));
            assert!(date.start >= memory.x + memory.width);
        }
    }

    #[test]
    fn clicks_hit_the_button_that_is_drawn_there() {
        let music = arrange(widths(2560, 100, Some(200)), 120).music.unwrap();
        for (button, slot) in Button::ALL.into_iter().zip(music.buttons) {
            assert_eq!(music.button_at(slot.x), Some(button));
            assert_eq!(music.button_at(slot.x + slot.width - 1), Some(button));
        }
        assert_eq!(music.button_at(music.buttons[0].x - 1), None);
        assert_eq!(music.button_at(music.text.x), None);
    }
}
