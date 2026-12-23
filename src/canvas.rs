//! Pixels to draw on before they go to the screen: tinted pills and smooth text.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{PCWSTR, Result, w};

use crate::layout::{Pill, coverage};
use crate::look::{Color, Look, Style};

#[derive(Clone)]
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    /// Premultiplied ARGB, row by row from the top.
    pub pixels: Vec<u32>,
}

/// How much more solid frosted glass is than plain blur.
const FROST_HAZE: f32 = 0.25;

/// Brightness of the grain at one pixel, 0 to 1. The same pixel always gets the same value, so
/// the grain doesn't flicker when it is redrawn.
fn grain(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    n = (n ^ (n >> 15)).wrapping_mul(0xC2B2_AE3D);
    (n >> 24) as f32 / 255.0
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
        }
    }

    pub fn fill(&mut self, pills: &[Pill], radius: i32, look: Look) {
        let frosted = look.style == Style::Acrylic;
        let opacity = if frosted {
            look.alpha() + (1.0 - look.alpha()) * FROST_HAZE
        } else {
            look.alpha()
        };
        let stride = self.width as usize;
        for (i, pixel) in self.pixels.iter_mut().enumerate() {
            let (column, row) = (i % stride, i / stride);
            let (x, y) = (column as f32 + 0.5, row as f32 + 0.5);
            let inside = pills
                .iter()
                .map(|p| coverage(p, radius as f32, x, y))
                .fold(0.0, f32::max);
            let alpha = inside * opacity;
            // Frost lightens the color by 4 to 12 percent, differently at every pixel.
            let frost = if frosted {
                0.04 + 0.08 * grain(column as u32, row as u32)
            } else {
                0.0
            };
            let scaled =
                |v: u8| ((f32::from(v) * (1.0 - frost) + 255.0 * frost) * alpha).round() as u8;
            let color = look.color;
            *pixel = u32::from_be_bytes([
                scaled(255),
                scaled(color.red),
                scaled(color.green),
                scaled(color.blue),
            ]);
        }
    }

    /// Blends `color` over the pixels from (`x`, `y`) on, as strongly as `mask` says (0 to 255
    /// per pixel).
    fn blend(&mut self, mask: &[u8], (x, y): (i32, i32), width: i32, color: Color) {
        for (i, strength) in mask.iter().enumerate().filter(|(_, s)| **s > 0) {
            let (column, row) = (x + i as i32 % width, y + i as i32 / width);
            if !(0..self.width).contains(&column) || !(0..self.height).contains(&row) {
                continue;
            }
            let pixel = &mut self.pixels[(row * self.width + column) as usize];
            let [a, r, g, b] = pixel.to_be_bytes();
            let mix = |below: u8, above: u8| {
                let s = u32::from(*strength);
                ((u32::from(above) * s + u32::from(below) * (255 - s) + 127) / 255) as u8
            };
            *pixel = u32::from_be_bytes([
                mix(a, 255),
                mix(r, color.red),
                mix(g, color.green),
                mix(b, color.blue),
            ]);
        }
    }

    /// Tints a rounded area, as strongly as `percent` says.
    pub fn highlight(&mut self, area: &Pill, radius: i32, color: Color, percent: u8) {
        let mut mask = vec![0u8; self.pixels.len()];
        for y in area.top.max(0)..area.bottom.min(self.height) {
            for x in area.left.max(0)..area.right.min(self.width) {
                let inside = coverage(area, radius as f32, x as f32 + 0.5, y as f32 + 0.5);
                mask[(y * self.width + x) as usize] = (inside * f32::from(percent) * 2.55) as u8;
            }
        }
        self.blend(&mask, (0, 0), self.width, color);
    }

    /// Lays `picture` over the canvas, but only inside the rounded `area`.
    pub fn picture(&mut self, picture: &Self, (left, top): (i32, i32), area: &Pill, radius: i32) {
        for y in area.top.max(top).max(0)..area.bottom.min(top + picture.height).min(self.height) {
            for x in
                area.left.max(left).max(0)..area.right.min(left + picture.width).min(self.width)
            {
                let inside = coverage(area, radius as f32, x as f32 + 0.5, y as f32 + 0.5);
                let above = picture.pixels[((y - top) * picture.width + x - left) as usize];
                let above = above.to_be_bytes().map(|v| f32::from(v) * inside);
                let shine = 1.0 - above[0] / 255.0;
                let pixel = &mut self.pixels[(y * self.width + x) as usize];
                let below = pixel.to_be_bytes();
                *pixel = u32::from_be_bytes(std::array::from_fn(|i| {
                    (above[i] + f32::from(below[i]) * shine).round() as u8
                }));
            }
        }
    }

    /// Draws one line of text, centered from top to bottom and shortened with "..." if it is
    /// wider than `width`.
    pub fn text(
        &mut self,
        text: &str,
        font: &Font,
        x: i32,
        width: i32,
        color: Color,
    ) -> Result<()> {
        let line = Pill {
            left: x,
            top: 0,
            right: x + width,
            bottom: self.height,
        };
        self.text_in(text, font, line, color)
    }

    /// Like `text`, but in any part of the canvas.
    pub fn text_in(&mut self, text: &str, font: &Font, area: Pill, color: Color) -> Result<()> {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if width <= 0 || height <= 0 || text.is_empty() {
            return Ok(());
        }
        let mask = font.mask(text, width, height)?;
        self.blend(&mask, (area.left, area.top), width, color);
        Ok(())
    }
}

