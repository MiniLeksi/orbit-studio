//! The pills behind the transparent taskbar.

use windows::Win32::Foundation::*;
use windows::core::{Result, w};

use crate::canvas::Canvas;
use crate::layout::Layout;
use crate::look::Look;
use crate::surface::Surface;

pub struct Backdrop {
    surface: Surface,
    look: Look,
    drawn: Option<(SIZE, Layout, Look)>,
    position: POINT,
}

impl Backdrop {
    pub fn create(look: Look) -> Result<Self> {
        Ok(Self {
            surface: Surface::create(w!("Orbit Studio dock"), None)?,
            look,
            drawn: None,
            position: POINT::default(),
        })
    }

    /// Takes effect at the next `follow`.
    pub fn set_look(&mut self, look: Look) {
        self.look = look;
    }

    pub fn hide(&mut self) {
        self.surface.hide();
    }

    pub fn follow(&mut self, taskbar: HWND, bar: &RECT, layout: &Layout) -> Result<()> {
        let position = POINT {
            x: bar.left,
            y: bar.top,
        };
        let size = SIZE {
            cx: bar.right - bar.left,
            cy: bar.bottom - bar.top,
        };
        if size.cx <= 0 || size.cy <= 0 {
            return Ok(());
        }
        let wanted = Some((size, layout.clone(), self.look));
        let redraw = self.drawn != wanted;
        if redraw {
            let mut canvas = Canvas::new(size.cx, size.cy);
            canvas.fill(&layout.pills, layout.radius, self.look);
            self.surface.draw(position, &canvas)?;
            let blurred = self.look.is_blurred();
            self.surface
                .set_blur(blurred, size, &layout.pills, layout.radius)?;
            self.drawn = wanted;
        }
        let in_place = self.position == position && self.surface.is_behind(taskbar);
        if redraw || !self.surface.is_shown() || !in_place {
            self.surface.place(taskbar, position)?;
            self.position = position;
        }
        Ok(())
    }
}
