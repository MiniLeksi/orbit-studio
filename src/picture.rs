//! Reads, scales and stores pictures with the decoders that are part of Windows.

use std::fs::{self, File};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result, w};

use crate::canvas::Canvas;

/// Starts the program only for choosing a picture; the file to write follows. The file dialog
/// loads parts of Explorer and of other programs, and those go away with this second run.
pub const PICK: &str = "--pick-picture";
/// The largest card at 200% scaling.
const STORED: i32 = 800;
/// Damaged files can claim to be endlessly large.
const LARGEST: u32 = 30_000;

/// The size with the same proportions whose longer side is `longest`.
pub fn fit((width, height): (i32, i32), longest: i32) -> (i32, i32) {
    let long = i64::from(width.max(height));
    let scaled = |v: i32| ((i64::from(v) * i64::from(longest) + long / 2) / long).max(1) as i32;
    (scaled(width), scaled(height))
}

/// The size with the same proportions that just covers a square. Endlessly long pictures are
/// squeezed, because most of them would be cut off anyway.
fn cover((width, height): (i32, i32), side: i32) -> (i32, i32) {
    let short = i64::from(width.min(height));
    let scaled = |v: i32| (i64::from(v) * i64::from(side) / short).min(i64::from(side) * 4) as i32;
    (scaled(width).max(side), scaled(height).max(side))
}

/// Reads a picture from memory, just large enough to cover a square.
pub fn read_square(bytes: &[u8], side: i32) -> Result<Canvas> {
    unsafe {
        let factory = factory()?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        decode(&factory, &decoder, |own| cover(own, side))
    }
}

/// Reads the first image of a file, in the size that `size` makes of its own size.
pub fn read(path: &Path, size: impl Fn((i32, i32)) -> (i32, i32)) -> Result<Canvas> {
    unsafe {
        let factory = factory()?;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let decoder = factory.CreateDecoderFromFilename(
            PCWSTR(name.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        decode(&factory, &decoder, size)
    }
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

unsafe fn decode(
    factory: &IWICImagingFactory,
    decoder: &IWICBitmapDecoder,
    size: impl Fn((i32, i32)) -> (i32, i32),
) -> Result<Canvas> {
    unsafe {
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        if !(1..=LARGEST).contains(&width) || !(1..=LARGEST).contains(&height) {
            return Err(Error::from(ERROR_INVALID_DATA));
        }
        // Colors first: pictures with a color table can't be scaled smoothly.
        let colors = factory.CreateFormatConverter()?;
        colors.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (width, height) = size((width as i32, height as i32));
        let scaler = factory.CreateBitmapScaler()?;
        let mode = WICBitmapInterpolationModeHighQualityCubic;
        scaler.Initialize(&colors, width as u32, height as u32, mode)?;
        let mut canvas = Canvas::new(width, height);
        let (_, bytes, _) = canvas.pixels.align_to_mut::<u8>();
        scaler.CopyPixels(std::ptr::null(), width as u32 * 4, bytes)?;
        Ok(turn(canvas, orientation(&frame)))
    }
}

/// How the camera was held, as photos store it: 1 to 8, where 1 is upright.
fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    let stored = || unsafe {
        let mut value = PROPVARIANT::default();
        let reader = frame.GetMetadataQueryReader()?;
        reader.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut value)?;
        u16::try_from(&value)
    };
    // Most pictures say nothing about it.
    stored().unwrap_or(1)
}

fn turn(from: Canvas, orientation: u16) -> Canvas {
    let (w, h) = (from.width, from.height);
    let is_sideways = (5..=8).contains(&orientation);
    let (width, height) = if is_sideways { (h, w) } else { (w, h) };
    let mut to = Canvas::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let (column, row) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                8 => (w - 1 - y, x),
                _ => return from,
            };
            to.pixels[(y * width + x) as usize] = from.pixels[(row * w + column) as usize];
        }
    }
    to
}

