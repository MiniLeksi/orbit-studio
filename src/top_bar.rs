//! The bar along the top of the screen. It reserves its space the way the taskbar does, so
//! maximized windows start below it.

use windows::Win32::Foundation::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::active_app::ActiveApp;
use crate::canvas::{Canvas, Font};
use crate::clock::Clock;
use crate::layout::Pill;
use crate::look::{Color, Look};
use crate::surface::Surface;
use crate::system_load::{Load, LoadMeter};

/// Explorer tells the owner window about changes to the reserved space with this message.
pub const MESSAGE: u32 = WM_APP + 6;
const HEIGHT: i32 = 28;
const FONT_SIZE: i32 = 12;

#[derive(Clone, PartialEq, Debug)]
struct Content {
    app: String,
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
            surface: Surface::create(w!("Orbit Studio top bar"), false)?,
            active_app: ActiveApp::default(),
            clock: Clock::new(),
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

    /// Needs a steady rhythm: over a very short time the processor looks either idle or full.
    pub fn measure_load(&mut self) {
        self.load = self.load_meter.measure().or(self.load);
    }

    /// Redraws only when something visible changed.
    pub fn show(&mut self, look: Look) -> Result<()> {
        let content = Content {
            app: self.active_app.name().to_owned(),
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
    cpu: Slot,
    memory: Slot,
    clock: Slot,
}

/// CPU, memory and clock line up from the right; the app name on the left gives way to them.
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
    Slots {
        app: Slot {
            x: margin,
            width: widths.app.min(cpu.x - gap - margin).max(0),
        },
        cpu,
        memory,
        clock,
    }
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

    #[test]
    fn parts_never_overlap_or_leave_the_bar() {
        for dpi in [96, 120, 144] {
            for app in [0, 80, 400, 5000] {
                let widths = Widths {
                    bar: 1280,
                    app,
                    cpu: 60,
                    memory: 90,
                    clock: 130,
                };
                let Slots {
                    app: name,
                    cpu,
                    memory,
                    clock,
                } = arrange(widths, dpi);
                assert!(name.width <= app);
                for pair in [name, cpu, memory, clock].windows(2) {
                    assert!(pair[0].x + pair[0].width < pair[1].x, "{app} at {dpi}");
                }
                assert!(clock.x + clock.width < widths.bar);
            }
        }
    }

    #[test]
    fn text_contrasts_with_the_bar() {
        assert!(text_color(Color::new(0xFF, 0xF0, 0xC0)).red < 0x40);
        assert!(text_color(Color::new(0x2D, 0x10, 0x60)).red > 0xC0);
    }
}