/// GDI snaps small letters to whole pixels, which spaces them unevenly. Text is therefore drawn
/// this many times larger and scaled down.
const OVERSAMPLE: i32 = 4;

/// Holds the enlarged font; everything it reports is in normal pixels.
pub struct Font(HFONT);

impl Font {
    pub fn new(size: i32, bold: bool) -> Self {
        let weight = if bold { FW_SEMIBOLD } else { FW_NORMAL };
        Self::create(w!("Segoe UI"), size, weight)
    }

    /// The symbols Windows 10 uses itself, such as play and pause.
    pub fn symbols(size: i32) -> Self {
        Self::create(w!("Segoe MDL2 Assets"), size, FW_NORMAL)
    }

    fn create(face: PCWSTR, size: i32, weight: FONT_WEIGHT) -> Self {
        // ClearType colors the edges, which can't be blended over something see-through.
        Self(unsafe {
            CreateFontW(
                -size * OVERSAMPLE,
                0,
                0,
                0,
                weight.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                face,
            )
        })
    }

    pub fn width(&self, text: &str) -> i32 {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, self.0.into());
            _ = GetTextExtentPoint32W(dc, &units, &mut size);
            SelectObject(dc, previous);
            _ = DeleteDC(dc);
        }
        (size.cx + OVERSAMPLE - 1) / OVERSAMPLE
    }

    /// GDI can't draw text with transparency, but white on black shows how strong each pixel is.
    fn mask(&self, text: &str, width: i32, height: i32) -> Result<Vec<u8>> {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        let mut area = RECT {
            left: 0,
            top: 0,
            right: width * OVERSAMPLE,
            bottom: height * OVERSAMPLE,
        };
        unsafe {
            let (bitmap, bits) = create_bitmap(area.right, area.bottom)?;
            let dc = CreateCompatibleDC(None);
            let old_bitmap = SelectObject(dc, bitmap.into());
            let old_font = SelectObject(dc, self.0.into());
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            SetBkMode(dc, TRANSPARENT);
            let format = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
            DrawTextW(dc, &mut units, &mut area, format);
            _ = GdiFlush();
            let count = (width * height * OVERSAMPLE * OVERSAMPLE) as usize;
            let mask = scale_down(std::slice::from_raw_parts(bits, count), width as usize);
            SelectObject(dc, old_font);
            SelectObject(dc, old_bitmap);
            _ = DeleteDC(dc);
            _ = DeleteObject(bitmap.into());
            Ok(mask)
        }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe { _ = DeleteObject(self.0.into()) };
    }
}

/// Averages each block of enlarged pixels into one; `width` is the width afterwards.
fn scale_down(large: &[u32], width: usize) -> Vec<u8> {
    let scale = OVERSAMPLE as usize;
    let stride = width * scale;
    let mut sums = vec![0u32; large.len() / (scale * scale)];
    for (i, pixel) in large.iter().enumerate() {
        let (x, y) = (i % stride / scale, i / stride / scale);
        sums[y * width + x] += pixel & 0xFF;
    }
    let block = (scale * scale) as u32;
    sums.iter().map(|sum| (sum / block) as u8).collect()
}

/// A 32-bit bitmap, all black, and its pixels from the top. The caller deletes the bitmap.
pub fn create_bitmap(width: i32, height: i32) -> Result<(HBITMAP, *mut u32)> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
    Ok((bitmap, bits.cast()))
}

/// A bitmap that is kept for many pictures of the same size, with a context Windows can draw on.
pub struct Paper {
    pub dc: HDC,
    pub size: SIZE,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
}

