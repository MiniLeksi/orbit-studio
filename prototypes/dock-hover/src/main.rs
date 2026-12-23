//! Throwaway prototype, see README.md. Enlarges the dock icon under the mouse by drawing a copy
//! above the taskbar. Clicks fall through to the real icon.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

type Px = [f32; 4]; // premultiplied b, g, r, a

struct Picture {
    width: i32,
    height: i32,
    px: Vec<u32>,
}

impl Picture {
    fn new(width: i32, height: i32) -> Self {
        Self { width, height, px: vec![0; (width * height) as usize] }
    }
    fn at(&self, x: i32, y: i32) -> Px {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return [0.0; 4];
        }
        self.px[(y * self.width + x) as usize].to_le_bytes().map(f32::from)
    }
    fn set(&mut self, x: i32, y: i32, c: Px) {
        if x >= 0 && y >= 0 && x < self.width && y < self.height {
            let a = c[3].clamp(0.0, 255.0);
            let c = [c[0].clamp(0.0, a), c[1].clamp(0.0, a), c[2].clamp(0.0, a), a];
            self.px[(y * self.width + x) as usize] = u32::from_le_bytes(c.map(|v| v.round() as u8));
        }
    }
}

fn over(top: Px, below: Px) -> Px {
    std::array::from_fn(|i| top[i] + below[i] * (1.0 - top[3] / 255.0))
}

/// Runs `draw` on a fresh 32-bit bitmap and returns its pixels.
fn with_bitmap(width: i32, height: i32, draw: impl FnOnce(HDC)) -> Picture {
    let mut out = Picture::new(width, height);
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: 40, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap.into());
        draw(dc);
        _ = GdiFlush();
        out.px.copy_from_slice(std::slice::from_raw_parts(bits.cast(), (width * height) as usize));
        SelectObject(dc, old);
        _ = DeleteDC(dc);
        _ = DeleteObject(bitmap.into());
    }
    out
}

fn rect_of(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { _ = GetWindowRect(h, &mut r) };
    r
}

fn child(parent: HWND, class: PCWSTR) -> Result<HWND> {
    unsafe { FindWindowExW(Some(parent), None, class, PCWSTR::null()) }
}

struct Dock {
    bar: HWND,
    list: HWND,
    automation: IUIAutomation,
    icon: i32,
}

/// One icon, relative to the bar's top-left corner. `button` is what the mouse has to touch.
#[derive(Clone, Copy, Debug)]
struct Item {
    button: RECT,
    x: i32,
    y: i32,
}

impl Dock {
    fn find() -> Result<Self> {
        unsafe {
            let bar = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())?;
            let area = child(child(bar, w!("ReBarWindow32"))?, w!("MSTaskSwWClass"))?;
            Ok(Self {
                bar,
                list: child(area, w!("MSTaskListWClass"))?,
                automation: CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)?,
                // A little more than the 24 units of an icon, for its soft edges.
                icon: 28 * GetDpiForWindow(bar) as i32 / 96,
            })
        }
    }

    fn items(&self) -> Result<Vec<Item>> {
        let bar = rect_of(self.bar);
        let mut rects = vec![];
        unsafe {
            for class in [w!("Start"), w!("TrayButton")] {
                let mut previous = None;
                while let Ok(h) = FindWindowExW(Some(self.bar), previous, class, PCWSTR::null()) {
                    if IsWindowVisible(h).as_bool() {
                        rects.push(rect_of(h));
                    }
                    previous = Some(h);
                }
            }
            let list = self.automation.ElementFromHandle(self.list)?;
            let all = list.FindAll(TreeScope_Children, &self.automation.CreateTrueCondition()?)?;
            for i in 0..all.Length()? {
                rects.push(all.GetElement(i)?.CurrentBoundingRectangle()?);
            }
        }
        Ok(rects
            .into_iter()
            .filter(|r| r.right > r.left)
            .map(|r| {
                let button = RECT {
                    left: r.left - bar.left, top: r.top - bar.top,
                    right: r.right - bar.left, bottom: r.bottom - bar.top,
                };
                Item {
                    button,
                    x: (button.left + button.right - self.icon) / 2,
                    y: (button.top + button.bottom - self.icon) / 2,
                }
            })
            .collect())
    }

}

