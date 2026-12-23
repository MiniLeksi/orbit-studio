//! Window background effects that Windows 10 has no documented function for.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::core::{BOOL, s, w};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum Accent {
    Disabled = 0,
    Transparent = 2,
    /// Windows also has an acrylic effect (4), but it ignores the shape of the window.
    Blur = 3,
}

const WCA_ACCENT_POLICY: u32 = 19;

#[repr(C)]
struct AccentPolicy {
    state: i32,
    flags: u32,
    color: u32,
    animation: u32,
}

#[repr(C)]
struct CompositionAttribute {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

/// `SetWindowCompositionAttribute` has no import library, so it is looked up by name.
pub fn set(h: HWND, accent: Accent) {
    type SetAttribute = unsafe extern "system" fn(HWND, *mut CompositionAttribute) -> BOOL;
    let mut policy = AccentPolicy {
        state: accent as i32,
        flags: 2,
        color: 0,
        animation: 0,
    };
    let mut attribute = CompositionAttribute {
        attribute: WCA_ACCENT_POLICY,
        data: (&raw mut policy).cast(),
        size: size_of::<AccentPolicy>(),
    };
    unsafe {
        let function = GetModuleHandleW(w!("user32.dll"))
            .ok()
            .and_then(|user32| GetProcAddress(user32, s!("SetWindowCompositionAttribute")));
        if let Some(function) = function {
            let set: SetAttribute = std::mem::transmute(function);
            _ = set(h, &mut attribute);
        }
    }
}
