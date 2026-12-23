//! Throwaway prototype for I-001. Questions: do rounded corners look smooth, can the tray be
//! its own pill, does hiding the dock flicker? Not a base for the real app.
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::{
    Com::*, Console::*, Diagnostics::ToolHelp::*, LibraryLoader::*, Threading::*,
};
use windows::Win32::UI::{Accessibility::*, HiDpi::*, Shell::*, WindowsAndMessaging::*};
use windows::core::{BOOL, PCWSTR, s, w};

static STOP: AtomicBool = AtomicBool::new(false);
static DONE: AtomicBool = AtomicBool::new(false);
const PURPLE: (u8, u8, u8) = (0x4A, 0x2A, 0x86);
const ALPHA: u8 = 0xBF;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn child(parent: HWND, class: PCWSTR) -> Res<HWND> {
    Ok(unsafe { FindWindowExW(Some(parent), None, class, PCWSTR::null())? })
}
fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { _ = GetWindowRect(h, &mut r) };
    r
}
fn width(r: &RECT) -> i32 {
    r.right - r.left
}

struct Parts {
    tray: HWND,
    /// Start, search and task view, in display order.
    buttons: Vec<HWND>,
    task_area: HWND,
    list: HWND,
    notify: HWND,
}

impl Parts {
    fn find() -> Res<Self> {
        let tray = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())? };
        let mut buttons = vec![child(tray, w!("Start"))?];
        let mut others = vec![];
        let mut prev = None;
        while let Ok(h) =
            unsafe { FindWindowExW(Some(tray), prev, w!("TrayButton"), PCWSTR::null()) }
        {
            if unsafe { IsWindowVisible(h) }.as_bool() {
                others.push(h);
            }
            prev = Some(h);
        }
        others.sort_by_key(|h| rect(*h).left);
        buttons.extend(others);
        let rebar = child(tray, w!("ReBarWindow32"))?;
        let task_area = child(rebar, w!("MSTaskSwWClass"))?;
        let list = child(task_area, w!("MSTaskListWClass"))?;
        let notify = child(tray, w!("TrayNotifyWnd"))?;
        Ok(Self {
            tray,
            buttons,
            task_area,
            list,
            notify,
        })
    }

    /// Puts the start buttons and icon list at `x`, relative to the taskbar.
    fn place(&self, x: i32, list_x: i32) -> bool {
        let origin = rect(self.tray).left;
        let mut moved = false;
        let mut next = x;
        for b in &self.buttons {
            let r = rect(*b);
            if r.left - origin != next {
                move_to(*b, next);
                moved = true;
            }
            next += width(&r);
        }
        if rect(self.list).left - rect(self.task_area).left != list_x {
            move_to(self.list, list_x);
            moved = true;
        }
        moved
    }
}

fn move_to(h: HWND, x: i32) {
    let flags =
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | SWP_NOSENDCHANGING;
    unsafe { _ = SetWindowPos(h, None, x, 0, 0, 0, flags) };
}

/// Total width of the visible icons; the list window itself is always as wide as the bar.
fn icons_width(uia: &IUIAutomation, list: HWND) -> Res<(i32, i32)> {
    unsafe {
        let el = uia.ElementFromHandle(list)?;
        let all = el.FindAll(TreeScope_Children, &uia.CreateTrueCondition()?)?;
        let (mut l, mut r, mut n) = (i32::MAX, i32::MIN, 0);
        for i in 0..all.Length()? {
            let b = all.GetElement(i)?.CurrentBoundingRectangle()?;
            if b.right > b.left {
                l = l.min(b.left);
                r = r.max(b.right);
                n += 1;
            }
        }
        Ok((if n == 0 { 0 } else { r - l }, n))
    }
}

#[repr(C)]
struct Accent {
    state: i32,
    flags: u32,
    abgr: u32,
    animation: u32,
}
#[repr(C)]
struct AttrData {
    attr: u32,
    data: *mut c_void,
    size: usize,
}
fn set_accent(h: HWND, state: i32, alpha: u8) {
    type F = unsafe extern "system" fn(HWND, *mut AttrData) -> BOOL;
    let (r, g, b) = PURPLE;
    let mut a = Accent {
        state,
        flags: 2,
        abgr: u32::from_be_bytes([alpha, b, g, r]),
        animation: 0,
    };
    let mut d = AttrData {
        attr: 19,
        data: (&raw mut a).cast(),
        size: size_of::<Accent>(),
    };
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return;
        };
        if let Some(p) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) {
            let f: F = std::mem::transmute(p);
            _ = f(h, &mut d);
        }
    }
}

fn appbar(msg: u32, state: u32) -> usize {
    let mut d = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.unwrap_or_default(),
        lParam: LPARAM(state as isize),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(msg, &mut d) }
}
fn state_file() -> PathBuf {
    std::env::temp_dir().join("orbit-taskbar-spike.state")
}