impl Paper {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let (bitmap, bits) = create_bitmap(width, height)?;
        let dc = unsafe { CreateCompatibleDC(None) };
        Ok(Self {
            dc,
            size: SIZE {
                cx: width,
                cy: height,
            },
            bitmap,
            previous: unsafe { SelectObject(dc, bitmap.into()) },
            bits,
        })
    }

    /// `canvas` must have the size of the paper.
    pub fn write(&mut self, canvas: &Canvas) {
        self.pixels().copy_from_slice(&canvas.pixels);
    }

    pub fn read(&mut self) -> Canvas {
        Canvas {
            width: self.size.cx,
            height: self.size.cy,
            pixels: self.pixels().to_vec(),
        }
    }

    pub fn clear(&mut self) {
        self.pixels().fill(0);
    }

    fn pixels(&mut self) -> &mut [u32] {
        let length = (self.size.cx * self.size.cy) as usize;
        unsafe {
            // Windows may still be drawing.
            _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, length)
        }
    }
}

impl Drop for Paper {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            _ = DeleteDC(self.dc);
            _ = DeleteObject(self.bitmap.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Measured, arrange};

    fn assert_premultiplied(canvas: &Canvas) {
        // A color stronger than its opacity shows up as bright specks.
        for [alpha, colors @ ..] in canvas.pixels.iter().map(|p| p.to_be_bytes()) {
            assert!(colors.iter().all(|c| *c <= alpha));
        }
    }

    #[test]
    fn no_style_draws_outside_the_pills() {
        let layout = arrange(Measured {
            bar_width: 800,
            bar_height: 50,
            buttons_width: 180,
            icons_width: 120,
            tray_left: 700,
            has_tray_pill: true,
            dpi: 120,
        });
        for style in Style::ALL {
            let look = Look {
                style,
                color: Color::new(255, 128, 0),
                opacity: 50,
            };
            let mut canvas = Canvas::new(800, 50);
            canvas.fill(&layout.pills, layout.radius, look);
            let at = |x: usize, y: usize| canvas.pixels[y * 800 + x].to_be_bytes();
            assert_eq!(at(0, 25), [0; 4], "{style:?}");
            assert_eq!(at(799, 25), [0; 4], "{style:?}");
            assert!(at(400, 25)[0] >= 127, "{style:?}");
            assert_premultiplied(&canvas);
        }
    }

    #[test]
    fn a_picture_stays_in_its_rounded_area_and_lets_the_ground_through() {
        let whole = Pill {
            left: 0,
            top: 0,
            right: 60,
            bottom: 40,
        };
        let mut picture = Canvas::new(60, 40);
        for (i, pixel) in picture.pixels.iter_mut().enumerate() {
            *pixel = if i % 60 < 30 { 0xFFFF_0000 } else { 0 };
        }
        let mut canvas = Canvas::new(60, 40);
        canvas.picture(&picture, (0, 0), &whole, 12);
        let at = |canvas: &Canvas, x: usize, y: usize| canvas.pixels[y * 60 + x];
        assert_eq!(at(&canvas, 0, 0), 0);
        assert_eq!(at(&canvas, 20, 20), 0xFFFF_0000);
        assert_premultiplied(&canvas);
        let mut blue = Canvas::new(60, 40);
        blue.pixels.fill(0xFF00_00FF);
        blue.picture(&picture, (0, 0), &whole, 12);
        assert_eq!(at(&blue, 0, 0), 0xFF00_00FF);
        assert_eq!(at(&blue, 45, 20), 0xFF00_00FF);
        assert_eq!(at(&blue, 20, 20), 0xFFFF_0000);
        blue.picture(&picture, (-50, 30), &whole, 12);
        assert_eq!(at(&blue, 20, 20), 0xFFFF_0000);
    }

    #[test]
    fn scaling_down_averages_each_block() {
        let mut large = vec![0u32; 2 * 4 * 4];
        for row in 0..4 {
            large[row * 8..row * 8 + 4].fill(0x00FF_FFFF);
            large[row * 8 + 4..row * 8 + 6].fill(0x00FF_FFFF);
        }
        assert_eq!(scale_down(&large, 2), [255, 127]);
    }

    #[test]
    fn long_text_stays_in_its_place() {
        let font = Font::new(15, true);
        let mut canvas = Canvas::new(300, 35);
        let long = "A very long program name that can't possibly fit in here";
        assert!(font.width(long) > 100);
        let white = Color::new(255, 255, 255);
        canvas.text(long, &font, 20, 100, white).unwrap();
        let used: Vec<usize> = (0..canvas.pixels.len())
            .filter(|i| canvas.pixels[*i] != 0)
            .map(|i| i % 300)
            .collect();
        assert!(used.len() > 50);
        assert!(used.iter().all(|x| (20..120).contains(x)));
        assert_premultiplied(&canvas);
    }
}
