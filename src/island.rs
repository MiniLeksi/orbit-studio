//! What the music panel under the song looks like, where it goes and how it grows. The window
//! that shows it is in `island_panel`.

use std::time::Duration;

use windows::Win32::Foundation::{RECT, SIZE};
use windows::core::Result;

use crate::canvas::{Canvas, Font};
use crate::layout::Pill;
use crate::look::Look;
use crate::media::{Button, Cover, Song};
use crate::music_card::{centered, cover_side};

/// Sizes at 100% scaling.
pub const RADIUS: i32 = 22;
const WIDTH: i32 = 320;
const HEIGHT: i32 = 150;
/// The progress line, where the app says how long the song is.
const PROGRESS: i32 = 22;
const MARGIN: i32 = 16;
const BUTTON: SIZE = SIZE { cx: 52, cy: 38 };
const BUTTON_GAP: i32 = 16;
/// Between the bar and the panel.
const GAP: i32 = 8;

/// How far the song is, and how long.
pub type Progress = (Duration, Duration);

pub struct Shown<'a> {
    pub song: &'a Song,
    pub cover: Option<&'a Cover>,
    pub hovered: Option<Button>,
    pub progress: Option<Progress>,
}

pub fn size(dpi: i32, has_progress: bool) -> SIZE {
    let height = HEIGHT + if has_progress { PROGRESS } else { 0 };
    SIZE {
        cx: WIDTH * dpi / 96,
        cy: height * dpi / 96,
    }
}

fn button_area(index: usize, dpi: i32, has_progress: bool) -> Pill {
    let px = |v: i32| v * dpi / 96;
    let all = 3 * BUTTON.cx + 2 * BUTTON_GAP;
    let left = px((WIDTH - all) / 2 + index as i32 * (BUTTON.cx + BUTTON_GAP));
    let bottom = size(dpi, has_progress).cy - px(8);
    Pill {
        left,
        top: bottom - px(BUTTON.cy),
        right: left + px(BUTTON.cx),
        bottom,
    }
}