/// The taskbar as Explorer draws it, with real transparency.
fn picture(bar: HWND) -> Picture {
    let r = rect_of(bar);
    with_bitmap(r.right - r.left, r.bottom - r.top, |dc| unsafe {
        _ = PrintWindow(bar, dc, PRINT_WINDOW_FLAGS(0));
    })
}

/// Takes the highlight Windows draws behind an icon out of the picture, row by row.
fn cut_icon(bar: &Picture, item: &Item, size: i32) -> Picture {
    let mut icon = Picture::new(size, size);
    for y in 0..size {
        let below = bar.at(item.x - 2, item.y + y);
        for x in 0..size {
            let c = bar.at(item.x + x, item.y + y);
            let a = if below[3] >= 254.0 {
                c[3]
            } else {
                ((c[3] - below[3]) / (1.0 - below[3] / 255.0)).clamp(0.0, 255.0)
            };
            let mut own: Px = std::array::from_fn(|i| c[i] - below[i] * (1.0 - a / 255.0));
            own[3] = a;
            icon.set(x, y, own);
        }
    }
    icon
}

/// Catmull-Rom: sharper than the usual linear scaling.
fn weight(t: f32) -> f32 {
    let t = t.abs();
    if t < 1.0 {
        1.5 * t * t * t - 2.5 * t * t + 1.0
    } else if t < 2.0 {
        -0.5 * t * t * t + 2.5 * t * t - 4.0 * t + 2.0
    } else {
        0.0
    }
}

fn sample(p: &Picture, x: f32, y: f32) -> Px {
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let mut sum = [0.0; 4];
    for j in -1..3 {
        let wy = weight(y - (y0 + j) as f32);
        for i in -1..3 {
            let k = wy * weight(x - (x0 + i) as f32);
            let c = p.at(x0 + i, y0 + j);
            for n in 0..4 {
                sum[n] += k * c[n];
            }
        }
    }
    let a = sum[3].clamp(0.0, 255.0);
    [sum[0].clamp(0.0, a), sum[1].clamp(0.0, a), sum[2].clamp(0.0, a), a]
}

/// Draws `icon` centered on its place, `scale` times as large, over whatever is there.
fn draw_scaled(to: &mut Picture, icon: &Picture, item: &Item, left: i32, scale: f32) {
    let size = icon.width as f32;
    let (cx, cy) = (item.x as f32 - left as f32 + size / 2.0, item.y as f32 + size / 2.0);
    let half = size * scale / 2.0;
    for y in (cy - half).floor() as i32..=(cy + half).ceil() as i32 {
        for x in (cx - half).floor() as i32..=(cx + half).ceil() as i32 {
            if x < 0 || y < 0 || x >= to.width || y >= to.height {
                continue;
            }
            let sx = (x as f32 + 0.5 - cx) / scale + size / 2.0 - 0.5;
            let sy = (y as f32 + 0.5 - cy) / scale + size / 2.0 - 0.5;
            let c = over(sample(icon, sx, sy), to.at(x, y));
            to.set(x, y, c);
        }
    }
}

