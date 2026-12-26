//! What the music card looks like, and which of its buttons is where.

use windows::Win32::Foundation::SIZE;
use windows::core::Result;

use crate::canvas::{Canvas, Font};
use crate::layout::Pill;
use crate::look::Look;
use crate::media::{Button, Cover, Song};

/// Sizes at 100% scaling.
const CARD: SIZE = SIZE { cx: 300, cy: 100 };
const MARGIN: i32 = 12;
const COVER: i32 = CARD.cy - 2 * MARGIN;
const BUTTON: SIZE = SIZE { cx: 34, cy: 30 };
/// Where text and buttons start.
const LEFT: i32 = COVER + 2 * MARGIN;

/// How large the cover has to be, in pixels.
pub fn cover_side(dpi: i32) -> i32 {
    COVER * dpi / 96
}

fn button_area(index: usize, dpi: i32) -> Pill {
    let px = |v: i32| v * dpi / 96;
    // The first symbol lines up with the text, so its button starts a little before it.
    let left = px(LEFT) - px(8) + index as i32 * px(BUTTON.cx);
    let bottom = px(CARD.cy - MARGIN);
    Pill {
        left,
        top: bottom - px(BUTTON.cy),
        right: left + px(BUTTON.cx),
        bottom,
    }
}

pub fn button_at(x: i32, y: i32, dpi: i32) -> Option<Button> {
    let index = (0..Button::ALL.len()).find(|index| {
        let area = button_area(*index, dpi);
        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
    })?;
    Some(Button::ALL[index])
}

pub fn draw(
    song: Option<&Song>,
    cover: Option<&Cover>,
    hovered: Option<Button>,
    look: Look,
    dpi: i32,
    radius: i32,
) -> Result<Canvas> {
    let px = |v: i32| v * dpi / 96;
    let mut canvas = Canvas::new(px(CARD.cx), px(CARD.cy));
    let whole = Pill {
        left: 0,
        top: 0,
        right: canvas.width,
        bottom: canvas.height,
    };
    canvas.fill(&[whole], radius, look);
    let color = look.color.contrast();
    let faded = color.mix(look.color, 60);

    let side = cover_side(dpi);
    let area = Pill {
        left: px(MARGIN),
        top: px(MARGIN),
        right: px(MARGIN) + side,
        bottom: px(MARGIN) + side,
    };
    if let Some(cover) = cover.filter(|_| song.is_some()) {
        let picture = &cover.picture;
        // Wide covers, such as those of videos, show their middle.
        let corner = (
            area.left + (side - picture.width) / 2,
            area.top + (side - picture.height) / 2,
        );
        canvas.picture(picture, corner, &area, px(8));
    } else {
        canvas.highlight(&area, px(8), color, 12);
        centered(&mut canvas, "\u{E8D6}", &Font::symbols(px(28)), area, faded)?;
    }

    let line = |top: i32, bottom: i32| Pill {
        left: px(LEFT),
        top: px(top),
        right: canvas.width - px(MARGIN),
        bottom: px(bottom),
    };
    let (title_line, artist_line) = (line(10, 32), line(31, 50));
    let title = song.map_or("Nothing playing", |song| &song.title);
    canvas.text_in(title, &Font::new(px(15), true), title_line, color)?;
    if let Some(song) = song {
        let shade = color.mix(look.color, 25);
        canvas.text_in(&song.artist, &Font::new(px(12), false), artist_line, shade)?;
    }

    let symbols = Font::symbols(px(15));
    for (index, button) in Button::ALL.into_iter().enumerate() {
        let area = button_area(index, dpi);
        if hovered == Some(button) {
            canvas.highlight(&area, px(6), color, 20);
        }
        let is_usable = song.is_some_and(|song| song.allows(button));
        let symbol = button.symbol(song.is_some_and(|song| song.is_playing));
        let shade = if is_usable { color } else { faded };
        centered(&mut canvas, symbol, &symbols, area, shade)?;
    }
    Ok(canvas)
}

pub fn centered(
    canvas: &mut Canvas,
    symbol: &str,
    font: &Font,
    area: Pill,
    color: crate::look::Color,
) -> Result<()> {
    let width = font.width(symbol);
    let left = (area.left + area.right - width) / 2;
    let middle = Pill {
        left,
        right: left + width,
        ..area
    };
    canvas.text_in(symbol, font, middle, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(can_skip: bool) -> Song {
        Song {
            title: "A long title that needs more room than there is on the card".into(),
            artist: "Artist".into(),
            is_playing: true,
            can_go_back: true,
            can_skip,
        }
    }

    #[test]
    fn every_button_is_hit_where_it_is_drawn_and_nowhere_else() {
        for dpi in [96, 120, 144, 192] {
            for (index, button) in Button::ALL.into_iter().enumerate() {
                let area = button_area(index, dpi);
                assert_eq!(button_at(area.left, area.top, dpi), Some(button));
                assert_eq!(
                    button_at(area.right - 1, area.bottom - 1, dpi),
                    Some(button)
                );
                assert!(area.right <= CARD.cx * dpi / 96 && area.top >= 50 * dpi / 96);
            }
            assert_eq!(
                button_at(cover_side(dpi) / 2, cover_side(dpi) / 2, dpi),
                None
            );
            assert_eq!(button_at(CARD.cx * dpi / 96 - 1, 5, dpi), None);
        }
    }

    #[test]
    fn cover_and_text_stay_apart() {
        let look = Look::default();
        let picture = |width: i32| {
            let mut picture = Canvas::new(width, COVER);
            picture.pixels.fill(0xFFFF_0000);
            Cover { id: 1, picture }
        };
        for width in [COVER, 3 * COVER] {
            let song = song(true);
            let cover = picture(width);
            let canvas = draw(Some(&song), Some(&cover), None, look, 96, 14).unwrap();
            assert_eq!((canvas.width, canvas.height), (300, 100));
            let red: Vec<i32> = (0..canvas.pixels.len() as i32)
                .filter(|i| canvas.pixels[*i as usize] == 0xFFFF_0000)
                .map(|i| i % 300)
                .collect();
            assert!(red.len() as i32 > COVER * COVER * 9 / 10);
            assert!(red.iter().all(|x| (MARGIN..MARGIN + COVER).contains(x)));
        }
    }

    #[test]
    fn the_card_shows_what_can_be_pressed_and_that_nothing_plays() {
        let look = Look::default();
        let paint = |song: Option<&Song>| draw(song, None, None, look, 96, 14).unwrap().pixels;
        assert_ne!(paint(Some(&song(true))), paint(Some(&song(false))));
        assert_ne!(paint(None), paint(Some(&song(true))));
    }
}
