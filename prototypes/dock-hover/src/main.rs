//! Throwaway prototype, see README.md. Enlarges the dock icon under the mouse by drawing a copy
//! above the taskbar. Clicks fall through to the real icon.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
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
#[derive(Clone, Copy, PartialEq, Debug)]
struct Item {
    /// Stays the same when the icon moves.
    id: u64,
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
                        rects.push((rects.len() as u64, rect_of(h)));
                    }
                    previous = Some(h);
                }
            }
            let list = self.automation.ElementFromHandle(self.list)?;
            let all = list.FindAll(TreeScope_Children, &self.automation.CreateTrueCondition()?)?;
            for i in 0..all.Length()? {
                let icon = all.GetElement(i)?;
                let mut id = DefaultHasher::new();
                icon.CurrentAutomationId()?.to_vec().hash(&mut id);
                rects.push((id.finish(), icon.CurrentBoundingRectangle()?));
            }
        }
        Ok(rects
            .into_iter()
            .filter(|(_, r)| r.right > r.left)
            .map(|(id, r)| {
                let button = RECT {
                    left: r.left - bar.left, top: r.top - bar.top,
                    right: r.right - bar.left, bottom: r.bottom - bar.top,
                };
                Item {
                    id,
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

/// The highlight Windows draws behind an icon. It has the same color all over the button.
fn highlight(bar: &Picture, item: &Item) -> Px {
    bar.at(item.x - 2, (item.button.top + item.button.bottom) / 2)
}

/// Everything on the button except the highlight: the icon and the "app is open" line.
fn cut_button(bar: &Picture, item: &Item) -> Picture {
    let below = highlight(bar, item);
    let mut own = Picture::new(item.button.right - item.button.left, bar.height);
    for y in 0..own.height {
        for x in 0..own.width {
            let c = bar.at(item.button.left + x, y);
            let a = ((c[3] - below[3]) / (1.0 - below[3] / 255.0).max(0.01)).clamp(0.0, 255.0);
            let mut o: Px = std::array::from_fn(|i| c[i] - below[i] * (1.0 - a / 255.0));
            o[3] = a;
            own.set(x, y, o);
        }
    }
    own
}

/// Splits the button into the icon, which grows, and the rest, which stays.
fn cut_icon(bar: &Picture, item: &Item, size: i32) -> (Picture, Picture) {
    let mut rest = cut_button(bar, item);
    let mut icon = Picture::new(size, size);
    for y in 0..size {
        for x in 0..size {
            let (bx, by) = (item.x - item.button.left + x, item.y + y);
            icon.set(x, y, rest.at(bx, by));
            rest.set(bx, by, [0.0; 4]);
        }
    }
    (icon, rest)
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

/// What is behind the taskbar at a button. Where the button is see-through it can be worked out
/// exactly; under solid parts it is continued from the nearest see-through pixels.
fn behind(screen: &Picture, screen_left: i32, bar: &Picture, item: &Item) -> Picture {
    let (left, width) = (item.button.left, item.button.right - item.button.left);
    let mut behind = Picture::new(width, bar.height);
    for y in 0..bar.height {
        let known = |x: i32| {
            let (s, t) = (screen.at(left - screen_left + x, y), bar.at(left + x, y));
            let through = 1.0 - t[3] / 255.0;
            (through > 0.6).then(|| {
                let mut c: Px = std::array::from_fn(|i| ((s[i] - t[i]) / through).clamp(0.0, 255.0));
                c[3] = 255.0;
                c
            })
        };
        let row: Vec<Option<Px>> = (0..width).map(known).collect();
        for x in 0..width {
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
                // The line under an open app can fill the whole row.
                (None, None) => behind.at(x, y - 1),
            };
            behind.set(x, y, color);
        }
    }
    behind
}

/// Covers the whole button, so no difference to what Windows draws there can show.
fn draw_button(to: &mut Picture, g: &Growing, left: i32) {
    for y in 0..g.item.button.bottom.min(to.height) {
        for x in 0..g.behind.width {
            let mut c = over(g.rest.at(x, y), over(g.shade, g.behind.at(x, y)));
            c[3] = 255.0;
            to.set(g.item.button.left - left + x, y, c);
        }
    }
}

/// What the camera is asked: where the dock is, and which icons our own drawing covers.
struct Ask {
    at: RECT,
    busy: Vec<u64>,
}

struct Answer {
    items: Vec<Item>,
    /// `None` when something moved or covered the dock meanwhile.
    seen: Option<Seen>,
}

struct Seen {
    bar: Picture,
    /// What lies behind each icon that isn't busy.
    behind: Vec<(u64, Picture)>,
}

/// Whether the taskbar is the frontmost window at every icon. Our own window doesn't count,
/// because clicks fall through it.
fn is_uncovered(bar: HWND, at: &RECT, items: &[Item]) -> bool {
    items.iter().all(|i| unsafe {
        let x = at.left + (i.button.left + i.button.right) / 2;
        let y = at.top + (i.button.top + i.button.bottom) / 2;
        GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) == bar
    })
}

fn look(dock: &Dock, ask: &Ask) -> Result<Answer> {
    let items = dock.items()?;
    let before = is_uncovered(dock.bar, &ask.at, &items);
    let bar = picture(dock.bar);
    let left = items.iter().map(|i| i.button.left).min().unwrap_or(0);
    let right = items.iter().map(|i| i.button.right).max().unwrap_or(1);
    let screen = with_bitmap(right - left, bar.height, |dc| unsafe {
        let screen = GetDC(None);
        let (x, y) = (ask.at.left + left, ask.at.top);
        _ = BitBlt(dc, 0, 0, right - left, bar.height, Some(screen), x, y, SRCCOPY);
        ReleaseDC(None, screen);
    });
    let after = dock.items()?;
    if !before || items != after || rect_of(dock.bar) != ask.at || !is_uncovered(dock.bar, &ask.at, &after) {
        return Ok(Answer { items: after, seen: None });
    }
    let free = items.iter().filter(|i| !ask.busy.contains(&i.id));
    let behind = free.map(|i| (i.id, behind(&screen, left, &bar, i))).collect();
    Ok(Answer { items, seen: Some(Seen { bar, behind }) })
}

/// Reads Explorer and the screen without holding up the movement.
fn start_camera() -> (Sender<Ask>, Receiver<Answer>) {
    let (ask, asked) = channel::<Ask>();
    let (answer, answers) = channel();
    std::thread::spawn(move || {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let Ok(dock) = Dock::find() else { return };
        while let Ok(ask) = asked.recv() {
            let result = look(&dock, &ask).unwrap_or(Answer { items: vec![], seen: None });
            if answer.send(result).is_err() {
                break;
            }
        }
    });
    (ask, answers)
}

struct Overlay {
    window: HWND,
    /// Kept between frames: size, drawing context and pixels.
    paper: std::cell::Cell<Option<(i32, i32, HDC, *mut u32)>>,
}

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
            Ok(Self { window: h, paper: Default::default() })
        }
    }

    fn show(&self, x: i32, y: i32, picture: &Picture) {
        let size = SIZE { cx: picture.width, cy: picture.height };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let at = POINT { x, y };
        let paper = self.paper.get().filter(|p| (p.0, p.1) == (size.cx, size.cy)).unwrap_or_else(|| unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: 40, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());
            (size.cx, size.cy, dc, bits.cast()) // the old one leaks; good enough for a prototype
        });
        self.paper.set(Some(paper));
        unsafe {
            std::ptr::copy_nonoverlapping(picture.px.as_ptr(), paper.3, picture.px.len());
            _ = UpdateLayeredWindow(self.window, None, Some(&at), Some(&size), Some(paper.2), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            if !IsWindowVisible(self.window).as_bool() {
                _ = SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    /// Windows brings the taskbar to the front now and then, which would put the small icon on top.
    fn stay_in_front_of(&self, bar: HWND) -> bool {
        unsafe {
            let mut above = GetWindow(bar, GW_HWNDPREV).ok();
            while let Some(h) = above {
                if h == self.window {
                    return false;
                }
                above = GetWindow(h, GW_HWNDPREV).ok();
            }
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            _ = SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
        true
    }

    fn hide(&self) {
        unsafe { _ = ShowWindow(self.window, SW_HIDE) };
    }
}

/// An icon that is larger than normal or on its way.
struct Growing {
    item: Item,
    icon: Picture,
    rest: Picture,
    behind: Picture,
    /// The highlight we draw: as it was before the mouse came, so the active app stays marked.
    shade: Px,
    /// The highlight Windows draws under us right now.
    native: Px,
    left_at: Option<Instant>,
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
    let (ask, answers) = start_camera();
    let mut asked: Option<Instant> = None; // while an answer is outstanding
    let mut answered = Instant::now();
    let mut latest: Option<Picture> = None;
    let mut backgrounds: HashMap<u64, Picture> = HashMap::new();
    let mut shades: HashMap<u64, Px> = HashMap::new();
    let mut released: Vec<(u64, Instant)> = vec![];
    let mut raised = 0;
    let mut place = (rect_of(dock.bar), rect_of(dock.list));
    let mut calm_from = Instant::now();
    let mut hidden_by_change = 0;
    let mut hovered_at = (0, Instant::now());
    let (start, cpu) = (Instant::now(), cpu_ms());
    let mut items = dock.items()?;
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

        // Pictures taken while the dock slides or its icons move don't fit it afterwards. The
        // painted pill behind it arrives a moment later than the taskbar itself.
        let now = Instant::now();
        let mut change = None;
        if place != (bar, rect_of(dock.list)) {
            place = (bar, rect_of(dock.list));
            change = Some(Duration::from_millis(60));
        }
        // A screenshot tool or a fullscreen app came on top. Orbit Studio hides the pill for those
        // and needs a moment to bring it back.
        let drawn: Vec<Item> = growing.iter().map(|g| g.item).collect();
        if !is_out && !is_uncovered(dock.bar, &bar, &drawn) {
            change = Some(Duration::from_millis(300));
        }
        let answer = answers.try_iter().last();
        let is_new = answer.is_some();
        if let Some(answer) = answer {
            let is_current = asked.take().is_some_and(|at| at > calm_from);
            answered = now;
            if answer.items != items {
                items = answer.items;
                change = change.or(Some(Duration::from_millis(60)));
            }
            match answer.seen {
                _ if change.is_some() || !is_current => {}
                None => change = Some(Duration::from_millis(100)),
                Some(seen) => {
                    for g in &mut growing {
                        // Badges and the line under open apps change.
                        (g.icon, g.rest) = cut_icon(&seen.bar, &g.item, dock.icon);
                        g.native = highlight(&seen.bar, &g.item);
                    }
                    for (id, picture) in seen.behind {
                        if !growing.iter().any(|g| g.item.id == id) {
                            backgrounds.insert(id, picture);
                        }
                    }
                    for i in &items {
                        let is_busy = growing.iter().any(|g| g.item.id == i.id) || released.iter().any(|r| r.0 == i.id);
                        if !is_busy && hovered.is_none_or(|h| h.id != i.id) {
                            shades.insert(i.id, highlight(&seen.bar, i));
                        }
                    }
                    latest = Some(seen.bar);
                }
            }
        }
        if let Some(wait) = change {
            calm_from = calm_from.max(now + wait);
            hidden_by_change += u32::from(!growing.is_empty());
            growing.clear();
            latest = None;
            backgrounds.clear();
        }
        let is_still = now >= calm_from;
        if is_out {
            growing.clear();
        }
        // Also a little above the dock, so everything is ready when the mouse arrives.
        let in_dock = !is_out && items.iter().any(|i| x >= i.button.left - 40 && x < i.button.right + 40) && y >= -80;
        if !in_dock && growing.is_empty() {
            // Old pictures are no use at the next visit.
            latest = None;
            backgrounds.clear();
        }
        if let Some(h) = hovered && hovered_at.0 != h.id {
            hovered_at = (h.id, now);
        }
        let is_calm = hovered_at.1.elapsed() > Duration::from_millis(500);
        let pause = if is_calm { 150 } else { 20 };
        released.retain(|r| r.1.elapsed() < Duration::from_millis(60));
        if is_still && (in_dock || !growing.is_empty()) && asked.is_none() && (latest.is_none() || answered.elapsed() > Duration::from_millis(pause)) {
            // An icon that shrank just now may still be on the screen for a moment.
            let busy = growing.iter().map(|g| g.item.id).chain(released.iter().map(|r| r.0)).collect();
            _ = ask.send(Ask { at: bar, busy });
            asked = Some(Instant::now());
        }
        // From the current list: the icons may have moved just now.
        let hovered = hovered.filter(|h| is_still && items.contains(h));
        if let Some(item) = hovered
            && !growing.iter().any(|g| g.item.id == item.id)
            && let Some(bar) = &latest
            && let Some(behind) = backgrounds.remove(&item.id)
        {
            let (icon, rest) = cut_icon(bar, &item, dock.icon);
            growing.push(Growing {
                item,
                icon,
                rest,
                behind,
                shade: shades.get(&item.id).copied().unwrap_or_default(),
                native: highlight(bar, &item),
                left_at: None,
                scale: 1.0,
            });
        }
        let step = 1.0 - (-last.elapsed().as_secs_f32() * 1000.0 / GROW_MS).exp();
        last = Instant::now();
        let mut is_moving = false;
        growing.retain_mut(|g| {
            let is_hovered = hovered.is_some_and(|h| h.id == g.item.id);
            let goal = if is_hovered { target } else { 1.0 };
            is_moving |= (g.scale - goal).abs() > 0.002;
            g.scale = if (g.scale - goal).abs() > 0.002 { g.scale + (goal - g.scale) * step } else { goal };
            g.left_at = if is_hovered { None } else { g.left_at.or(Some(Instant::now())) };
            // Before we uncover the button, our highlight has to match the one Windows fades out.
            let far = (0..4).any(|i| (g.shade[i] - g.native[i]).abs() > 1.0);
            if !is_hovered && g.scale == 1.0 {
                g.shade = std::array::from_fn(|i| g.shade[i] + (g.native[i] - g.shade[i]) * step);
            }
            let waited = g.left_at.is_some_and(|t| t.elapsed() > Duration::from_millis(900));
            let settled = g.left_at.is_some_and(|t| t.elapsed() > Duration::from_millis(250));
            let stays = is_hovered || g.scale > 1.0 || (!waited && (far || !settled));
            is_moving |= !is_hovered;
            if !stays {
                released.push((g.item.id, Instant::now()));
            }
            stays
        });
        if growing.is_empty() {
            overlay.hide();
            let c = cpu_ms();
            std::thread::sleep(Duration::from_millis(if in_dock { 4 } else { 30 }));
            if !in_dock {
                away_cpu = (away_cpu.0 + cpu_ms() - c, away_cpu.1 + 30.0);
            }
            last = Instant::now();
            continue;
        }
        if !is_moving && !is_new {
            std::thread::sleep(Duration::from_millis(8));
            raised += u32::from(overlay.stay_in_front_of(dock.bar));
            continue;
        }
        // Always the whole dock: a window that keeps its size can't flicker while changing it.
        let left = items.iter().map(|i| i.button.left).min().unwrap_or(0);
        let right = items.iter().map(|i| i.button.right).max().unwrap_or(1);
        let mut frame = Picture::new(right - left, bar.bottom - bar.top);
        for g in &growing {
            draw_button(&mut frame, g, left);
        }
        for g in &growing {
            draw_scaled(&mut frame, &g.icon, &g.item, left, g.scale);
        }
        overlay.show(bar.left + left, bar.top, &frame);
        raised += u32::from(overlay.stay_in_front_of(dock.bar));
        work.push(begin.elapsed().as_secs_f32() * 1000.0);
        if is_moving {
            unsafe { _ = DwmFlush() }; // wait for the next screen refresh
            frames.push(begin.elapsed().as_secs_f32() * 1000.0);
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
    println!("brought back to the front: {raised} times; hidden because the dock changed: {hidden_by_change} times");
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
        let (icon, _) = cut_icon(&bar, item, dock.icon);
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
        Some("short") => follow(&dock, target, 6.0, false),
        Some("sheet") => sheet(&dock, target, args.get(3).map_or("sheet.bmp", |f| f)),
        _ => {
            println!("run, demo or sheet; see README.md");
            Ok(())
        }
    }
}