/// Stores `picture` as PNG, which keeps see-through parts. Writes beside the old file and then
/// swaps, so the old one stays if anything goes wrong.
fn write(picture: &Canvas, path: &Path) -> Result<()> {
    let new = path.with_extension("new");
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    unsafe {
        let factory = factory()?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(new.as_path()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Error::from(E_POINTER))?;
        frame.Initialize(None)?;
        let (width, height) = (picture.width as u32, picture.height as u32);
        let (_, bytes, _) = picture.pixels.align_to::<u8>();
        let bitmap = factory.CreateBitmapFromMemory(
            width,
            height,
            &GUID_WICPixelFormat32bppPBGRA,
            width * 4,
            bytes,
        )?;
        frame.SetSize(width, height)?;
        frame.WriteSource(&bitmap, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        stream.Commit(STGC_DEFAULT)?;
    }
    File::options().write(true).open(&new)?.sync_all()?;
    Ok(fs::rename(&new, path)?)
}

/// Stores a scaled copy; the original is only read.
fn store(original: &Path, path: &Path) -> Result<()> {
    // Never larger than the original: that would only cost space.
    let size = |own: (i32, i32)| fit(own, own.0.max(own.1).min(STORED));
    write(&read(original, size)?, path)
}

/// The whole second run of the program. True if there is a new picture at `path`.
pub fn pick(path: &Path) -> bool {
    let Some(original) = ask() else { return false };
    let stored = store(&original, path);
    if stored.is_err() {
        let text =
            w!("This picture can't be used. Try another one, or save it as PNG or JPEG first.");
        unsafe {
            MessageBoxW(
                None,
                text,
                w!("Orbit Studio"),
                MB_ICONWARNING | MB_SETFOREGROUND,
            )
        };
    }
    stored.is_ok()
}

fn ask() -> Option<PathBuf> {
    let mut name = [0u16; 4096];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: w!("Pictures (PNG, JPEG, BMP, GIF)\0*.png;*.jpg;*.jpeg;*.jfif;*.bmp;*.gif\0"),
        lpstrFile: PWSTR(name.as_mut_ptr()),
        nMaxFile: name.len() as u32,
        lpstrTitle: w!("Choose a picture for the desktop"),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    let is_chosen = unsafe { GetOpenFileNameW(&mut dialog) }.as_bool();
    let end = name.iter().position(|c| *c == 0)?;
    is_chosen.then(|| std::ffi::OsString::from_wide(&name[..end]).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_folder(name: &str, test: impl FnOnce(&Path)) {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let name = format!("orbit-test-{}-picture-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        test(&folder);
        fs::remove_dir_all(&folder).unwrap();
    }

    /// Red at the top left, green at the top right, blue at the bottom.
    fn sample(width: i32, height: i32) -> Canvas {
        let mut canvas = Canvas::new(width, height);
        for (i, pixel) in canvas.pixels.iter_mut().enumerate() {
            let (x, y) = (i as i32 % width, i as i32 / width);
            *pixel = match (y < height / 2, x < width / 2) {
                (true, true) => 0xFFFF_0000,
                (true, false) => 0xFF00_FF00,
                _ => 0xFF00_00FF,
            };
        }
        canvas
    }

    #[test]
    fn proportions_stay_whatever_the_shape() {
        assert_eq!(fit((4000, 3000), 400), (400, 300));
        assert_eq!(fit((3000, 4000), 400), (300, 400));
        assert_eq!(fit((10, 10), 400), (400, 400));
        assert_eq!(fit((30_000, 1), 400), (400, 1));
        assert_eq!(fit((1, 30_000), 160), (1, 160));
    }

    #[test]
    fn a_cover_fills_its_square_whatever_the_shape() {
        assert_eq!(cover((300, 300), 95), (95, 95));
        assert_eq!(cover((1920, 1080), 90), (160, 90));
        assert_eq!(cover((10, 20), 90), (90, 180));
        assert_eq!(cover((30_000, 1), 90), (360, 90));
        with_folder("cover", |folder| {
            let file = folder.join("cover.png");
            write(&sample(200, 100), &file).unwrap();
            let picture = read_square(&fs::read(&file).unwrap(), 50).unwrap();
            assert_eq!((picture.width, picture.height), (100, 50));
            assert!(read_square(b"not a picture", 50).is_err());
            assert!(read_square(b"", 50).is_err());
        });
    }

    #[test]
    fn a_stored_picture_is_small_and_the_original_unchanged() {
        with_folder("store", |folder| {
            let (original, copy) = (folder.join("original.png"), folder.join("copy.png"));
            write(&sample(2000, 1000), &original).unwrap();
            let before = fs::read(&original).unwrap();
            store(&original, &copy).unwrap();
            assert_eq!(fs::read(&original).unwrap(), before);
            fs::remove_file(&original).unwrap();
            let shown = read(&copy, |own| own).unwrap();
            assert_eq!((shown.width, shown.height), (800, 400));
            assert_eq!(shown.pixels[0], 0xFFFF_0000);
            assert_eq!(shown.pixels[799], 0xFF00_FF00);
            assert_eq!(shown.pixels[800 * 399], 0xFF00_00FF);
        });
    }

    #[test]
    fn tiny_and_see_through_pictures_survive() {
        with_folder("tiny", |folder| {
            let (original, copy) = (folder.join("original.png"), folder.join("copy.png"));
            let mut tiny = Canvas::new(3, 1);
            tiny.pixels = vec![0, 0x8080_0000, 0xFFFF_FFFF];
            write(&tiny, &original).unwrap();
            store(&original, &copy).unwrap();
            assert_eq!(read(&copy, |own| own).unwrap().pixels, tiny.pixels);
        });
    }

    #[test]
    fn a_broken_file_is_refused_and_the_old_picture_stays() {
        with_folder("broken", |folder| {
            let (original, copy) = (folder.join("broken.png"), folder.join("copy.png"));
            write(&sample(20, 10), &copy).unwrap();
            let before = fs::read(&copy).unwrap();
            let half = &before[..before.len() / 2];
            for broken in [&b""[..], b"not a picture", half] {
                fs::write(&original, broken).unwrap();
                assert!(store(&original, &copy).is_err());
            }
            assert!(store(&folder.join("missing.png"), &copy).is_err());
            assert_eq!(fs::read(&copy).unwrap(), before);
        });
    }

    #[test]
    fn photos_are_turned_upright() {
        // 1 2 3
        // 4 5 6
        let mut photo = Canvas::new(3, 2);
        photo.pixels = vec![1, 2, 3, 4, 5, 6];
        let expected: [(i32, [u32; 6]); 8] = [
            (3, [1, 2, 3, 4, 5, 6]),
            (3, [3, 2, 1, 6, 5, 4]),
            (3, [6, 5, 4, 3, 2, 1]),
            (3, [4, 5, 6, 1, 2, 3]),
            (2, [1, 4, 2, 5, 3, 6]),
            (2, [4, 1, 5, 2, 6, 3]),
            (2, [6, 3, 5, 2, 4, 1]),
            (2, [3, 6, 2, 5, 1, 4]),
        ];
        for (orientation, (width, pixels)) in (1..).zip(expected) {
            let turned = turn(photo.clone(), orientation);
            assert_eq!((turned.width, turned.pixels), (width, pixels.to_vec()));
        }
    }
}
