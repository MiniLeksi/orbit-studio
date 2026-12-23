//! The desktop cards: which there are, where they are, and what the mouse does to them.

use std::io;

use windows::Win32::Foundation::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::canvas::{Canvas, Font};
use crate::card_window::{self, Event, Message, keep_above_desktop};
use crate::layout::Pill;
use crate::look::{Look, Style};
use crate::note::{self, Edit, Note};
use crate::recovery;
use crate::surface::Surface;
use crate::widget_store::{Card, Kind, Store};

/// Sizes at 100% scaling.
const NOTE: SIZE = SIZE { cx: 230, cy: 210 };
const STRIP: i32 = 26;
const MARGIN: i32 = 12;
const RADIUS: i32 = 14;
const GAP: i32 = 16;
/// A hand that clicks moves a little too.
const DRAG_FROM: i32 = 4;

pub struct Widgets {
    owner: HWND,
    store: Store,
    /// `None` until the list was read. It must not be replaced before that.
    cards: Option<Vec<CardWindow>>,
    drag: Option<Drag>,
    /// The list on disk is older than the cards; tried again with every `show`.
    is_unsaved: bool,
    /// Cards whose files go once the list no longer names them.
    removed: Vec<Card>,
}

struct Drag {
    card: HWND,
    /// From the corner of the card to the mouse.
    grip: POINT,
    from: POINT,
    is_moving: bool,
}

impl Widgets {
    pub fn new(owner: HWND) -> Self {
        Self {
            owner,
            store: Store::new(recovery::data_folder().join("widgets")),
            cards: None,
            drag: None,
            is_unsaved: false,
            removed: vec![],
        }
    }

    /// Brings every card up to date; without cards it does nothing. `area` is the free part of
    /// the screen.
    pub fn show(&mut self, area: RECT) {
        self.load();
        if self.is_unsaved {
            self.save_list();
        }
        let dragged = self.drag.as_ref().map(|d| d.card);
        let cards = self.cards.as_deref_mut().unwrap_or_default();
        if cards.is_empty() {
            return;
        }
        for card in &mut *cards {
            // A failed paint is tried again with the next change, or by the safety timer.
            _ = card.draw();
            if dragged != Some(card.surface.paint) {
                let wanted = POINT {
                    x: card.card.x,
                    y: card.card.y,
                };
                card.move_to(keep_inside(wanted, card.size, area));
            }
        }
        let windows: Vec<HWND> = cards.iter().flat_map(CardWindow::windows).collect();
        keep_above_desktop(&windows, |front| {
            for card in &mut *cards {
                _ = card.place(front);
            }
        });
    }

    fn load(&mut self) {
        if self.cards.is_none()
            && let Ok(cards) = self.store.load()
        {
            let open = |card| CardWindow::create(self.owner, card, &self.store).ok();
            self.cards = Some(cards.into_iter().filter_map(open).collect());
        }
    }

    fn find(&mut self, window: HWND) -> Option<&mut CardWindow> {
        let mut cards = self.cards.iter_mut().flatten();
        cards.find(|c| c.surface.paint == window)
    }

    pub fn kind(&mut self, window: HWND) -> Option<Kind> {
        self.find(window).map(|c| c.card.kind)
    }

    fn save_list(&mut self) {
        let Some(cards) = &self.cards else { return };
        let cards: Vec<Card> = cards.iter().map(|c| c.card).collect();
        self.is_unsaved = self.store.save(&cards).is_err();
        if !self.is_unsaved {
            let store = &self.store;
            self.removed
                .retain(|card| store.delete_files(*card).is_err());
            self.is_unsaved = !self.removed.is_empty();
        }
    }

    pub fn add_note(&mut self, area: RECT) -> io::Result<()> {
        self.load();
        let Some(cards) = &mut self.cards else {
            return Err(io::ErrorKind::Other.into());
        };
        let known: Vec<Card> = cards.iter().map(|c| c.card).collect();
        let id = self.store.free_id(&known)?;
        // Also shows whether notes can be saved at all, before anything is typed.
        self.store.write_note(id, "")?;
        let kind = Kind::Note;
        let card = Card {
            id,
            kind,
            x: 0,
            y: 0,
        };
        let mut new = CardWindow::create(self.owner, card, &self.store)?;
        new.draw()?;
        let taken: Vec<RECT> = cards.iter().map(CardWindow::rect).collect();
        let place = free_place(&taken, new.size, area, GAP * new.dpi() / 96);
        (new.card.x, new.card.y) = (place.x, place.y);
        let window = new.surface.paint;
        cards.push(new);
        self.save_list();
        self.show(area);
        if let Some(new) = self.find(window) {
            new.note.start_typing();
        }
        Ok(())
    }

    pub fn has_text(&mut self, window: HWND) -> bool {
        let card = self.find(window);
        card.is_some_and(|c| c.is_unreadable || !c.note.text().trim().is_empty())
    }

