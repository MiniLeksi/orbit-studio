//! A small popup with a slider. It closes when the user clicks elsewhere.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::look::LOWEST_OPACITY;

/// Sent to the owner with the new opacity in WPARAM; LPARAM is 1 once the choice is final.
pub const MESSAGE: u32 = WM_APP + 5;
/// Missing from the bindings; the first message a control may define for itself.
const TBM_GETPOS: u32 = WM_USER;
const SLIDER: i32 = 1;
const LABEL: i32 = 2;

pub fn open(owner: HWND, opacity: u8) -> Result<()> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        });
        let class = w!("OrbitStudioOpacity");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpszClassName: class,
            ..Default::default()
        });

        let px = |v: i32| v * GetDpiForSystem() as i32 / 96;
        let (width, height) = (px(260), px(80));
        let mut mouse = POINT::default();
        GetCursorPos(&mut mouse)?;
        let x = (mouse.x - width / 2).clamp(0, GetSystemMetrics(SM_CXSCREEN) - width);
        let y = (mouse.y - height - px(20)).max(0);
        let style = WS_POPUP | WS_BORDER;
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("Opacity"),
            style,
            x,
            y,
            width,
            height,
            Some(owner),
            None,
            Some(instance),
            None,
        )?;
        let control = |class: PCWSTR, id: i32, y: i32, height: i32| {
            let (id, style) = (HMENU(id as usize as *mut _), WS_CHILD | WS_VISIBLE);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!(""),
                style,
                px(12),
                px(y),
                px(234),
                px(height),
                Some(window),
                Some(id),
                Some(instance),
                None,
            )
        };
        let label = control(w!("STATIC"), LABEL, 10, 20)?;
        let slider = control(TRACKBAR_CLASSW, SLIDER, 36, 32)?;
        let font = GetStockObject(DEFAULT_GUI_FONT).0 as usize;
        SendMessageW(label, WM_SETFONT, Some(WPARAM(font)), None);
        let range = i32::from(LOWEST_OPACITY) | 100 << 16;
        SendMessageW(
            slider,
            TBM_SETRANGE,
            Some(WPARAM(0)),
            Some(LPARAM(range as isize)),
        );
        SendMessageW(slider, TBM_SETPAGESIZE, None, Some(LPARAM(5)));
        SendMessageW(
            slider,
            TBM_SETPOS,
            Some(WPARAM(1)),
            Some(LPARAM(opacity as isize)),
        );
        show_value(window, opacity.into());
        _ = ShowWindow(window, SW_SHOW);
        _ = SetForegroundWindow(window);
        SetFocus(Some(slider))?;
    }
    Ok(())
}

fn show_value(window: HWND, opacity: usize) {
    unsafe {
        _ = SetDlgItemTextW(
            window,
            LABEL,
            &HSTRING::from(format!("Opacity: {opacity}%")),
        )
    };
}

fn value(window: HWND) -> usize {
    unsafe { SendDlgItemMessageW(window, SLIDER, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as usize }
}

fn tell_owner(window: HWND, is_final: bool) {
    unsafe {
        if let Ok(owner) = GetWindow(window, GW_OWNER) {
            let last = LPARAM(is_final.into());
            _ = PostMessageW(Some(owner), MESSAGE, WPARAM(value(window)), last);
        }
    }
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_HSCROLL => {
            show_value(h, value(h));
            tell_owner(h, false);
        }
        WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => {
            unsafe { _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        WM_CLOSE => {
            tell_owner(h, true);
            unsafe { _ = DestroyWindow(h) };
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}
