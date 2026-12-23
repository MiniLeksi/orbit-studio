//! The bar along the top of the screen. It reserves its space the way the taskbar does, so
//! maximized windows start below it.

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
use crate::look::{Color, Look};
use crate::media::{Button, Media, Song};
use crate::surface::Surface;
use crate::system_load::{Load, LoadMeter};

/// Explorer tells the owner window about changes to the reserved space with this message.
pub const MESSAGE: u32 = WM_APP + 6;
const HEIGHT: i32 = 28;
const FONT_SIZE: i32 = 12;
const SYMBOL_SIZE: i32 = 11;

#[derive(Clone, PartialEq, Debug)]
struct Content {
    app: String,
    song: Option<Song>,
    /// The button under the mouse.
    hovered: Option<Button>,
    /// `None` until the first measurement.
    load: Option<Load>,
    clock: String,
    ground: Ground,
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
    media: Media,
    hovered: Option<Button>,
    /// Where the music was drawn last, to know what a click hits.
    music: Option<MusicSlots>,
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
            media: Media::start(owner),
            hovered: None,
            music: None,
            load_meter: LoadMeter::new(),
            load: None,
            is_reserved: false,
            area: RECT::default(),
            background: None,
            drawn: None,
        })
    }

    fn dpi(&self) -> i32 {
        unsafe { GetDpiForWindow(self.surface.paint) as i32 }
    }

    /// Asks Explorer for the space if we don't have it. Fails while Explorer isn't running, so
    /// it is called again later.
    pub fn reserve(&mut self) {
        if !self.is_reserved {
            self.is_reserved = self.appbar(ABM_NEW, RECT::default()).0 != 0;
            self.claim_area();
        }
    }

    /// A new Explorer knows nothing about our space.
    pub fn explorer_restarted(&mut self) {
        self.is_reserved = false;
        self.reserve();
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

    /// Reacts to the mouse; `x` counts from the left end of the bar.
    pub fn mouse(&mut self, message: u32, x: i32) {
        let hit = self.music.and_then(|music| music.button_at(x));
        let song = self.drawn.as_ref().and_then(|d| d.song.as_ref());
        let usable = hit.filter(|b| song.is_some_and(|s| s.allows(*b)));
        self.hovered = usable.filter(|_| message != WM_MOUSELEAVE);
        if message == WM_LBUTTONUP
            && let Some(button) = usable
        {
            self.media.press(button);
        }
    }

    /// Needs a steady rhythm: over a very short time the processor looks either idle or full.
    pub fn measure_load(&mut self) {
        self.load = self.load_meter.measure().or(self.load);
    }

    /// Redraws only when something visible changed.
    pub fn show(&mut self, look: Look) -> Result<()> {
        let content = Content {
            app: self.active_app.name().to_owned(),
            song: self.media.song(),
            hovered: self.hovered,
            load: self.load,
            clock: self.clock.text(),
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
        let (cpu, memory) = content.load.map_or_else(Default::default, |load| {
            (
                format!("CPU {}%", load.cpu),
                format!("Memory {}%", load.memory),
            )
        });
        let widths = Widths {
            bar: canvas.width,
            app: bold.width(&content.app),
            song: content.song.as_ref().map(|s| normal.width(&s.text())),
            // Room for the widest number, so nothing moves when the numbers change.
            cpu: normal.width("CPU 100%"),
            memory: normal.width("Memory 100%"),
            clock: normal.width(&content.clock),
        };
        let slots = arrange(widths, dpi);
        let color = text_color(look.color);
        for (text, font, slot) in [
            (&content.app, &bold, slots.app),
            (&cpu, &normal, slots.cpu),
            (&memory, &normal, slots.memory),
            (&content.clock, &normal, slots.clock),
        ] {
            canvas.text(text, font, slot.x, slot.width, color)?;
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
    let color = text_color(look.color);
    for (button, slot) in Button::ALL.into_iter().zip(music.buttons) {
        if content.hovered == Some(button) {
            let area = Pill {
                left: slot.x,
                top: px(3),
                right: slot.x + slot.width,
                bottom: canvas.height - px(3),
            };
            canvas.highlight(&area, px(5), color, 20);
        }
        let symbol = match button {
            Button::Previous => "\u{E892}",
            Button::PlayPause if song.is_playing => "\u{E769}",
            Button::PlayPause => "\u{E768}",
            Button::Next => "\u{E893}",
        };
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
        if self.is_reserved {
            self.appbar(ABM_REMOVE, RECT::default());
        }
    }
}

#[derive(Clone, Copy)]
struct Widths {
    bar: i32,
    app: i32,
    /// `None` while nothing plays.
    song: Option<i32>,
    cpu: i32,
    memory: i32,
    clock: i32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Slot {
    x: i32,
    width: i32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Slots {
    app: Slot,
    music: Option<MusicSlots>,
    cpu: Slot,
    memory: Slot,
    clock: Slot,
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

/// CPU, memory and clock line up from the right. The music sits in the middle of the screen, or
/// as close to it as the others allow. The app name on the left gives way when music plays.
fn arrange(widths: Widths, dpi: i32) -> Slots {
    let px = |v: i32| v * dpi / 96;
    let (margin, gap) = (px(14), px(20));
    let before = |right: i32, width: i32| Slot {
        x: right - width,
        width,
    };
    let clock = before(widths.bar - margin, widths.clock);
    let memory = before(clock.x - gap, widths.memory);
    let cpu = before(memory.x - gap, widths.cpu);
    let limit = if widths.song.is_some() {
        widths.bar / 4
    } else {
        cpu.x - gap - margin
    };
    let app = Slot {
        x: margin,
        width: widths.app.min(limit).max(0),
    };
    let (from, to) = (app.x + app.width + gap, cpu.x - gap);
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

fn text_color(background: Color) -> Color {
    if background.is_light() {
        Color::new(0x1A, 0x1A, 0x1A)
    } else {
        Color::new(0xFF, 0xFF, 0xFF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(bar: i32, app: i32, song: Option<i32>) -> Widths {
        Widths {
            bar,
            app,
            song,
            cpu: 60,
            memory: 90,
            clock: 130,
        }
    }

    #[test]
    fn parts_never_overlap_or_leave_the_bar() {
        for dpi in [96, 120, 144] {
            for bar in [800, 1280, 2560] {
                for app in [0, 80, 400, 5000] {
                    for song in [None, Some(10), Some(200), Some(5000)] {
                        let slots = arrange(widths(bar, app, song), dpi);
                        let mut order = vec![slots.app];
                        if let Some(music) = slots.music {
                            order.extend(music.buttons);
                            order.push(music.text);
                        }
                        order.extend([slots.cpu, slots.memory, slots.clock]);
                        for pair in order.windows(2) {
                            let end = pair[0].x + pair[0].width;
                            assert!(end <= pair[1].x, "{bar} {app} {song:?} at {dpi}");
                        }
                        assert!(slots.app.width <= app);
                        assert!(slots.clock.x + slots.clock.width < bar);
                    }
                }
            }
        }
    }

    #[test]
    fn music_is_centered_when_there_is_room_and_only_shown_with_a_song() {
        let music = arrange(widths(2560, 100, Some(200)), 96).music.unwrap();
        let end = music.text.x + music.text.width;
        assert!((music.buttons[0].x + end - 2560).abs() <= 1);
        assert_eq!(arrange(widths(2560, 100, None), 96).music, None);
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

    #[test]
    fn text_contrasts_with_the_bar() {
        assert!(text_color(Color::new(0xFF, 0xF0, 0xC0)).red < 0x40);
        assert!(text_color(Color::new(0x2D, 0x10, 0x60)).red > 0xC0);
    }
}