    pub fn remove(&mut self, window: HWND) {
        let Some(cards) = &mut self.cards else { return };
        if let Some(index) = cards.iter().position(|c| c.surface.paint == window) {
            self.removed.push(cards.remove(index).card);
            self.drag = None;
            self.save_list();
        }
    }

    pub fn edit(&mut self, window: HWND, action: Edit) {
        if let Some(card) = self.find(window) {
            card.note.edit(action);
        }
    }

    pub fn handle(&mut self, message: Message, area: RECT) {
        match message.event {
            Event::Down => self.start_drag(message.card),
            Event::Move => self.move_drag(area),
            Event::Up | Event::Leave => {
                if self.drag.take().is_some_and(|d| d.is_moving) {
                    self.save_list();
                }
            }
            Event::Save => {
                let store = &self.store;
                let mut cards = self.cards.iter_mut().flatten();
                if let Some(card) = cards.find(|c| c.surface.paint == message.card) {
                    card.save_note(store);
                    _ = card.draw();
                }
            }
            Event::Menu => {}
        }
    }

    fn start_drag(&mut self, window: HWND) {
        let from = mouse();
        self.drag = self.find(window).map(|card| Drag {
            card: window,
            grip: POINT {
                x: from.x - card.at.x,
                y: from.y - card.at.y,
            },
            from,
            is_moving: false,
        });
    }

    fn move_drag(&mut self, area: RECT) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let now = mouse();
        let far = (now.x - drag.from.x).abs().max((now.y - drag.from.y).abs());
        if let Some(card) = self.find(drag.card) {
            drag.is_moving |= far >= DRAG_FROM * card.dpi() / 96;
            if drag.is_moving {
                let wanted = POINT {
                    x: now.x - drag.grip.x,
                    y: now.y - drag.grip.y,
                };
                let place = keep_inside(wanted, card.size, area);
                (card.card.x, card.card.y) = (place.x, place.y);
                card.move_to(place);
            }
            self.drag = Some(drag);
        }
    }
}

impl Drop for Widgets {
    fn drop(&mut self) {
        for card in self.cards.iter_mut().flatten() {
            card.save_note(&self.store);
        }
        if self.is_unsaved {
            self.save_list();
        }
    }
}