/// What is behind the taskbar at the icon. Where the icon is see-through it can be worked out
/// exactly; under solid parts it is continued from the nearest see-through pixels.
fn read_behind(at: &RECT, bar: &Picture, item: &Item, size: i32) -> Picture {
    let seen = with_bitmap(size, size, |dc| unsafe {
        let screen = GetDC(None);
        let (x, y) = (at.left + item.x, at.top + item.y);
        _ = BitBlt(dc, 0, 0, size, size, Some(screen), x, y, SRCCOPY);
        ReleaseDC(None, screen);
    });
    let mut behind = Picture::new(size, size);
    for y in 0..size {
        let known = |x: i32| {
            let (s, t) = (seen.at(x, y), bar.at(item.x + x, item.y + y));
            let through = 1.0 - t[3] / 255.0;
            (through > 0.6).then(|| {
                let mut c: Px = std::array::from_fn(|i| ((s[i] - t[i]) / through).clamp(0.0, 255.0));
                c[3] = 255.0;
                c
            })
        };
        let row: Vec<Option<Px>> = (0..size).map(known).collect();
        for x in 0..size {
            let i = x as usize;
            let before = (0..=i).rev().find_map(|j| row[j].map(|c| (i - j, c)));
            let after = (i..row.len()).find_map(|j| row[j].map(|c| (j - i, c)));
            let color = match (before, after) {
                (Some((0, c)), _) => c,
                (Some((p, a)), Some((q, b))) => {
                    let t = p as f32 / (p + q) as f32;
                    std::array::from_fn(|n| a[n] * (1.0 - t) + b[n] * t)
                }
                (Some((_, c)), None) | (None, Some((_, c))) => c,
                (None, None) => [0.0, 0.0, 0.0, 255.0],
            };
            behind.set(x, y, color);
        }
    }
    behind
}

/// Hides the small icon, and nothing but the icon: everywhere else the real dock stays visible.
fn draw_patch(to: &mut Picture, g: &Growing, left: i32) {
    let size = g.icon.width;
    for y in 0..size {
        for x in 0..size {
            let near = (-1..2).any(|j| (-1..2).any(|i| g.icon.at(x + i, y + j)[3] > 2.0));
            if near {
                let mut c = over(g.highlight[y as usize], g.behind.at(x, y));
                c[3] = 255.0;
                to.set(g.item.x - left + x, g.item.y + y, c);
            }
        }
    }
}

/// The highlight Windows draws behind the icon, one color per row.
fn highlight(bar: &Picture, item: &Item, size: i32) -> Vec<Px> {
    (0..size).map(|y| bar.at(item.x - 2, item.y + y)).collect()
}

/// Asks Explorer for new pictures without holding up the movement.
fn start_camera(bar: HWND) -> (Sender<()>, Receiver<Picture>) {
    let (ask, asked) = channel::<()>();
    let (answer, answers) = channel();
    let bar = bar.0 as isize;
    std::thread::spawn(move || {
        while asked.recv().is_ok() {
            while asked.try_recv().is_ok() {}
            if answer.send(picture(HWND(bar as *mut _))).is_err() {
                break;
            }
        }
    });
    (ask, answers)
}

struct Overlay(HWND);

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