fn restore() -> Res<()> {
    let p = Parts::find()?;
    unsafe {
        SetWindowRgn(p.tray, None, true);
        p.place(0, 0);
        set_accent(p.tray, 0, 0);
        if let Ok(s) = std::fs::read_to_string(state_file()) {
            appbar(ABM_SETSTATE, s.trim().parse()?);
            std::fs::remove_file(state_file())?;
        }
        _ = PostMessageW(Some(p.tray), WM_THEMECHANGED, WPARAM(0), LPARAM(0));
    }
    Ok(())
}
struct RestoreOnDrop;
impl Drop for RestoreOnDrop {
    fn drop(&mut self) {
        match restore() {
            Ok(()) => println!("Taskbar restored."),
            Err(e) => println!("Restore failed ({e}). Restart Windows Explorer from Task Manager."),
        }
        DONE.store(true, SeqCst);
    }
}
unsafe extern "system" fn on_ctrl(_: u32) -> BOOL {
    STOP.store(true, SeqCst);
    // Closing the console kills the process once this returns, so wait for the restore.
    for _ in 0..40 {
        if DONE.load(SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true.into()
}

fn running(name: &str) -> Res<bool> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok && !found {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            found = String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(name);
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        CloseHandle(snap)?;
        Ok(found)
    }
}

unsafe extern "system" fn find_maximized(h: HWND, out: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(h).as_bool() && IsZoomed(h).as_bool() && !IsIconic(h).as_bool() {
            let mut cloaked = 0u32;
            _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            if cloaked == 0 {
                *(out.0 as *mut bool) = true;
                return false.into();
            }
        }
    }
    true.into()
}
fn any_maximized() -> bool {
    let mut found = false;
    unsafe { _ = EnumWindows(Some(find_maximized), LPARAM(&raw mut found as isize)) };
    found
}

/// Pill rectangle relative to the taskbar.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pill(i32, i32, i32, i32);

fn cut(tray: HWND, pills: &[Pill], radius: i32) {
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for p in pills {
            let one = CreateRoundRectRgn(p.0, p.1, p.2 + 1, p.3 + 1, radius * 2, radius * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            _ = DeleteObject(one.into());
        }
        // The system owns the region after this call.
        SetWindowRgn(tray, Some(all), true);
    }
}

/// How much of the pixel centered at (x, y) lies inside the rounded pill, 0..=1.
fn coverage(p: &Pill, radius: f32, x: f32, y: f32) -> f32 {
    let (cx, cy) = ((p.0 + p.2) as f32 / 2.0, (p.1 + p.3) as f32 / 2.0);
    let (hw, hh) = ((p.2 - p.0) as f32 / 2.0, (p.3 - p.1) as f32 / 2.0);
    let dx = (x - cx).abs() - (hw - radius);
    let dy = (y - cy).abs() - (hh - radius);
    let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
    (0.5 - outside).clamp(0.0, 1.0)
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
/// Click-through window holding the smooth pill background, kept right behind the taskbar.
fn backdrop() -> Res<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("OrbitSpikeBackdrop");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: class,
            ..Default::default()
        });
        let ex =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let h = CreateWindowExW(
            ex,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(inst),
            None,
        )?;
        _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        Ok(h)
    }
}
fn paint(h: HWND, at: &RECT, pills: &[Pill], radius: i32) -> Res<()> {
    let (wd, ht) = (width(at), at.bottom - at.top);
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: wd,
                biHeight: -ht,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let px = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (wd * ht) as usize);
        for y in 0..ht {
            for x in 0..wd {
                let c = pills
                    .iter()
                    .map(|p| coverage(p, radius as f32, x as f32 + 0.5, y as f32 + 0.5))
                    .fold(0.0, f32::max);
                let a = c * ALPHA as f32 / 255.0;
                let m = |v: u8| (v as f32 * a) as u8;
                px[(y * wd + x) as usize] =
                    u32::from_be_bytes([(a * 255.0) as u8, m(PURPLE.0), m(PURPLE.1), m(PURPLE.2)]);
            }
        }
        let old = SelectObject(dc, bmp.into());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let done = UpdateLayeredWindow(
            h,
            Some(screen),
            Some(&POINT {
                x: at.left,
                y: at.top,
            }),
            Some(&SIZE { cx: wd, cy: ht }),
            Some(dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        _ = DeleteObject(bmp.into());
        _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        done?;
    }
    Ok(())
}

fn cpu_ms() -> u64 {
    let (mut a, mut b, mut k, mut u) = Default::default();
    unsafe { _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u) };
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 10_000;
    t(k) + t(u)
}