fn mouse() -> POINT {
    let mut at = POINT::default();
    // Fails only while the screen is locked, when nothing is dragged.
    unsafe { _ = GetCursorPos(&mut at) };
    at
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Drawn {
    dpi: i32,
    is_save_failing: bool,
}

struct CardWindow {
    card: Card,
    surface: Surface,
    note: Note,
    size: SIZE,
    /// Where it is now; `card` has where the user wants it.
    at: POINT,
    drawn: Option<Drawn>,
    is_unreadable: bool,
    is_save_failing: bool,
}

impl CardWindow {
    fn create(owner: HWND, card: Card, store: &Store) -> Result<Self> {
        let surface = card_window::create(owner)?;
        let text = store.read_note(card.id).ok();
        Ok(Self {
            note: Note::create(surface.paint, text.as_deref())?,
            card,
            surface,
            size: SIZE::default(),
            at: POINT::default(),
            drawn: None,
            is_unreadable: text.is_none(),
            is_save_failing: false,
        })
    }

    fn dpi(&self) -> i32 {
        unsafe { GetDpiForWindow(self.surface.paint) as i32 }
    }

    fn windows(&self) -> [HWND; 2] {
        [self.note.window, self.surface.paint]
    }

    fn rect(&self) -> RECT {
        rect_at(self.at, self.size)
    }

    fn save_note(&mut self, store: &Store) {
        if self.note.is_changed() {
            self.is_save_failing = store.write_note(self.card.id, &self.note.text()).is_err();
            if !self.is_save_failing {
                self.note.mark_saved();
            }
        }
    }

    /// Redraws only when something visible changed.
    fn draw(&mut self) -> Result<()> {
        let wanted = Drawn {
            dpi: self.dpi(),
            is_save_failing: self.is_save_failing,
        };
        if self.drawn == Some(wanted) {
            return Ok(());
        }
        let px = |v: i32| v * wanted.dpi / 96;
        self.size = SIZE {
            cx: px(NOTE.cx),
            cy: px(NOTE.cy),
        };
        let mut canvas = Canvas::new(self.size.cx, self.size.cy);
        let whole = Pill {
            left: 0,
            top: 0,
            right: self.size.cx,
            bottom: self.size.cy,
        };
        let paper = Look {
            style: Style::Opaque,
            color: note::PAPER,
            opacity: 100,
        };
        canvas.fill(&[whole], px(RADIUS), paper);
        let (text, font) = if self.is_save_failing {
            ("Not saved, trying again...", Font::new(px(12), true))
        } else {
            // Two lines that say "drag me here".
            ("\u{E76F}", Font::symbols(px(14)))
        };
        let width = font.width(text).min(self.size.cx - 2 * px(MARGIN));
        let left = (self.size.cx - width) / 2;
        let strip = Pill {
            left,
            top: 0,
            right: left + width,
            bottom: px(STRIP),
        };
        let shade = note::INK.mix(note::PAPER, if self.is_save_failing { 0 } else { 45 });
        canvas.text_in(text, &font, strip, shade)?;
        self.surface.draw(self.at, &canvas)?;
        if self.drawn.map(|d| d.dpi) != Some(wanted.dpi) {
            let height = self.size.cy - px(STRIP) - px(MARGIN);
            let width = self.size.cx - 2 * px(MARGIN);
            self.note.resize(width, height, wanted.dpi)?;
        }
        self.drawn = Some(wanted);
        Ok(())
    }

    fn note_place(&self) -> POINT {
        let dpi = self.dpi();
        POINT {
            x: self.at.x + MARGIN * dpi / 96,
            y: self.at.y + STRIP * dpi / 96,
        }
    }

    fn move_to(&mut self, at: POINT) {
        if self.at != at {
            self.at = at;
            // A failed move is made up for by the next one.
            _ = self.surface.move_to(at);
            let inner = self.note_place();
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            unsafe { _ = SetWindowPos(self.note.window, None, inner.x, inner.y, 0, 0, flags) };
        }
    }

    /// Shows the card right behind `front`.
    fn place(&mut self, front: HWND) -> Result<()> {
        let inner = self.note_place();
        let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let window = self.note.window;
        unsafe { SetWindowPos(window, Some(front), inner.x, inner.y, 0, 0, flags)? };
        self.surface.place(window, self.at)
    }
}

fn rect_at(at: POINT, size: SIZE) -> RECT {
    RECT {
        left: at.x,
        top: at.y,
        right: at.x + size.cx,
        bottom: at.y + size.cy,
    }
}

/// The closest place where the whole card is in `area`. A card that is too large lines up with
/// the top left corner.
fn keep_inside(wanted: POINT, size: SIZE, area: RECT) -> POINT {
    POINT {
        x: wanted.x.min(area.right - size.cx).max(area.left),
        y: wanted.y.min(area.bottom - size.cy).max(area.top),
    }
}

/// Fills columns from the top right, because desktop icons start on the left.
fn free_place(taken: &[RECT], size: SIZE, area: RECT, gap: i32) -> POINT {
    let mut right = area.right - gap;
    while right - size.cx >= area.left {
        let mut at = POINT {
            x: right - size.cx,
            y: area.top + gap,
        };
        while at.y + size.cy <= area.bottom {
            let place = rect_at(at, size);
            let Some(other) = taken.iter().find(|t| overlap(t, &place)) else {
                return at;
            };
            at.y = other.bottom + gap;
        }
        right -= size.cx + gap;
    }
    let corner = POINT {
        x: area.right - size.cx - gap,
        y: area.top + gap,
    };
    keep_inside(corner, size, area)
}

fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RECT = RECT {
        left: 0,
        top: 35,
        right: 2560,
        bottom: 1390,
    };

    #[test]
    fn a_card_never_ends_up_outside_the_free_area() {
        let far = [-30000, -1, 0, 35, 700, 1389, 2559, 30000];
        for (cx, cy) in [(1, 1), (290, 260), (2560, 1355)] {
            for x in far {
                for y in far {
                    let size = SIZE { cx, cy };
                    let place = rect_at(keep_inside(POINT { x, y }, size, AREA), size);
                    assert!(place.left >= AREA.left && place.top >= AREA.top);
                    assert!(place.right <= AREA.right && place.bottom <= AREA.bottom);
                }
            }
        }
    }

    #[test]
    fn a_card_inside_stays_where_it_is() {
        let size = SIZE { cx: 290, cy: 260 };
        for (x, y) in [(0, 35), (1000, 500), (2270, 1130)] {
            assert_eq!(keep_inside(POINT { x, y }, size, AREA), POINT { x, y });
        }
    }

    #[test]
    fn a_card_larger_than_the_screen_shows_its_corner() {
        let size = SIZE { cx: 9000, cy: 9000 };
        let place = keep_inside(POINT { x: 50, y: 50 }, size, AREA);
        assert_eq!(place, POINT { x: 0, y: 35 });
    }

    #[test]
    fn new_cards_cover_no_other_card_while_there_is_room() {
        let size = SIZE { cx: 290, cy: 260 };
        let mut taken: Vec<RECT> = vec![];
        for _ in 0..32 {
            let place = rect_at(free_place(&taken, size, AREA, 20), size);
            assert!(taken.iter().all(|t| !overlap(t, &place)));
            assert!(place.left >= AREA.left && place.bottom <= AREA.bottom);
            taken.push(place);
        }
        for _ in 0..20 {
            taken.push(rect_at(free_place(&taken, size, AREA, 20), size));
        }
        assert!(
            taken
                .iter()
                .all(|t| t.top >= AREA.top && t.right <= AREA.right)
        );
    }
}