impl Overlay {
    fn create() -> Result<Self> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = w!("DockHoverPrototype");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure), hInstance: instance, lpszClassName: class,
                ..Default::default()
            });
            let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            let h = CreateWindowExW(style, class, w!("Dock hover"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
            Ok(Self(h))
        }
    }

    fn show(&self, x: i32, y: i32, picture: &Picture) {
        let size = SIZE { cx: picture.width, cy: picture.height };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let at = POINT { x, y };
        with_bitmap(size.cx, size.cy, |dc| unsafe {
            let mut bitmap = DIBSECTION::default();
            let current = GetCurrentObject(dc, OBJ_BITMAP);
            GetObjectW(current, size_of::<DIBSECTION>() as i32, Some((&raw mut bitmap).cast()));
            std::ptr::copy_nonoverlapping(picture.px.as_ptr(), bitmap.dsBm.bmBits.cast(), picture.px.len());
            _ = UpdateLayeredWindow(self.0, None, Some(&at), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            if !IsWindowVisible(self.0).as_bool() {
                _ = SetWindowPos(self.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        });
    }

    fn hide(&self) {
        unsafe { _ = ShowWindow(self.0, SW_HIDE) };
    }
}

/// An icon that is larger than normal or on its way.
struct Growing {
    item: Item,
    icon: Picture,
    highlight: Vec<Px>,
    behind: Picture,
    scale: f32,
}

const GROW_MS: f32 = 55.0; // time constant; about 95% done after three of them

fn cpu_ms() -> f64 {
    let mut t = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut t;
    unsafe { _ = GetProcessTimes(GetCurrentProcess(), a, b, c, d) };
    let n = |f: &FILETIME| (u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)) as f64 / 10_000.0;
    n(&t[2]) + n(&t[3])
}

fn follow(dock: &Dock, target: f32, seconds: f32, pretend: bool) -> Result<()> {
    let overlay = Overlay::create()?;
    let (ask, answers) = start_camera(dock.bar);
    let mut asked = Instant::now();
    let (start, cpu) = (Instant::now(), cpu_ms());
    let mut items = dock.items()?;
    let mut items_at = Instant::now();
    let mut growing: Vec<Growing> = vec![];
    let mut last = Instant::now();
    let (mut work, mut frames): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
    let mut away_cpu = (0.0, 0.0);
    println!("{} icons", items.len());
    while start.elapsed().as_secs_f32() < seconds {
        let begin = Instant::now();
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        let bar = rect_of(dock.bar);
        let mut mouse = POINT::default();
        unsafe { _ = GetCursorPos(&mut mouse) };
        if pretend {
            // Half a second on each icon, then a second away from all of them.
            let step = (start.elapsed().as_secs_f32() / 0.5) as usize % (items.len() + 2);
            mouse = items.get(step).map_or(POINT { x: 0, y: 0 }, |i| POINT {
                x: bar.left + (i.button.left + i.button.right) / 2,
                y: bar.top + (i.button.top + i.button.bottom) / 2,
            });
        }
        let is_out = unsafe { GetSystemMetrics(SM_CYSCREEN) } - bar.top < (bar.bottom - bar.top) * 9 / 10;
        // Another window in front of the dock, such as the Start menu, gets the mouse instead.
        let is_dock = pretend || unsafe { GetAncestor(WindowFromPoint(mouse), GA_ROOT) } == dock.bar;
        let (x, y) = (mouse.x - bar.left, mouse.y - bar.top);
        let inside = |i: &Item| x >= i.button.left && x < i.button.right && y >= 0 && y < bar.bottom - bar.top;
        let hovered = items.iter().find(|i| !is_out && is_dock && inside(i)).copied();

        if is_out {
            growing.clear();
        }
        if let Some(item) = hovered && !growing.iter().any(|g| g.item.x == item.x) {
            let picture = picture(dock.bar);
            growing.push(Growing {
                item,
                icon: cut_icon(&picture, &item, dock.icon),
                highlight: highlight(&picture, &item, dock.icon),
                behind: read_behind(&bar, &picture, &item, dock.icon),
                scale: 1.0,
            });
        }
        // The highlight fades in and out, and badges change.
        if !growing.is_empty() && asked.elapsed() > Duration::from_millis(25) {
            _ = ask.send(());
            asked = Instant::now();
        }
        if let Some(picture) = answers.try_iter().last() {
            for g in &mut growing {
                g.icon = cut_icon(&picture, &g.item, dock.icon);
                g.highlight = highlight(&picture, &g.item, dock.icon);
            }
        }
        let step = 1.0 - (-last.elapsed().as_secs_f32() * 1000.0 / GROW_MS).exp();
        last = Instant::now();
        let mut is_moving = false;
        growing.retain_mut(|g| {
            let is_hovered = hovered.is_some_and(|h| h.x == g.item.x);
            let goal = if is_hovered { target } else { 1.0 };
            is_moving |= (g.scale - goal).abs() > 0.002;
            g.scale = if (g.scale - goal).abs() > 0.002 { g.scale + (goal - g.scale) * step } else { goal };
            is_hovered || g.scale > 1.0
        });
        if growing.is_empty() {
            overlay.hide();
            if items_at.elapsed() > Duration::from_secs(1) {
                items = dock.items()?;
                items_at = Instant::now();
            }
            let c = cpu_ms();
            std::thread::sleep(Duration::from_millis(30));
            away_cpu = (away_cpu.0 + cpu_ms() - c, away_cpu.1 + 30.0);
            last = Instant::now();
            continue;
        }
        let left = growing.iter().map(|g| g.item.button.left).min().unwrap();
        let right = growing.iter().map(|g| g.item.button.right).max().unwrap();
        let mut frame = Picture::new(right - left, bar.bottom - bar.top);
        for g in &growing {
            draw_patch(&mut frame, g, left);
        }
        for g in &growing {
            draw_scaled(&mut frame, &g.icon, &g.item, left, g.scale);
        }
        overlay.show(bar.left + left, bar.top, &frame);
        work.push(begin.elapsed().as_secs_f32() * 1000.0);
        if is_moving {
            unsafe { _ = DwmFlush() }; // wait for the next screen refresh
            frames.push(begin.elapsed().as_secs_f32() * 1000.0);
        } else {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    let report = |name: &str, v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        if let Some(max) = v.last() {
            let at = |p: usize| v[(v.len() - 1) * p / 100];
            println!("{name}: {} times, half under {:.1} ms, 95% under {:.1} ms, slowest {max:.1} ms", v.len(), at(50), at(95));
        }
    };
    report("work per picture", &mut work);
    report("time between pictures while moving", &mut frames);
    let wall = start.elapsed().as_secs_f64() * 1000.0;
    println!("processor: {:.2}% of one core over {:.0} s", (cpu_ms() - cpu) / wall * 100.0, wall / 1000.0);
    Ok(())
}

/// Every icon on a flat color: as it is, enlarged, and at the largest size asked for.
fn sheet(dock: &Dock, target: f32, file: &str) -> Result<()> {
    let (items, bar) = (dock.items()?, picture(dock.bar));
    let cell = dock.icon * 2;
    let mut out = Picture::new(cell * items.len() as i32, cell * 2);
    let back: Px = [120.0, 60.0, 90.0, 255.0];
    out.px.fill(u32::from_le_bytes(back.map(|v| v as u8)));
    for (n, item) in items.iter().enumerate() {
        println!("{n}: button {:?}, icon at {},{}", item.button, item.x, item.y);
        let icon = cut_icon(&bar, item, dock.icon);
        for (row, scale) in [1.0, target].into_iter().enumerate() {
            let place = Item {
                x: cell * n as i32 + dock.icon / 2,
                y: cell * row as i32 + dock.icon / 2,
                ..*item
            };
            draw_scaled(&mut out, &icon, &place, 0, scale);
        }
    }
    let size = (out.px.len() * 4) as u32;
    let mut bytes = b"BM".to_vec();
    for v in [54 + size, 0, 54, 40, out.width as u32, (-out.height) as u32, 1 | 32 << 16, 0, size, 0, 0, 0, 0] {
        bytes.extend(v.to_le_bytes());
    }
    out.px.iter().for_each(|p| bytes.extend(p.to_le_bytes()));
    std::fs::write(file, bytes).unwrap();
    Ok(())
}

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }
    let args: Vec<String> = std::env::args().collect();
    let target = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(130.0) / 100.0;
    let dock = Dock::find()?;
    match args.get(1).map(String::as_str) {
        Some("run") => follow(&dock, target, 180.0, false),
        Some("demo") => follow(&dock, target, 8.5, true),
        Some("short") => follow(&dock, target, 2.5, false),
        Some("sheet") => sheet(&dock, target, args.get(3).map_or("sheet.bmp", |f| f)),
        _ => {
            println!("run, demo or sheet; see README.md");
            Ok(())
        }
    }
}
