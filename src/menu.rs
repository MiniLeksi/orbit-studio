//! The menu behind the tray icon.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

use crate::look::{Color, Style, palette};
use crate::note::Edit;
use crate::parts::Part;
use crate::settings::{Settings, WhenMaximized};
use crate::widget_store::{Kind, PictureSize};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    SetStyle(Style),
    SetColor(Color),
    PickColor,
    AdjustOpacity,
    TogglePart(Part),
    SetWhenMaximized(WhenMaximized),
    SetStartWithWindows(bool),
    ToggleMusicCard,
    AddNote,
    AddPicture,
    Exit,
}

/// What the menu shows besides the settings.
#[derive(Clone, Copy, Default, Debug)]
pub struct State {
    pub starts_with_windows: bool,
    /// The dialog for choosing a picture is open.
    pub is_picking: bool,
    pub has_music_card: bool,
    /// The keys that close the program also when it is frozen belong to us.
    pub has_emergency_keys: bool,
}

/// What the menu of a desktop card offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardCommand {
    Edit(Edit),
    SetSize(PictureSize),
    ChangePicture,
    Remove,
}

/// Builds a menu. Windows identifies an item by a number: its place in `commands`, plus one.
struct Builder<C> {
    commands: Vec<C>,
    swatches: Vec<HBITMAP>,
}

impl<C: Copy> Builder<C> {
    fn new() -> Self {
        Self {
            commands: vec![],
            swatches: vec![],
        }
    }

    fn id(&mut self, command: C) -> usize {
        self.commands.push(command);
        self.commands.len()
    }

    fn item(&mut self, menu: HMENU, text: &str, command: C) -> Result<()> {
        let id = self.id(command);
        unsafe { AppendMenuW(menu, MF_STRING, id, &HSTRING::from(text)) }
    }

    /// One of several choices, marked with a dot when it is the current one.
    fn choice(&mut self, menu: HMENU, text: &str, command: C, current: bool) -> Result<()> {
        self.item(menu, text, command)?;
        if current {
            let id = self.commands.len() as u32;
            unsafe { CheckMenuRadioItem(menu, id, id, id, MF_BYCOMMAND.0)? };
        }
        Ok(())
    }

    /// Something that is on or off, marked with a check when it is on.
    fn switch(&mut self, menu: HMENU, text: &str, command: C, on: bool) -> Result<()> {
        self.item(menu, text, command)?;
        if on {
            let id = self.commands.len() as u32;
            unsafe { CheckMenuItem(menu, id, (MF_BYCOMMAND | MF_CHECKED).0) };
        }
        Ok(())
    }

    /// Grays out the item added last.
    fn disable_last(&self, menu: HMENU) {
        let id = self.commands.len() as u32;
        unsafe { _ = EnableMenuItem(menu, id, MF_BYCOMMAND | MF_GRAYED) };
    }

    /// Shows `menu` at the mouse and waits for a choice. Messages keep flowing meanwhile.
    fn ask(&self, menu: HMENU, owner: HWND) -> Result<Option<C>> {
        unsafe {
            let mut at = POINT::default();
            GetCursorPos(&mut at)?;
            // Without this the menu stays open when the user clicks elsewhere.
            _ = SetForegroundWindow(owner);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
            let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, owner, None);
            DestroyMenu(menu)?;
            let index = (chosen.0 as usize).checked_sub(1);
            Ok(index.and_then(|i| self.commands.get(i).copied()))
        }
    }
}

impl Builder<Command> {
    fn parts(&mut self, menu: HMENU, settings: &Settings) -> Result<()> {
        for part in Part::ALL {
            if part == Part::Dock {
                separator(menu)?;
            }
            let on = settings.parts.is_on(part);
            // Indented under the part it needs.
            let text = match part.base() {
                Some(_) => format!("    {}", part.label()),
                None => part.label().into(),
            };
            self.switch(menu, &text, Command::TogglePart(part), on)?;
            if part.base().is_some_and(|base| !settings.parts.is_on(base)) {
                self.disable_last(menu);
            }
        }
        Ok(())
    }