fn run(smooth: bool, hide: bool, seconds: u64) -> Res<()> {
    if running("NiceTaskbar.exe")? {
        return Err("NiceTaskbar is running. Exit it from its tray menu first.".into());
    }
    if !state_file().exists() {
        std::fs::write(state_file(), appbar(ABM_GETSTATE, 0).to_string())?;
    }
    unsafe { SetConsoleCtrlHandler(Some(on_ctrl), true)? };
    let p = Parts::find()?;
    let uia: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)? };
    let _guard = RestoreOnDrop;
    let back = if smooth { Some(backdrop()?) } else { None };
    let px = |v: i32| v * unsafe { GetDpiForWindow(p.tray) } as i32 / 96;
    println!("Running for {seconds} s. Press Ctrl+C to stop early.");

    let start = Instant::now();
    let (mut icons, mut slow) = (0, None::<Instant>);
    let (mut was_max, mut shown, mut fixes) = (None, (RECT::default(), vec![]), 0);
    while !STOP.load(SeqCst) && start.elapsed().as_secs() < seconds {
        if !unsafe { IsWindow(Some(p.tray)) }.as_bool() {
            return Err("Explorer restarted".into());
        }
        if slow.is_none_or(|t| t.elapsed() > Duration::from_millis(300)) {
            slow = Some(Instant::now());
            icons = icons_width(&uia, p.list).map(|v| v.0).unwrap_or(icons);
            set_accent(p.tray, 2, if smooth { 0 } else { ALPHA });
            let max = any_maximized();
            if was_max != Some(max) {
                was_max = Some(max);
                if hide {
                    appbar(
                        ABM_SETSTATE,
                        if max { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP },
                    );
                }
            }
        }
        let bar = rect(p.tray);
        let lead: i32 = p.buttons.iter().map(|b| width(&rect(*b))).sum();
        let x = (width(&bar) - lead - icons) / 2;
        let list_x = x + lead - (rect(p.task_area).left - bar.left);
        fixes += p.place(x, list_x) as u32;

        let h = bar.bottom - bar.top;
        let full = was_max == Some(true) && !hide;
        let pills = if full {
            vec![Pill(0, 0, width(&bar), h)]
        } else {
            let n = rect(p.notify);
            let (top, bottom, pad) = (px(1), h - px(3), px(6));
            vec![
                Pill(x - pad, top, x + lead + icons + pad, bottom),
                Pill(n.left - bar.left - pad, top, width(&bar) - px(5), bottom),
            ]
        };
        let radius = if full { 0 } else { px(12) };
        if shown != (bar, pills.clone()) {
            match back {
                Some(b) => paint(b, &bar, &pills, radius)?,
                None if shown.1 != pills => cut(p.tray, &pills, radius),
                None => {}
            }
            shown = (bar, pills);
        }
        unsafe {
            if let Some(b) = back
                && GetWindow(p.tray, GW_HWNDNEXT).ok() != Some(b)
            {
                let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                _ = SetWindowPos(b, Some(p.tray), 0, 0, 0, 0, f);
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let t = start.elapsed().as_millis() as f64;
    println!(
        "Repositioned {fixes} times; CPU {:.2}% of one core.",
        cpu_ms() as f64 * 100.0 / t
    );
    Ok(())
}

fn inspect() -> Res<()> {
    let p = Parts::find()?;
    let uia: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL)? };
    println!("taskbar {:?}", rect(p.tray));
    for b in &p.buttons {
        println!("button  {:?}", rect(*b));
    }
    println!("icons   (width, count) {:?}", icons_width(&uia, p.list)?);
    println!("tray    {:?}", rect(p.notify));
    println!("maximized window open: {}", any_maximized());
    println!("auto-hide state: {}", appbar(ABM_GETSTATE, 0));
    println!("NiceTaskbar running: {}", running("NiceTaskbar.exe")?);
    Ok(())
}

fn main() {
    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |s: &str| args.iter().any(|a| a == s);
    let seconds = args.iter().find_map(|a| a.parse().ok()).unwrap_or(60);
    let result = match args.first().map(String::as_str) {
        Some("inspect") => inspect(),
        Some("restore") => restore(),
        Some("run") => run(!has("cut"), !has("keep"), seconds),
        _ => Err(
            "Usage: taskbar-spike inspect | restore | run [smooth|cut] [hide|keep] [seconds]"
                .into(),
        ),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pill_edges_are_antialiased() {
        let p = Pill(0, 0, 100, 40);
        assert_eq!(coverage(&p, 12.0, 50.5, 20.5), 1.0);
        assert_eq!(coverage(&p, 12.0, 0.5, 0.5), 0.0);
        let partial = (0..12)
            .flat_map(|y| (0..12).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let c = coverage(&p, 12.0, *x as f32 + 0.5, *y as f32 + 0.5);
                c > 0.0 && c < 1.0
            })
            .count();
        assert!(partial > 5);
    }
}
