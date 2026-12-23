//! The hidden main window: it listens for taskbar changes and keeps the dock in place.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::backdrop::Backdrop;
use crate::recovery;
use crate::taskbar::{Taskbar, window_rect};
use crate::tray_icon::{self, Command, TrayIcon};

const SYNC: u32 = WM_APP + 2;
const SAFETY_TIMER: usize = 1;
/// Catches the few changes Windows sends no event for.
const SAFETY_INTERVAL_MS: u32 = 2000;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static MAIN_WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static SYNC_PENDING: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` unless the app is already busy further up the stack: calls into Explorer can
/// deliver messages back to us before they return.
fn with_app(f: impl FnOnce(&mut App)) -> bool {
    APP.with(|cell| match cell.try_borrow_mut() {
        Ok(mut app) => {
            if let Some(app) = app.as_mut() {
                f(app);
            }
            true
        }
        Err(_) => false,
    })
}

struct App {
    taskbar: Option<Taskbar>,
    hook: HWINEVENTHOOK,
    backdrop: Backdrop,
    tray_icon: TrayIcon,
    state_file: PathBuf,
    icons_width: i32,
}

impl App {
    fn create(window: HWND) -> Result<Self> {
        let mut app = Self {
            taskbar: None,
            hook: HWINEVENTHOOK::default(),
            backdrop: Backdrop::create()?,
            tray_icon: TrayIcon::create(window)?,
            state_file: recovery::default_path(),
            icons_width: 0,
        };
        app.take_over(Taskbar::find()?)?;
        Ok(app)
    }

    fn take_over(&mut self, taskbar: Taskbar) -> Result<()> {
        // A leftover file holds the true original; the taskbar's current state may be ours.
        if let Some(original) = recovery::load(&self.state_file) {
            taskbar.restore(original);
        } else {
            recovery::save(&self.state_file, taskbar.original())?;
        }
        self.watch(taskbar.thread_id());
        self.taskbar = Some(taskbar);
        self.sync();
        Ok(())
    }

    fn watch(&mut self, thread: u32) {
        self.stop_watching();
        self.hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(on_taskbar_event),
                0,
                thread,
                WINEVENT_OUTOFCONTEXT,
            )
        };
    }

    fn stop_watching(&mut self) {
        if !self.hook.is_invalid() {
            unsafe { _ = UnhookWinEvent(self.hook) };
            self.hook = HWINEVENTHOOK::default();
        }
    }

    fn sync(&mut self) {
        let Some(taskbar) = &self.taskbar else { return };
        if !unsafe { IsWindow(Some(taskbar.window)) }.as_bool() {
            // Explorer is gone; TaskbarCreated announces the new taskbar.
            self.taskbar = None;
            return;
        }
        // Explorer can be too busy to answer; the last known width is the best guess then.
        self.icons_width = taskbar.icons_width().unwrap_or(self.icons_width);
        taskbar.make_transparent();
        taskbar.hide_clock();
        let layout = crate::layout::arrange(taskbar.measure(self.icons_width));
        taskbar.place_dock(&layout);
        let bar = window_rect(taskbar.window);
        // A failed paint is retried on the next sync.
        _ = self.backdrop.follow(taskbar.window, &bar, &layout);
    }

    fn explorer_restarted(&mut self) {
        self.tray_icon.add();
        if let Ok(taskbar) = Taskbar::find() {
            _ = self.take_over(taskbar);
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.stop_watching();
        if let Some(taskbar) = &self.taskbar {
            taskbar.restore(recovery::load(&self.state_file).unwrap_or_default());
            // If this fails the next start restores once more, which is harmless.
            _ = recovery::clear(&self.state_file);
        }
    }
}

fn request_sync() {
    if !SYNC_PENDING.replace(true) {
        let posted = unsafe { PostMessageW(Some(MAIN_WINDOW.get()), SYNC, WPARAM(0), LPARAM(0)) };
        if posted.is_err() {
            SYNC_PENDING.set(false);
        }
    }
}

unsafe extern "system" fn on_taskbar_event(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_WINDOW.0 || object == OBJID_CLIENT.0 {
        request_sync();
    }
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    thread_local! {
        static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    }
    match m {
        SYNC => {
            SYNC_PENDING.set(false);
            with_app(App::sync);
        }
        WM_TIMER => request_sync(),
        tray_icon::MESSAGE if matches!(l.0 as u32, WM_RBUTTONUP | WM_LBUTTONUP) => {
            if let Ok(Some(Command::Exit)) = tray_icon::show_menu(h) {
                unsafe { PostQuitMessage(0) };
            }
        }
        // Another copy of the app, or the user signing out, asks us to stop.
        WM_CLOSE => unsafe { PostQuitMessage(0) },
        WM_ENDSESSION if w.0 != 0 => {
            APP.with(|cell| cell.try_borrow_mut().ok().and_then(|mut app| app.take()));
        }
        _ if m == TASKBAR_CREATED.with(|id| *id) => {
            with_app(App::explorer_restarted);
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

pub fn run() -> Result<()> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("OrbitStudioMain");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        // An ordinary hidden window: message-only windows never receive TaskbarCreated.
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!("Orbit Studio"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        MAIN_WINDOW.set(window);
        let app = App::create(window)?;
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        SetTimer(Some(window), SAFETY_TIMER, SAFETY_INTERVAL_MS, None);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        drop(APP.with(|cell| cell.borrow_mut().take()));
    }
    Ok(())
}