    fn swatch(&mut self, menu: HMENU, color: Color, current: Color, column: bool) -> Result<()> {
        let bitmap = swatch_bitmap(color, color == current)?;
        self.swatches.push(bitmap);
        let id = self.id(Command::SetColor(color));
        let flags = MF_BITMAP | if column { MF_MENUBREAK } else { MF_STRING };
        unsafe { AppendMenuW(menu, flags, id, PCWSTR(bitmap.0 as *const u16)) }
    }

    fn build(&mut self, settings: &Settings, state: State) -> Result<HMENU> {
        let menu = unsafe { CreatePopupMenu()? };
        let look = settings.look;

        let styles = submenu(menu, "Style", true)?;
        for style in Style::ALL {
            let command = Command::SetStyle(style);
            self.choice(styles, style.name(), command, style == look.style)?;
        }

        let colors = submenu(menu, "Color", true)?;
        without_check_column(colors)?;
        for (x, column) in palette().into_iter().enumerate() {
            for (y, color) in column.into_iter().enumerate() {
                self.swatch(colors, color, look.color, x > 0 && y == 0)?;
            }
        }
        let recent = submenu(menu, "Recent colors", !settings.recent_colors.is_empty())?;
        without_check_column(recent)?;
        for color in &settings.recent_colors {
            self.swatch(recent, *color, look.color, false)?;
        }
        self.item(menu, "Custom color...", Command::PickColor)?;
        let opacity = format!("Opacity: {}%", look.opacity);
        self.item(menu, &opacity, Command::AdjustOpacity)?;
        if look.style == Style::Opaque {
            self.disable_last(menu);
        }
        separator(menu)?;

        let parts = submenu(menu, "Show", true)?;
        self.parts(parts, settings)?;
        let widgets = submenu(menu, "Widgets", true)?;
        let toggle = Command::ToggleMusicCard;
        self.switch(widgets, "Music", toggle, state.has_music_card)?;
        self.item(widgets, "Add note", Command::AddNote)?;
        self.item(widgets, "Add picture...", Command::AddPicture)?;
        if state.is_picking {
            self.disable_last(widgets);
        }
        let has_dock = settings.parts.shows(Part::Dock);
        let maximized = submenu(menu, "When a window is maximized", has_dock)?;
        for (text, choice) in [
            ("Hide the dock", WhenMaximized::HideDock),
            ("Keep the dock visible", WhenMaximized::KeepDock),
        ] {
            let command = Command::SetWhenMaximized(choice);
            self.choice(maximized, text, command, choice == settings.when_maximized)?;
        }
        let starts = state.starts_with_windows;
        let toggle = Command::SetStartWithWindows(!starts);
        self.switch(menu, "Start with Windows", toggle, starts)?;
        separator(menu)?;
        self.item(menu, exit_label(state.has_emergency_keys), Command::Exit)?;
        Ok(menu)
    }
}

/// The menu is where the keys are learned, so they are named beside what they do.
fn exit_label(has_keys: bool) -> &'static str {
    if has_keys {
        "Exit\tCtrl+Alt+Shift+O"
    } else {
        "Exit"
    }
}

impl<C> Drop for Builder<C> {
    fn drop(&mut self) {
        for bitmap in &self.swatches {
            unsafe { _ = DeleteObject((*bitmap).into()) };
        }
    }
}

fn separator(menu: HMENU) -> Result<()> {
    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }
}

/// The parent menu destroys its submenus together with itself.
fn submenu(parent: HMENU, text: &str, enabled: bool) -> Result<HMENU> {
    unsafe {
        let menu = CreatePopupMenu()?;
        let flags = MF_POPUP | if enabled { MF_ENABLED } else { MF_GRAYED };
        AppendMenuW(parent, flags, menu.0 as usize, &HSTRING::from(text))?;
        Ok(menu)
    }
}

