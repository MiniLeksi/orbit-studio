//! The picture arithmetic behind the icon effect: takes a taskbar button apart and puts it back
//! together with a larger icon. Talks to nothing, so all of it can be tested.

use std::ops::Range;

use windows::Win32::Foundation::{POINT, RECT};

use crate::canvas::Canvas;

/// Blue, green, red and alpha from 0 to 255, premultiplied like the pixels of a `Canvas`.
pub type Px = [f32; 4];

/// How see-through a pixel of the taskbar has to be for telling what is behind it. The highlight
/// of the active app under the mouse is half solid, so this has to stay well below one half.
const SEE_THROUGH: f32 = 0.4;

/// One button of the taskbar, relative to the taskbar's top left corner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Item {
    /// Stays the same when the button moves.
    pub id: u64,
    /// The area that reacts to the mouse.
    pub button: RECT,
    /// Top left corner of the icon in the middle of the button.
    icon: POINT,
    icon_size: i32,
}

impl Item {
    /// `None` for buttons that also carry text: their icon isn't in the middle.
    pub fn new(id: u64, button: RECT, dpi: i32) -> Option<Self> {
        let (width, height) = (button.right - button.left, button.bottom - button.top);
        // A little more than the 24 units of an icon, for its soft edges.
        let icon_size = 28 * dpi / 96;
        (width > 0 && width * 5 <= height * 8).then_some(Self {
            id,
            button,
            icon: POINT {
                x: (button.left + button.right - icon_size) / 2,
                y: (button.top + button.bottom - icon_size) / 2,
            },
            icon_size,
        })
    }

    pub fn columns(&self) -> Range<i32> {
        self.button.left..self.button.right
    }

    fn width(&self) -> i32 {
        self.button.right - self.button.left
    }
}

/// See-through outside the canvas.
fn at(canvas: &Canvas, x: i32, y: i32) -> Px {
    if !(0..canvas.width).contains(&x) || !(0..canvas.height).contains(&y) {
        return [0.0; 4];
    }
    canvas.pixels[(y * canvas.width + x) as usize]
        .to_le_bytes()
        .map(f32::from)
}

fn set(canvas: &mut Canvas, x: i32, y: i32, color: Px) {
    if !(0..canvas.width).contains(&x) || !(0..canvas.height).contains(&y) {
        return;
    }
    let bytes = within_alpha(color).map(|v| v.round() as u8);
    canvas.pixels[(y * canvas.width + x) as usize] = u32::from_le_bytes(bytes);
}

/// Premultiplied colors can't be brighter than their alpha.
fn within_alpha([b, g, r, a]: Px) -> Px {
    let a = a.clamp(0.0, 255.0);
    [b.clamp(0.0, a), g.clamp(0.0, a), r.clamp(0.0, a), a]
}

fn over(top: Px, below: Px) -> Px {
    std::array::from_fn(|i| top[i] + below[i] * (1.0 - top[3] / 255.0))
}

/// The light square Windows draws behind an icon. It has the same color all over the button.
pub fn highlight(bar: &Canvas, item: &Item) -> Px {
    let middle = (item.button.top + item.button.bottom) / 2;
    at(bar, item.icon.x - 2, middle)
}

/// A button without its highlight.
pub struct Parts {
    /// Grows.
    icon: Canvas,
    /// Everything else, such as the line under an open app. Stays as it is.
    rest: Canvas,
}

pub fn take_apart(bar: &Canvas, item: &Item) -> Parts {
    let below = highlight(bar, item);
    let mut rest = Canvas::new(item.width(), bar.height);
    for y in 0..rest.height {
        for x in 0..rest.width {
            let c = at(bar, item.button.left + x, y);
            let alpha = (c[3] - below[3]) / (1.0 - below[3] / 255.0).max(0.01);
            let through = 1.0 - alpha.clamp(0.0, 255.0) / 255.0;
            let mut own: Px = std::array::from_fn(|i| c[i] - below[i] * through);
            own[3] = alpha;
            set(&mut rest, x, y, own);
        }
    }
    let mut icon = Canvas::new(item.icon_size, item.icon_size);
    for y in 0..item.icon_size {
        for x in 0..item.icon_size {
            let (from_x, from_y) = (item.icon.x - item.button.left + x, item.icon.y + y);
            set(&mut icon, x, y, at(&rest, from_x, from_y));
            set(&mut rest, from_x, from_y, [0.0; 4]);
        }
    }
    Parts { icon, rest }
}