pub fn button_at(x: i32, y: i32, dpi: i32, has_progress: bool) -> Option<Button> {
    let index = (0..Button::ALL.len()).find(|index| {
        let area = button_area(*index, dpi, has_progress);
        (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
    })?;
    Some(Button::ALL[index])
}

/// Minutes and seconds, with hours in front when there are any.
fn time_text(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Everything on the panel but its background, so that it can fade in over a growing shape.
pub fn content(shown: &Shown, look: Look, dpi: i32) -> Result<Canvas> {
    let px = |v: i32| v * dpi / 96;
    let has_progress = shown.progress.is_some();
    let size = size(dpi, has_progress);
    let mut canvas = Canvas::new(size.cx, size.cy);
    let color = look.color.contrast();
    let faded = color.mix(look.color, 60);
    let soft = color.mix(look.color, 25);

    let side = cover_side(dpi);
    let area = Pill {
        left: px(MARGIN),
        top: px(MARGIN),
        right: px(MARGIN) + side,
        bottom: px(MARGIN) + side,
    };
    if let Some(cover) = shown.cover {
        let picture = &cover.picture;
        // Wide covers, such as those of videos, show their middle.
        let corner = (
            area.left + (side - picture.width) / 2,
            area.top + (side - picture.height) / 2,
        );
        canvas.picture(picture, corner, &area, px(12));
    } else {
        canvas.highlight(&area, px(12), color, 12);
        centered(&mut canvas, "\u{E8D6}", &Font::symbols(px(28)), area, faded)?;
    }

    let line = |top: i32, bottom: i32| Pill {
        left: area.right + px(14),
        top: px(top),
        right: size.cx - px(MARGIN),
        bottom: px(bottom),
    };
    let title = Font::new(px(15), true);
    canvas.text_in(&shown.song.title, &title, line(32, 54), color)?;
    let artist = Font::new(px(12), false);
    canvas.text_in(&shown.song.artist, &artist, line(55, 74), soft)?;

    if let Some((at, length)) = shown.progress {
        let small = Font::new(px(11), false);
        let row = |left: i32, right: i32| Pill {
            left,
            top: px(102),
            right,
            bottom: px(118),
        };
        let (start, end) = (time_text(at), time_text(length));
        let (start_width, end_width) = (small.width(&start), small.width(&end));
        let start_area = row(px(MARGIN), px(MARGIN) + start_width);
        canvas.text_in(&start, &small, start_area, soft)?;
        let end_area = row(size.cx - px(MARGIN) - end_width, size.cx - px(MARGIN));
        canvas.text_in(&end, &small, end_area, soft)?;
        // Room for the widest time of this song, so the line doesn't move as it plays.
        let around = px(MARGIN + 8) + small.width(&end);
        let track = Pill {
            left: around,
            top: px(108),
            right: size.cx - around,
            bottom: px(112),
        };
        canvas.highlight(&track, px(2), color, 22);
        let share = at.as_secs_f32() / length.as_secs_f32().max(1.0);
        let done = ((track.right - track.left) as f32 * share.min(1.0)) as i32;
        if done > 0 {
            let done = Pill {
                right: track.left + done.max(px(4)),
                ..track
            };
            canvas.highlight(&done, px(2), color, 100);
        }
    }

    let symbols = Font::symbols(px(18));
    for (index, button) in Button::ALL.into_iter().enumerate() {
        let area = button_area(index, dpi, has_progress);
        if shown.hovered == Some(button) {
            canvas.highlight(&area, px(10), color, 20);
        }
        let shade = if shown.song.allows(button) {
            color
        } else {
            faded
        };
        let symbol = button.symbol(shown.song.is_playing);
        centered(&mut canvas, symbol, &symbols, area, shade)?;
    }
    Ok(canvas)
}

/// The panel at any stage of its growth: a rounded shape of `size` with `content` hanging from the
/// middle of its top edge, `fade` of the way visible.
pub fn compose(content: &Canvas, size: SIZE, radius: i32, look: Look, fade: f32) -> Canvas {
    let mut canvas = Canvas::new(size.cx, size.cy);
    let whole = Pill {
        left: 0,
        top: 0,
        right: size.cx,
        bottom: size.cy,
    };
    canvas.fill(&[whole], radius, look);
    if fade > 0.0 {
        let mut faded = content.clone();
        for pixel in &mut faded.pixels {
            let parts = pixel.to_be_bytes();
            *pixel = u32::from_be_bytes(parts.map(|v| (f32::from(v) * fade.min(1.0)) as u8));
        }
        let corner = ((size.cx - content.width) / 2, 0);
        canvas.picture(&faded, corner, &whole, radius);
    }
    canvas
}

/// Under the middle of the capsule, `gap` below the bar, but never past a side of the screen.
pub fn place(capsule: RECT, bar_bottom: i32, size: SIZE, dpi: i32, screen_width: i32) -> RECT {
    let gap = GAP * dpi / 96;
    let middle = (capsule.left + capsule.right) / 2;
    let left = (middle - size.cx / 2)
        .min(screen_width - gap - size.cx)
        .max(gap);
    let top = bar_bottom + gap;
    RECT {
        left,
        top,
        right: left + size.cx,
        bottom: top + size.cy,
    }
}

/// Fast at first, settling gently.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Between two places; 0 is `from`, 1 is `to`.
pub fn between(from: i32, to: i32, p: f32) -> i32 {
    from + ((to - from) as f32 * p).round() as i32
}

pub fn grow(from: RECT, to: RECT, p: f32) -> RECT {
    RECT {
        left: between(from.left, to.left, p),
        top: between(from.top, to.top, p),
        right: between(from.right, to.right, p),
        bottom: between(from.bottom, to.bottom, p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(can_skip: bool) -> Song {
        Song {
            title: "A long title that needs more room than there is on the panel".into(),
            artist: "Artist".into(),
            is_playing: true,
            can_go_back: true,
            can_skip,
        }
    }

    fn progress() -> Option<Progress> {
        Some((Duration::from_secs(84), Duration::from_secs(229)))
    }

    #[test]
    fn every_button_is_hit_where_it_is_drawn_and_nowhere_else() {
        for dpi in [96, 120, 144, 192] {
            for has_progress in [false, true] {
                for (index, button) in Button::ALL.into_iter().enumerate() {
                    let area = button_area(index, dpi, has_progress);
                    for (x, y) in [(area.left, area.top), (area.right - 1, area.bottom - 1)] {
                        assert_eq!(button_at(x, y, dpi, has_progress), Some(button));
                    }
                    // Below the cover, and below the progress line when there is one.
                    let above = if has_progress { 114 } else { 92 };
                    assert!(area.top >= above * dpi / 96);
                    assert!(area.bottom < size(dpi, has_progress).cy);
                }
                assert_eq!(button_at(20, 20, dpi, has_progress), None);
            }
        }
    }

    #[test]
    fn the_panel_shows_progress_cover_and_what_cannot_be_pressed() {
        let look = Look::default();
        let paint = |song: &Song, progress| {
            let shown = Shown {
                song,
                cover: None,
                hovered: None,
                progress,
            };
            content(&shown, look, 96).unwrap()
        };
        assert_eq!(paint(&song(true), progress()).height, HEIGHT + PROGRESS);
        assert_eq!(paint(&song(true), None).height, HEIGHT);
        assert_ne!(
            paint(&song(true), None).pixels,
            paint(&song(false), None).pixels
        );
    }

    #[test]
    fn times_read_like_a_player() {
        let text = |seconds| time_text(Duration::from_secs(seconds));
        assert_eq!(text(0), "0:00");
        assert_eq!(text(84), "1:24");
        assert_eq!(text(3723), "1:02:03");
    }

    #[test]
    fn it_grows_from_the_capsule_to_its_place_under_it() {
        let capsule = RECT {
            left: 1180,
            top: 4,
            right: 1380,
            bottom: 31,
        };
        let to = place(capsule, 35, size(120, true), 120, 2560);
        assert_eq!((to.left + to.right, to.top), (2560, 45));
        assert_eq!(grow(capsule, to, 0.0), capsule);
        assert_eq!(grow(capsule, to, 1.0), to);
        assert_eq!((ease(0.0), ease(1.0), ease(2.0)), (0.0, 1.0, 1.0));
        assert!(ease(0.5) > 0.5);
    }

    #[test]
    fn a_capsule_near_a_side_keeps_the_panel_on_the_screen() {
        let capsule = RECT {
            left: 10,
            top: 4,
            right: 60,
            bottom: 31,
        };
        assert_eq!(place(capsule, 35, size(96, false), 96, 800).left, GAP);
    }

    #[test]
    fn the_content_fades_in_over_the_shape() {
        let look = Look::default();
        let shown = Shown {
            song: &song(true),
            cover: None,
            hovered: None,
            progress: None,
        };
        let content = content(&shown, look, 96).unwrap();
        let full = size(96, false);
        let empty = compose(&content, full, RADIUS, look, 0.0);
        let half = compose(&content, full, RADIUS, look, 0.5);
        let done = compose(&content, full, RADIUS, look, 1.0);
        assert!(empty.pixels != half.pixels && half.pixels != done.pixels);
        // The corners stay see-through.
        assert_eq!(done.pixels[0], 0);
    }
}