fn without_check_column(menu: HMENU) -> Result<()> {
    let info = MENUINFO {
        cbSize: size_of::<MENUINFO>() as u32,
        fMask: MIM_STYLE,
        dwStyle: MNS_NOCHECK,
        ..Default::default()
    };
    unsafe { SetMenuInfo(menu, &info) }
}

/// A square of the color. The current one gets a frame that contrasts with it.
fn swatch_bitmap(color: Color, current: bool) -> Result<HBITMAP> {
    let size = 20 * unsafe { GetDpiForSystem() } as i32 / 96;
    let frame = if color.is_light() {
        0x0000_0000
    } else {
        0x00FF_FFFF
    };
    unsafe {
        let screen = GetDC(None);
        let bitmap = CreateCompatibleBitmap(screen, size, size);
        let dc = CreateCompatibleDC(Some(screen));
        let previous = SelectObject(dc, bitmap.into());
        let fill = |inset: i32, value: u32| {
            let brush = CreateSolidBrush(COLORREF(value));
            let area = RECT {
                left: inset,
                top: inset,
                right: size - inset,
                bottom: size - inset,
            };
            FillRect(dc, &area, brush);
            _ = DeleteObject(brush.into());
        };
        fill(0, color.to_colorref());
        if current {
            fill(size / 8, frame);
            fill(size / 4, color.to_colorref());
        }
        SelectObject(dc, previous);
        _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        if bitmap.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(bitmap)
    }
}

/// The menu of the tray icon.
pub fn show(owner: HWND, settings: &Settings, state: State) -> Result<Option<Command>> {
    let mut builder = Builder::new();
    let menu = builder.build(settings, state)?;
    builder.ask(menu, owner)
}

/// The menu of a desktop card.
pub fn show_card(owner: HWND, kind: Kind, is_picking: bool) -> Result<Option<CardCommand>> {
    let mut builder = Builder::new();
    let menu = unsafe { CreatePopupMenu()? };
    match kind {
        Kind::Music => {}
        Kind::Note => note_items(&mut builder, menu)?,
        Kind::Picture(current) => {
            for size in PictureSize::ALL {
                let command = CardCommand::SetSize(size);
                builder.choice(menu, size.name(), command, size == current)?;
            }
            separator(menu)?;
            builder.item(menu, "Change picture...", CardCommand::ChangePicture)?;
            if is_picking {
                builder.disable_last(menu);
            }
        }
    }
    if kind != Kind::Music {
        separator(menu)?;
    }
    builder.item(menu, "Remove", CardCommand::Remove)?;
    builder.ask(menu, owner)
}

fn note_items(builder: &mut Builder<CardCommand>, menu: HMENU) -> Result<()> {
    for (text, action) in [
        ("Undo", Edit::Undo),
        ("Cut", Edit::Cut),
        ("Copy", Edit::Copy),
        ("Paste", Edit::Paste),
        ("Select all", Edit::SelectAll),
    ] {
        builder.item(menu, text, CardCommand::Edit(action))?;
    }
    Ok(())
}

/// Windows' own color dialog; `None` when cancelled.
pub fn pick_color(owner: HWND, settings: &Settings) -> Option<Color> {
    let mut custom = [COLORREF(0x00FF_FFFF); 16];
    for (slot, color) in custom.iter_mut().zip(&settings.recent_colors) {
        *slot = COLORREF(color.to_colorref());
    }
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: COLORREF(settings.look.color.to_colorref()),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    let accepted = unsafe { ChooseColorW(&mut dialog) }.as_bool();
    accepted.then(|| Color::from_colorref(dialog.rgbResult.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_names_the_keys_only_when_they_are_ours() {
        assert_eq!(exit_label(true), "Exit\tCtrl+Alt+Shift+O");
        assert_eq!(exit_label(false), "Exit");
    }
}