/// A part of the screen, starting `left` pixels into the taskbar.
pub struct Strip {
    pub left: i32,
    pub pixels: Canvas,
}

/// What is behind the taskbar at a button.
#[derive(Clone)]
pub struct Background {
    pub pixels: Canvas,
    /// The columns directly beside the button, left and right. See-through where unknown.
    beside: Canvas,
    /// Read while nothing of ours covered the button. Otherwise it is partly a guess, which
    /// is wrong where the pill's rounded end runs through the button.
    pub is_exact: bool,
}

impl Background {
    /// How much the pixels beside the button differ, from 0 to 255, in the row that differs
    /// most: a window preview may cover only a thin strip. Our own drawing never covers these
    /// pixels, so they tell when something else is behind the dock.
    pub fn difference(&self, other: &Self) -> f32 {
        let rows = |b: &Self| b.beside.pixels.as_chunks::<2>().0.to_vec();
        let pairs = rows(self).into_iter().zip(rows(other));
        pairs.map(|(a, b)| row_difference(a, b)).fold(0.0, f32::max)
    }

    /// This background, as it was seen, after what is beside the button changed to what `now`
    /// has there. Only the change is blended across, so shapes such as the pill's rounded end
    /// stay where they are, also over a wallpaper that moves.
    pub fn changed_as_beside(&self, now: &Self) -> Self {
        let mut result = self.clone();
        result.is_exact = false;
        let width = self.pixels.width;
        for y in 0..self.pixels.height {
            let [left, right]: [Option<Px>; 2] = std::array::from_fn(|side| {
                let old = at(&self.beside, side as i32, y);
                let new = at(&now.beside, side as i32, y);
                if new[3] > 0.0 {
                    set(&mut result.beside, side as i32, y, new);
                }
                let is_known = old[3] > 0.0 && new[3] > 0.0;
                is_known.then(|| std::array::from_fn(|i| new[i] - old[i]))
            });
            // With one side unknown, the change on the other one has to do for both.
            let (from, to) = (left.or(right), right.or(left));
            let (from, to) = (from.unwrap_or_default(), to.unwrap_or_default());
            for x in 0..width {
                let t = (x + 1) as f32 / (width + 1) as f32;
                let c = at(&self.pixels, x, y);
                let moved = std::array::from_fn(|i| c[i] + from[i] * (1.0 - t) + to[i] * t);
                set(&mut result.pixels, x, y, moved);
            }
        }
        result
    }
}

