//! The part of a sticky note that is typed on: Windows' own text field, which brings every
//! keyboard language, the clipboard and undo. It can't be see-through, so it sits in a window of
//! its own on top of the painted card.

use std::cell::Cell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::card_window::{Event, keep_order, report};
use crate::look::Color;
use crate::surface::create_window;

thread_local! {
    /// All notes have the same color, and their windows are asked for it while they paint.
    static PAPER: Cell<Color> = const { Cell::new(Color::new(0, 0, 0)) };
}

const FONT_SIZE: i32 = 15;
const SAVE_TIMER: usize = 1;
const SAVE_AFTER_MS: u32 = 1000;
/// Far more than fits on a note, but Windows' text field gets slow with endless text.
const LONGEST: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    Undo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

pub struct Note {
    pub window: HWND,
    field: HWND,
    font: HFONT,
}

impl Note {
    /// `text` is `None` when the saved text can't be read; then nothing can be typed either.
    pub fn create(card: HWND, text: Option<&str>) -> Result<Self> {
        let class = w!("OrbitStudioNote");
        let style = WINDOW_EX_STYLE(0);
        let window = create_window(class, w!("Orbit Studio note"), style, Some(procedure))?;
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, card.0 as isize);
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let style = (ES_MULTILINE | ES_AUTOVSCROLL) as u32;
            let field = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                None,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                0,
                0,
                0,
                0,
                Some(window),
                None,
                Some(instance),
                None,
            )?;
            _ = SetWindowSubclass(field, Some(field_procedure), 0, card.0 as usize);
            SendMessageW(field, EM_SETLIMITTEXT, Some(WPARAM(LONGEST)), None);
            let shown =
                text.unwrap_or("This note can't be read right now. Its file was left as it is.");
            SetWindowTextW(field, &HSTRING::from(shown))?;
            if text.is_none() {
                SendMessageW(field, EM_SETREADONLY, Some(WPARAM(1)), None);
            }
            Ok(Self {
                window,
                field,
                font: HFONT::default(),
            })
        }
    }

    /// Fits the text field into its window; `width` and `height` are pixels.
    pub fn resize(&mut self, width: i32, height: i32, dpi: i32) -> Result<()> {
        unsafe {
            let font = CreateFontW(
                -FONT_SIZE * dpi / 96,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let new = (Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            SendMessageW(self.field, WM_SETFONT, new.0, new.1);
            _ = DeleteObject(std::mem::replace(&mut self.font, font).into());
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.window, None, 0, 0, width, height, flags)?;
            SetWindowPos(self.field, None, 0, 0, width, height, flags)
        }
    }

    /// The text gets light or dark, whichever reads better on `paper`.
    pub fn set_paper(&self, paper: Color) {
        PAPER.set(paper);
        unsafe { _ = InvalidateRect(Some(self.field), None, true) };
    }

    pub fn start_typing(&self) {
        unsafe {
            _ = SetForegroundWindow(self.window);
            _ = SetFocus(Some(self.field));
        }
    }

    pub fn text(&self) -> String {
        unsafe {
            let mut units = vec![0u16; GetWindowTextLengthW(self.field) as usize + 1];
            let length = GetWindowTextW(self.field, &mut units) as usize;
            String::from_utf16_lossy(&units[..length])
        }
    }

    /// Whether something was typed since the last `mark_saved`.
    pub fn is_changed(&self) -> bool {
        unsafe { SendMessageW(self.field, EM_GETMODIFY, None, None) }.0 != 0
    }

    pub fn mark_saved(&self) {
        unsafe {
            SendMessageW(self.field, EM_SETMODIFY, Some(WPARAM(0)), None);
            _ = KillTimer(Some(self.window), SAVE_TIMER);
        }
    }

    pub fn edit(&self, action: Edit) {
        let (message, l) = match action {
            Edit::Undo => (EM_UNDO, 0),
            Edit::Cut => (WM_CUT, 0),
            Edit::Copy => (WM_COPY, 0),
            Edit::Paste => (WM_PASTE, 0),
            Edit::SelectAll => (EM_SETSEL, -1),
        };
        self.start_typing();
        unsafe { SendMessageW(self.field, message, Some(WPARAM(0)), Some(LPARAM(l))) };
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        unsafe {
            _ = DestroyWindow(self.window);
            _ = DeleteObject(self.font.into());
        }
    }
}

fn card_of(window: HWND) -> HWND {
    HWND(unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut _)
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COMMAND if l.0 != 0 => match (w.0 >> 16) as u32 {
                // Starts over with every key, and repeats until `mark_saved` ends it.
                EN_CHANGE => _ = SetTimer(Some(h), SAVE_TIMER, SAVE_AFTER_MS, None),
                EN_KILLFOCUS => report(card_of(h), Event::Save, LPARAM(0)),
                _ => {}
            },
            WM_TIMER => report(card_of(h), Event::Save, LPARAM(0)),
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let dc = HDC(w.0 as *mut _);
                let paper = PAPER.get();
                SetTextColor(dc, COLORREF(paper.contrast().to_colorref()));
                SetBkColor(dc, COLORREF(paper.to_colorref()));
                SetDCBrushColor(dc, COLORREF(paper.to_colorref()));
                return LRESULT(GetStockObject(DC_BRUSH).0 as isize);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_WINDOWPOSCHANGING => keep_order(l),
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}

/// Adds to the text field what it lacks: Ctrl+A, and our own menu.
unsafe extern "system" fn field_procedure(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    card: usize,
) -> LRESULT {
    const CTRL_A: usize = 1;
    unsafe {
        match m {
            WM_CHAR if w.0 == CTRL_A => {
                SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)))
            }
            WM_CONTEXTMENU => {
                report(HWND(card as *mut _), Event::Menu, LPARAM(0));
                LRESULT(0)
            }
            _ => DefSubclassProc(h, m, w, l),
        }
    }
}
