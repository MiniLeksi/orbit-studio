//! The desktop cards: which there are, where they are, and what the mouse does to them.

use std::io;
use std::process::Command;

use windows::Win32::Foundation::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::canvas::{Canvas, Font};
use crate::card_window::{self, Event, Message, keep_above_desktop};
use crate::layout::Pill;
use crate::look::{Look, Style};
use crate::media::{Button, Playing, Song};
use crate::music_card;
use crate::note::{Edit, Note};
use crate::picture;
use crate::recovery;
use crate::surface::Surface;
use crate::widget_store::{Card, Kind, PictureSize, Store};

/// The dialog for choosing a picture is closed; WPARAM is 1 if there is a new picture.
pub const PICKED: u32 = WM_APP + 10;

/// Sizes at 100% scaling.
const NOTE: SIZE = SIZE { cx: 230, cy: 210 };
const STRIP: i32 = 26;
const MARGIN: i32 = 12;
/// Narrower pictures get bars beside them, so there is something to grab.
const NARROWEST: i32 = 40;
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
    /// The number of the card a picture is being chosen for. A new card isn't there yet.
    picking: Option<u32>,
    look: Look,
    playing: Playing,
    /// The button of the music card under the mouse.
    hovered: Option<Button>,
    /// A card was just added behind another window, where the user can't see it.
    is_new_covered: bool,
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
            picking: None,
            look: Look::default(),
            playing: Playing::default(),
            hovered: None,
            is_new_covered: false,
            is_unsaved: false,
            removed: vec![],
        }
    }

    /// Brings every card up to date; without cards it does nothing. `area` is the free part of
    /// the screen.
    pub fn show(&mut self, look: Look, playing: Playing, area: RECT) {
        self.look = look;
        self.playing = playing;
        self.refresh(area);
    }

    fn view(&self) -> View {
        View {
            look: self.look,
            playing: self.playing.clone(),
            hovered: self.hovered,
        }
    }

    fn refresh(&mut self, area: RECT) {
        self.load();
        if self.is_unsaved {
            self.save_list();
        }
        let dragged = self.drag.as_ref().map(|d| d.card);
        let view = self.view();
        let cards = self.cards.as_deref_mut().unwrap_or_default();
        if cards.is_empty() {
            return;
        }
        for card in &mut *cards {
            // A failed paint is tried again with the next change, or by the safety timer.
            _ = card.draw(&view, &self.store);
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

    fn free_id(&self) -> io::Result<u32> {
        let cards = self.cards.as_ref().ok_or(io::ErrorKind::Other)?;
        let known: Vec<Card> = cards.iter().map(|c| c.card).collect();
        let id = self.store.free_id(&known)?;
        Ok(self.picking.map_or(id, |picking| id.max(picking + 1)))
    }

    /// The files of the card must be there already.
    fn add(&mut self, id: u32, kind: Kind, area: RECT) -> Result<&mut CardWindow> {
        let card = Card {
            id,
            kind,
            x: 0,
            y: 0,
        };
        let mut new = CardWindow::create(self.owner, card, &self.store)?;
        new.draw(&self.view(), &self.store)?;
        let cards = self.cards.get_or_insert_default();
        let taken: Vec<RECT> = cards.iter().map(CardWindow::rect).collect();
        let place = free_place(&taken, new.size, area, GAP * new.dpi() / 96);
        (new.card.x, new.card.y) = (place.x, place.y);
        cards.push(new);
        self.is_unsaved = true;
        self.refresh(area);
        let last = self.cards.as_mut().and_then(|cards| cards.last_mut());
        let last = last.ok_or(E_UNEXPECTED)?;
        self.is_new_covered = last.is_covered();
        Ok(last)
    }

    pub fn add_note(&mut self, area: RECT) -> io::Result<()> {
        self.load();
        let id = self.free_id()?;
        // Also shows whether notes can be saved at all, before anything is typed.
        self.store.write_note(id, "")?;
        let card = self.add(id, Kind::Note, area)?;
        if let Body::Note { note, .. } = &card.body
            && !card.is_covered()
        {
            note.start_typing();
        }
        Ok(())
    }

    /// True once after a card was added out of sight.
    pub fn take_covered_news(&mut self) -> bool {
        std::mem::take(&mut self.is_new_covered)
    }

    fn music(&self) -> Option<&CardWindow> {
        let mut cards = self.cards.iter().flatten();
        cards.find(|c| c.card.kind == Kind::Music)
    }

    pub fn has_music(&self) -> bool {
        self.music().is_some()
    }

    /// How large the cover on the music card is, if there is one.
    pub fn cover_side(&self) -> Option<i32> {
        self.music().map(|c| music_card::cover_side(c.dpi()))
    }

    pub fn toggle_music(&mut self, area: RECT) {
        self.load();
        if let Some(window) = self.music().map(|c| c.surface.paint) {
            self.remove(window);
        } else if let Ok(id) = self.free_id() {
            // Fails only if Windows refuses a window.
            _ = self.add(id, Kind::Music, area);
        }
    }

    pub fn is_picking(&self) -> bool {
        self.picking.is_some()
    }

    /// Opens the file dialog, for a new card or for one that is there. `PICKED` follows.
    pub fn pick_picture(&mut self, window: Option<HWND>) -> io::Result<()> {
        if self.is_picking() {
            return Ok(());
        }
        self.load();
        let id = match window {
            Some(window) => match self.find(window) {
                Some(card) => card.card.id,
                None => return Ok(()),
            },
            None => self.free_id()?,
        };
        let path = self.store.picture(id);
        let program = std::env::current_exe()?;
        let mut dialog = Command::new(program).arg(picture::PICK).arg(path).spawn()?;
        // Without this the dialog may open behind the other windows.
        unsafe { _ = AllowSetForegroundWindow(dialog.id()) };
        self.picking = Some(id);
        // The window handle as a number, because `HWND` can't cross threads.
        let owner = self.owner.0 as isize;
        std::thread::spawn(move || {
            let is_new = dialog.wait().is_ok_and(|status| status.success());
            let owner = Some(HWND(owner as *mut _));
            let is_new = WPARAM(is_new.into());
            unsafe { _ = PostMessageW(owner, PICKED, is_new, LPARAM(0)) };
        });
        Ok(())
    }

    pub fn picked(&mut self, is_new: bool, area: RECT) {
        let Some(id) = self.picking.take().filter(|_| is_new) else {
            return;
        };
        let mut cards = self.cards.iter_mut().flatten();
        match cards.find(|c| c.card.id == id) {
            Some(card) => card.drawn = None,
            // Fails only if Windows refuses a window.
            None => _ = self.add(id, Kind::Picture(PictureSize::Medium), area),
        }
    }

    pub fn set_size(&mut self, window: HWND, size: PictureSize) {
        if let Some(card) = self.find(window) {
            card.card.kind = Kind::Picture(size);
            self.is_unsaved = true;
        }
    }

    /// Whether removing the card would lose something typed.
    pub fn has_text(&mut self, window: HWND) -> bool {
        match self.find(window).map(|c| &c.body) {
            Some(Body::Note {
                note,
                is_unreadable,
                ..
            }) => *is_unreadable || !note.text().trim().is_empty(),
            _ => false,
        }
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
        if let Some(Body::Note { note, .. }) = self.find(window).map(|c| &c.body) {
            note.edit(action);
        }
    }

    /// Returns a button of the music card that was clicked.
    pub fn handle(&mut self, message: Message, area: RECT) -> Option<Button> {
        let button = self.button_under(message);
        match message.event {
            Event::Down => self.start_drag(message.card),
            Event::Move if self.drag.is_some() => self.move_drag(area),
            Event::Move => self.hover(button, area),
            Event::Leave => self.hover(None, area),
            Event::Up | Event::Cancel => {
                let drag = self.drag.take()?;
                if !drag.is_moving {
                    return button.filter(|_| message.event == Event::Up);
                }
                self.save_list();
            }
            Event::Save => {
                let store = &self.store;
                let mut cards = self.cards.iter_mut().flatten();
                if let Some(card) = cards.find(|c| c.surface.paint == message.card) {
                    card.save_note(store);
                    self.refresh(area);
                }
            }
            Event::Menu => {}
        }
        None
    }

    fn button_under(&mut self, mouse: Message) -> Option<Button> {
        let card = self.find(mouse.card)?;
        if card.card.kind != Kind::Music {
            return None;
        }
        let button = music_card::button_at(mouse.x, mouse.y, card.dpi())?;
        let song = self.playing.song.as_ref()?;
        song.allows(button).then_some(button)
    }

    fn hover(&mut self, button: Option<Button>, area: RECT) {
        if self.hovered != button {
            self.hovered = button;
            self.refresh(area);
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

/// What the cards have in common.
struct View {
    look: Look,
    playing: Playing,
    hovered: Option<Button>,
}

/// Everything a painted card depends on.
#[derive(Clone, PartialEq)]
struct Drawn {
    dpi: i32,
    kind: Kind,
    look: Look,
    is_save_failing: bool,
    music: Option<(Option<Song>, Option<u64>, Option<Button>)>,
}

enum Body {
    Note {
        note: Note,
        is_unreadable: bool,
        is_save_failing: bool,
    },
    /// Nothing but the painted card.
    Plain,
}

struct CardWindow {
    card: Card,
    surface: Surface,
    body: Body,
    size: SIZE,
    /// Where it is now; `card` has where the user wants it.
    at: POINT,
    drawn: Option<Drawn>,
}

impl CardWindow {
    fn create(owner: HWND, card: Card, store: &Store) -> Result<Self> {
        let surface = card_window::create(owner)?;
        let body = match card.kind {
            Kind::Note => {
                let text = store.read_note(card.id).ok();
                Body::Note {
                    note: Note::create(surface.paint, text.as_deref())?,
                    is_unreadable: text.is_none(),
                    is_save_failing: false,
                }
            }
            Kind::Music | Kind::Picture(_) => Body::Plain,
        };
        Ok(Self {
            card,
            surface,
            body,
            size: SIZE::default(),
            at: POINT::default(),
            drawn: None,
        })
    }

    fn dpi(&self) -> i32 {
        unsafe { GetDpiForWindow(self.surface.paint) as i32 }
    }

    /// The window that is typed on, in front of the painted card.
    fn inner(&self) -> Option<HWND> {
        match &self.body {
            Body::Note { note, .. } => Some(note.window),
            Body::Plain => None,
        }
    }

    fn windows(&self) -> impl Iterator<Item = HWND> {
        self.inner().into_iter().chain(self.surface.windows())
    }

    fn rect(&self) -> RECT {
        rect_at(self.at, self.size)
    }

    fn is_covered(&self) -> bool {
        let center = POINT {
            x: self.at.x + self.size.cx / 2,
            y: self.at.y + self.size.cy / 2,
        };
        let seen = unsafe { GetAncestor(WindowFromPoint(center), GA_ROOT) };
        self.windows().all(|window| window != seen)
    }

    fn save_note(&mut self, store: &Store) {
        if let Body::Note {
            note,
            is_save_failing,
            ..
        } = &mut self.body
            && note.is_changed()
        {
            *is_save_failing = store.write_note(self.card.id, &note.text()).is_err();
            if !*is_save_failing {
                note.mark_saved();
            }
        }
    }

    /// Redraws only when something visible changed.
    fn draw(&mut self, view: &View, store: &Store) -> Result<()> {
        let look = match self.card.kind {
            Kind::Note => solid(view.look),
            _ => view.look,
        };
        let playing = &view.playing;
        let is_save_failing = matches!(
            self.body,
            Body::Note {
                is_save_failing: true,
                ..
            }
        );
        let wanted = Drawn {
            dpi: self.dpi(),
            kind: self.card.kind,
            look,
            is_save_failing,
            music: (self.card.kind == Kind::Music).then(|| {
                let cover = playing.cover.as_ref().map(|c| c.id);
                (playing.song.clone(), cover, view.hovered)
            }),
        };
        if self.drawn.as_ref() == Some(&wanted) {
            return Ok(());
        }
        let radius = RADIUS * wanted.dpi / 96;
        let canvas = match self.card.kind {
            Kind::Music => {
                let (song, cover) = (playing.song.as_ref(), playing.cover.as_deref());
                music_card::draw(song, cover, view.hovered, look, wanted.dpi, radius)?
            }
            Kind::Note => draw_note(look, wanted.dpi, is_save_failing)?,
            Kind::Picture(size) => draw_picture(self.card.id, size, look, wanted.dpi, store)?,
        };
        self.size = SIZE {
            cx: canvas.width,
            cy: canvas.height,
        };
        self.surface.draw(self.at, &canvas)?;
        let before = self.drawn.as_ref();
        let is_resized = before.map(|d| d.dpi) != Some(wanted.dpi);
        let is_new_look = is_resized || before.map(|d| d.look) != Some(wanted.look);
        if self.card.kind == Kind::Music && is_new_look {
            let area = [whole(&canvas)];
            self.surface
                .set_blur(look.is_blurred(), self.size, &area, radius)?;
        }
        if let Body::Note { note, .. } = &mut self.body {
            if is_resized {
                let px = |v: i32| v * wanted.dpi / 96;
                let height = self.size.cy - px(STRIP) - px(MARGIN);
                note.resize(self.size.cx - 2 * px(MARGIN), height, wanted.dpi)?;
            }
            if is_new_look {
                note.set_paper(look.color);
            }
        }
        self.drawn = Some(wanted);
        Ok(())
    }

    fn inner_place(&self) -> POINT {
        let dpi = self.dpi();
        POINT {
            x: self.at.x + MARGIN * dpi / 96,
            y: self.at.y + STRIP * dpi / 96,
        }
    }

    fn move_to(&mut self, at: POINT) {
        if self.at == at {
            return;
        }
        self.at = at;
        // A failed move is made up for by the next one.
        _ = self.surface.move_to(at);
        if let Some(inner) = self.inner() {
            let place = self.inner_place();
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            unsafe { _ = SetWindowPos(inner, None, place.x, place.y, 0, 0, flags) };
        }
    }

    /// Shows the card right behind `front`.
    fn place(&mut self, front: HWND) -> Result<()> {
        let mut front = front;
        if let Some(inner) = self.inner() {
            let place = self.inner_place();
            let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            unsafe { SetWindowPos(inner, Some(front), place.x, place.y, 0, 0, flags)? };
            front = inner;
        }
        self.surface.place(front, self.at)
    }
}

fn whole(canvas: &Canvas) -> Pill {
    Pill {
        left: 0,
        top: 0,
        right: canvas.width,
        bottom: canvas.height,
    }
}

/// The chosen color without its opacity: the text field of a note can't be see-through.
fn solid(look: Look) -> Look {
    Look {
        style: Style::Opaque,
        opacity: 100,
        ..look
    }
}

/// `look` is solid.
fn draw_note(look: Look, dpi: i32, is_save_failing: bool) -> Result<Canvas> {
    let px = |v: i32| v * dpi / 96;
    let mut canvas = Canvas::new(px(NOTE.cx), px(NOTE.cy));
    canvas.fill(&[whole(&canvas)], px(RADIUS), look);
    let (text, font, faded) = if is_save_failing {
        ("Not saved, trying again...", Font::new(px(12), true), 0)
    } else {
        // Two lines that say "drag me here".
        ("\u{E76F}", Font::symbols(px(14)), 45)
    };
    let width = font.width(text).min(canvas.width - 2 * px(MARGIN));
    let left = (canvas.width - width) / 2;
    let strip = Pill {
        left,
        top: 0,
        right: left + width,
        bottom: px(STRIP),
    };
    let shade = look.color.contrast().mix(look.color, faded);
    canvas.text_in(text, &font, strip, shade)?;
    Ok(canvas)
}

fn draw_picture(id: u32, size: PictureSize, look: Look, dpi: i32, store: &Store) -> Result<Canvas> {
    let px = |v: i32| v * dpi / 96;
    let longest = px(match size {
        PictureSize::Small => 160,
        PictureSize::Medium => 260,
        PictureSize::Large => 400,
    });
    let picture = picture::read(&store.picture(id), |own| picture::fit(own, longest));
    let (width, height) = match &picture {
        Ok(picture) => (picture.width, picture.height),
        Err(_) => (longest, longest * 3 / 4),
    };
    let mut canvas = Canvas::new(width.max(px(NARROWEST)), height.max(px(NARROWEST)));
    let area = whole(&canvas);
    if (canvas.width, canvas.height) != (width, height) || picture.is_err() {
        canvas.fill(&[area], px(RADIUS), look);
    }
    match picture {
        Ok(picture) => {
            let corner = ((canvas.width - width) / 2, (canvas.height - height) / 2);
            canvas.picture(&picture, corner, &area, px(RADIUS));
        }
        // The stored copy is gone or damaged; the menu offers to choose another one.
        Err(_) => {
            let symbol = "\u{E91B}";
            let font = Font::symbols(px(32));
            let room = font.width(symbol);
            let left = (canvas.width - room) / 2;
            canvas.text(symbol, &font, left, room, look.color.contrast())?;
        }
    }
    Ok(canvas)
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
    use crate::look::Color;

    const AREA: RECT = RECT {
        left: 0,
        top: 35,
        right: 2560,
        bottom: 1390,
    };

    #[test]
    fn a_note_has_the_chosen_color_and_ignores_the_opacity() {
        for color in [Color::new(0x2D, 0x10, 0x60), Color::new(0xFF, 0xF0, 0xC0)] {
            let look = |opacity: u8| Look {
                style: Style::Blur,
                color,
                opacity,
            };
            assert!(solid(look(20)) == solid(look(90)));
            let note = draw_note(solid(look(20)), 96, false).unwrap();
            let center = note.pixels[(note.height / 2 * note.width + note.width / 2) as usize];
            let [alpha, red, green, blue] = center.to_be_bytes();
            assert_eq!((alpha, Color::new(red, green, blue)), (255, color));
        }
    }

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