/// The average over all colors that are known in both rows.
fn row_difference(a: [u32; 2], b: [u32; 2]) -> f32 {
    let (mut sum, mut count) = (0, 0);
    for (a, b) in a.into_iter().zip(b) {
        let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
        if a[3] > 0 && b[3] > 0 {
            sum += (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum::<u32>();
            count += 3;
        }
    }
    sum as f32 / count.max(1) as f32
}

/// Works out what is behind the taskbar at a button. Where the button is see-through it can be worked out
/// exactly; elsewhere it is continued from the nearest known pixels in the same row. Nothing can
/// be known in the `covered` columns, where the screen shows our own drawing.
/// `None` if not a single pixel is known.
pub fn background(
    screen: &Strip,
    bar: &Canvas,
    item: &Item,
    covered: &[Range<i32>],
) -> Option<Background> {
    let known = |x: i32, y: i32| -> Option<Px> {
        let on_screen = (0..screen.pixels.width).contains(&(x - screen.left));
        if !on_screen || covered.iter().any(|c| c.contains(&x)) {
            return None;
        }
        let (seen, own) = (at(&screen.pixels, x - screen.left, y), at(bar, x, y));
        let through = 1.0 - own[3] / 255.0;
        (through > SEE_THROUGH).then(|| {
            let mut c: Px = std::array::from_fn(|i| (seen[i] - own[i]) / through);
            c[3] = 255.0;
            within_alpha(c)
        })
    };
    let mut behind = Canvas::new(item.width(), bar.height);
    let mut beside = Canvas::new(2, bar.height);
    let mut is_known = false;
    for y in 0..bar.height {
        // One column more on both sides, which is all we have for a covered button.
        let row: Vec<Option<Px>> = (item.button.left - 1..item.button.right + 1)
            .map(|x| known(x, y))
            .collect();
        is_known |= row.iter().any(Option::is_some);
        set(&mut beside, 0, y, row[0].unwrap_or_default());
        set(&mut beside, 1, y, row[row.len() - 1].unwrap_or_default());
        for x in 0..behind.width {
            let i = x as usize + 1;
            let before = (0..=i).rev().find_map(|j| row[j].map(|c| (i - j, c)));
            let after = (i..row.len()).find_map(|j| row[j].map(|c| (j - i, c)));
            let color = match (before, after) {
                (Some((0, c)), _) => c,
                (Some((p, a)), Some((q, b))) => {
                    let t = p as f32 / (p + q) as f32;
                    std::array::from_fn(|n| a[n] * (1.0 - t) + b[n] * t)
                }
                (Some((_, c)), None) | (None, Some((_, c))) => c,
                // The line under an open app can fill the whole row.
                (None, None) => at(&behind, x, y - 1),
            };
            set(&mut behind, x, y, color);
        }
    }
    is_known.then_some(Background {
        pixels: behind,
        beside,
        is_exact: !covered.iter().any(|c| c.contains(&item.button.left)),
    })
}

/// Paints the whole button, all of it solid, so nothing Windows draws there can show through.
/// `left` is where `to` starts on the taskbar.
pub fn cover_button(
    to: &mut Canvas,
    left: i32,
    item: &Item,
    parts: &Parts,
    shade: Px,
    behind: &Canvas,
) {
    for y in 0..item.button.bottom.min(to.height) {
        for x in 0..behind.width {
            let mut c = over(at(&parts.rest, x, y), over(shade, at(behind, x, y)));
            c[3] = 255.0;
            set(to, item.button.left - left + x, y, c);
        }
    }
}

/// Draws the icon `scale` times as large around its own middle, over whatever is there.
pub fn draw_icon(to: &mut Canvas, left: i32, item: &Item, parts: &Parts, scale: f32) {
    let size = item.icon_size as f32;
    let center_x = (item.icon.x - left) as f32 + size / 2.0;
    let center_y = item.icon.y as f32 + size / 2.0;
    let half = size * scale / 2.0;
    let columns = (center_x - half).floor() as i32..(center_x + half).ceil() as i32;
    for y in (center_y - half).floor() as i32..(center_y + half).ceil() as i32 {
        for x in columns.clone() {
            let from_x = (x as f32 + 0.5 - center_x) / scale + size / 2.0 - 0.5;
            let from_y = (y as f32 + 0.5 - center_y) / scale + size / 2.0 - 0.5;
            let c = over(sample(&parts.icon, from_x, from_y), at(to, x, y));
            set(to, x, y, c);
        }
    }
}

/// Reads between the pixels.
fn sample(canvas: &Canvas, x: f32, y: f32) -> Px {
    let (left, top) = (x.floor(), y.floor());
    let across: [f32; 4] = std::array::from_fn(|i| weight(x - left + 1.0 - i as f32));
    let down: [f32; 4] = std::array::from_fn(|i| weight(y - top + 1.0 - i as f32));
    let mut sum = [0.0; 4];
    for (j, wy) in down.iter().enumerate() {
        for (i, wx) in across.iter().enumerate() {
            let c = at(
                canvas,
                left as i32 - 1 + i as i32,
                top as i32 - 1 + j as i32,
            );
            for n in 0..4 {
                sum[n] += wx * wy * c[n];
            }
        }
    }
    within_alpha(sum)
}

/// Catmull-Rom: keeps an enlarged icon sharper than the usual linear scaling.
fn weight(distance: f32) -> f32 {
    let t = distance.abs();
    if t < 1.0 {
        1.5 * t * t * t - 2.5 * t * t + 1.0
    } else if t < 2.0 {
        -0.5 * t * t * t + 2.5 * t * t - 4.0 * t + 2.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: (i32, i32) = (120, 50);
    /// The purple square of the active app, about 30% solid.
    const SHADE: Px = [70.0, 40.0, 50.0, 80.0];

    fn item() -> Item {
        let button = RECT {
            left: 30,
            top: 0,
            right: 92,
            bottom: 50,
        };
        Item::new(1, button, 120).unwrap()
    }

    /// A round icon with soft edges, different at every pixel.
    fn icon_pixel(x: i32, y: i32) -> Px {
        let (dx, dy) = ((x - 61) as f32, (y - 25) as f32);
        let a = ((15.0 - dx.hypot(dy)) * 128.0).clamp(0.0, 255.0);
        let color = [90.0 + 4.0 * dx, 128.0 + 5.0 * dy, 200.0, 255.0];
        color.map(|c| c * a / 255.0)
    }

    /// The line under an open app.
    fn line_pixel(x: i32, y: i32) -> Px {
        if y >= 47 && (34..88).contains(&x) {
            [250.0, 160.0, 190.0, 255.0]
        } else {
            [0.0; 4]
        }
    }

    fn wallpaper(x: i32, y: i32) -> Px {
        [40.0 + x as f32, 30.0 + y as f32, 90.0, 255.0]
    }

    fn paint(color: impl Fn(i32, i32) -> Px) -> Canvas {
        let mut canvas = Canvas::new(BAR.0, BAR.1);
        for y in 0..BAR.1 {
            for x in 0..BAR.0 {
                set(&mut canvas, x, y, color(x, y));
            }
        }
        canvas
    }

    fn taskbar(shade: Px) -> Canvas {
        paint(|x, y| {
            let shade = if item().columns().contains(&x) {
                shade
            } else {
                [0.0; 4]
            };
            over(over(icon_pixel(x, y), line_pixel(x, y)), shade)
        })
    }

    fn screen(bar: &Canvas) -> Strip {
        Strip {
            left: 0,
            pixels: paint(|x, y| over(at(bar, x, y), wallpaper(x, y))),
        }
    }

    fn assert_close(a: Px, b: Px, tolerance: f32, place: &str) {
        let far = (0..4).any(|i| (a[i] - b[i]).abs() > tolerance);
        assert!(!far, "{a:?} is not {b:?} at {place}");
    }

    #[test]
    fn the_icon_comes_out_without_the_highlight() {
        let parts = take_apart(&taskbar(SHADE), &item());
        for y in 0..item().icon_size {
            for x in 0..item().icon_size {
                let expected = icon_pixel(item().icon.x + x, item().icon.y + y);
                // Rounding to whole numbers grows a little when the highlight is taken out.
                assert_close(at(&parts.icon, x, y), expected, 2.0, &format!("{x},{y}"));
            }
        }
    }

    #[test]
    fn a_button_put_together_at_normal_size_looks_like_before() {
        for shade in [[0.0; 4], SHADE] {
            let bar = taskbar(shade);
            let screen = screen(&bar);
            let parts = take_apart(&bar, &item());
            let behind = background(&screen, &bar, &item(), &[]).unwrap();
            let mut drawn = Canvas::new(BAR.0, BAR.1);
            cover_button(&mut drawn, 0, &item(), &parts, shade, &behind.pixels);
            draw_icon(&mut drawn, 0, &item(), &parts, 1.0);
            for y in 0..BAR.1 {
                for x in item().columns() {
                    let expected = at(&screen.pixels, x, y);
                    assert_close(at(&drawn, x, y), expected, 3.0, &format!("{x},{y}"));
                }
            }
        }
    }

    #[test]
    fn nothing_is_drawn_outside_the_button() {
        let bar = taskbar(SHADE);
        let parts = take_apart(&bar, &item());
        let behind = background(&screen(&bar), &bar, &item(), &[]).unwrap();
        // `left` moves the drawing along with the canvas.
        for left in [0, 20] {
            let mut drawn = Canvas::new(BAR.0, BAR.1);
            cover_button(&mut drawn, left, &item(), &parts, SHADE, &behind.pixels);
            draw_icon(&mut drawn, left, &item(), &parts, 1.3);
            for (i, pixel) in drawn.pixels.iter().enumerate() {
                let x = i as i32 % BAR.0 + left;
                let is_inside = item().columns().contains(&x);
                assert_eq!(pixel >> 24, if is_inside { 255 } else { 0 }, "column {x}");
            }
        }
    }

    #[test]
    fn the_icon_grows_around_its_middle() {
        let parts = take_apart(&taskbar([0.0; 4]), &item());
        let width_at = |scale| {
            let mut drawn = Canvas::new(BAR.0, BAR.1);
            draw_icon(&mut drawn, 0, &item(), &parts, scale);
            let solid: Vec<i32> = (0..BAR.0)
                .filter(|x| at(&drawn, *x, 25)[3] > 127.0)
                .collect();
            (solid[0], solid[solid.len() - 1])
        };
        let (left, right) = width_at(1.0);
        let (larger_left, larger_right) = width_at(1.3);
        let growth = f64::from(larger_right - larger_left + 1) / f64::from(right - left + 1);
        assert!((growth - 1.3).abs() < 0.07, "grew by {growth}");
        let shift = (larger_left + larger_right) - (left + right);
        assert!(shift.abs() <= 1, "moved by {shift} half pixels");
    }

    #[test]
    fn a_covered_button_gets_its_background_from_both_sides() {
        let bar = taskbar(SHADE);
        let mut screen = screen(&bar);
        for y in 0..BAR.1 {
            for x in item().columns() {
                set(&mut screen.pixels, x, y, [0.0, 0.0, 255.0, 255.0]); // our own drawing
            }
        }
        let behind = background(&screen, &bar, &item(), &[item().columns()]).unwrap();
        for y in 0..BAR.1 {
            for x in 0..item().width() {
                // The test wallpaper changes evenly, so the blend is exact.
                let expected = wallpaper(item().button.left + x, y);
                assert_close(at(&behind.pixels, x, y), expected, 1.0, &format!("{x},{y}"));
            }
        }
        let everything = std::slice::from_ref(&(0..BAR.0));
        assert!(background(&screen, &bar, &item(), everything).is_none());
    }

    #[test]
    fn the_background_is_read_through_the_highlight_of_a_hovered_active_app() {
        // As strong as Windows draws it: half solid.
        let strong = [92.0, 50.0, 67.0, 128.0];
        let bar = taskbar(strong);
        let behind = background(&screen(&bar), &bar, &item(), &[]).unwrap();
        // Above the icon, where nothing but the highlight is.
        for x in 0..item().width() {
            let expected = wallpaper(item().button.left + x, 2);
            assert_close(at(&behind.pixels, x, 2), expected, 2.0, &format!("{x}"));
        }
        // Wallpaper that doesn't change evenly tells a reading from a guess.
        let uneven = |x: i32, y: i32| {
            let [b, g, r, a] = wallpaper(x, y);
            [if x == 61 { b + 40.0 } else { b }, g, r, a]
        };
        let pixels = paint(|x, y| over(at(&bar, x, y), uneven(x, y)));
        let behind = background(&Strip { left: 0, pixels }, &bar, &item(), &[]).unwrap();
        let x = 61 - item().button.left;
        assert_close(
            at(&behind.pixels, x, 2),
            uneven(61, 2),
            2.0,
            "the odd column",
        );
    }

    #[test]
    fn a_new_background_is_noticed_beside_the_button() {
        let bar = taskbar(SHADE);
        let covered = [item().columns()];
        let look = |shift: f32, rows: Range<i32>, covered| {
            let pixels = paint(|x, y| {
                let shift = if rows.contains(&y) { shift } else { 0.0 };
                let [b, g, r, a] = wallpaper(x, y);
                over(at(&bar, x, y), [b + shift, g + shift, r + shift, a])
            });
            background(&Strip { left: 0, pixels }, &bar, &item(), covered).unwrap()
        };
        let before = look(0.0, 0..50, &[]);
        // Covering the button changes nothing about what is beside it.
        assert_eq!(before.difference(&look(0.0, 0..50, &covered)), 0.0);
        assert_eq!(before.difference(&look(10.0, 0..50, &covered)), 10.0);
        assert_eq!(before.difference(&look(10.0, 0..1, &covered)), 10.0);
    }

    /// A see-through pill that ends just right of the button, with a corner that reaches into
    /// it, over a wallpaper that is `shift` lighter than usual.
    fn pill_end(x: i32, y: i32, shift: f32) -> Px {
        let [b, g, r, a] = wallpaper(x, y);
        let wall = [b + shift, g + shift, r + shift, a];
        let inside_corner = x < 80 || (8..42).contains(&y);
        if x < 95 && inside_corner {
            over([120.0, 20.0, 40.0, 153.0], wall)
        } else {
            wall
        }
    }

    fn look_at_the_end(shift: f32, covered: &[Range<i32>]) -> Background {
        let bar = taskbar(SHADE);
        let pixels = paint(|x, y| over(at(&bar, x, y), pill_end(x, y, shift)));
        background(&Strip { left: 0, pixels }, &bar, &item(), covered).unwrap()
    }

    #[test]
    fn a_guess_about_a_covered_button_is_not_taken_for_exact() {
        let seen = look_at_the_end(0.0, &[]);
        let both = [0..item().button.left, item().columns()];
        let guessed = look_at_the_end(0.0, &both);
        assert!(seen.is_exact);
        assert!(!guessed.is_exact);
        // The corner is why: the guess puts wallpaper across the whole top row.
        let bare = wallpaper(92, 2);
        assert_close(at(&guessed.pixels, 0, 2), bare, 1.0, "the guess");
        let pill = pill_end(item().button.left, 2, 0.0);
        assert_close(at(&seen.pixels, 0, 2), pill, 2.0, "the reading");
    }

    #[test]
    fn the_round_end_stays_when_the_wallpaper_behind_it_changes() {
        let seen = look_at_the_end(0.0, &[]);
        let covered = [item().columns()];
        let same = seen.changed_as_beside(&look_at_the_end(0.0, &covered));
        assert!(same.pixels.pixels == seen.pixels.pixels);
        let now = look_at_the_end(30.0, &covered);
        let moved = seen.changed_as_beside(&now);
        assert_eq!(moved.difference(&now), 0.0);
        // Through the pill less of the change shows than beside it, so this is close, not exact.
        for x in 0..item().width() {
            let expected = pill_end(item().button.left + x, 2, 30.0);
            assert_close(at(&moved.pixels, x, 2), expected, 20.0, &format!("{x}"));
        }
    }

    #[test]
    fn buttons_with_text_are_left_alone() {
        let button = |right| RECT {
            right,
            bottom: 50,
            ..Default::default()
        };
        assert!(Item::new(1, button(62), 120).is_some());
        assert!(Item::new(1, button(200), 120).is_none());
        assert!(Item::new(1, button(0), 120).is_none());
    }
}
