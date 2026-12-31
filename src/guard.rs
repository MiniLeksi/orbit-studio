//! A second process that only waits for the program, and gives Windows back when the program ends
//! without saying goodbye. A crash from damaged memory runs no cleanup of its own, so the cleanup
//! has to come from outside. The keys that close a frozen program live here for the same reason.

use std::cell::OnceCell;
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::recovery;
use crate::taskbar::Taskbar;
use crate::top_bar;

/// Starts the process as the program itself; the guard's process number follows.
pub const APP: &str = "--app";
/// Tells the program that the keys are ours, so the menu can name them.
const KEYS: &str = "--keys";
/// A second crash this soon after a restart means starting again wouldn't help.
const AGAIN_SOON: Duration = Duration::from_secs(10 * 60);
/// How long a program that was asked to close gets before it is ended.
const GRACE: Duration = Duration::from_secs(2);
/// How long to wait for Explorer to have a taskbar again.
const EXPLORER_WAIT: Duration = Duration::from_secs(60);
const KEYS_ID: i32 = 1;

/// How the program ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// It gave Windows back and said so.
    Goodbye,
    /// The keys ended it before it could.
    Keys,
    Crash,
}

/// What the guard does about it. Everything but `Leave` gives Windows back first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    Leave,
    Restore,
    Restart,
    /// Say that it keeps crashing, and offer to start it again.
    Ask,
}

/// `since_restart` is how long ago the guard itself last started the program again.
pub fn after_end(end: End, since_restart: Option<Duration>) -> Next {
    match end {
        End::Goodbye => Next::Leave,
        End::Keys => Next::Restore,
        End::Crash if since_restart.is_some_and(|since| since < AGAIN_SOON) => Next::Ask,
        End::Crash => Next::Restart,
    }
}

/// A flag both processes can see, named after the guard that made it.
struct Goodbye(HANDLE);

impl Goodbye {
    fn name(guard: u32) -> HSTRING {
        HSTRING::from(format!("OrbitStudioGoodbye-{guard}"))
    }

    fn create(guard: u32) -> Result<Self> {
        unsafe { CreateEventW(None, true, false, &Self::name(guard)) }.map(Self)
    }

    fn open(guard: u32) -> Result<Self> {
        unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &Self::name(guard)) }.map(Self)
    }

    fn say(&self) {
        unsafe { _ = SetEvent(self.0) };
    }

    fn was_said(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }

    fn forget(&self) {
        unsafe { _ = ResetEvent(self.0) };
    }
}

impl Drop for Goodbye {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.0) };
    }
}

thread_local! {
    /// In the program's process: what it knows about its guard.
    static GUARD: OnceCell<(Option<Goodbye>, bool)> = const { OnceCell::new() };
}

/// For the program's process. `arguments` follow `APP`.
pub fn join(mut arguments: impl Iterator<Item = std::ffi::OsString>) {
    let number = arguments.next().and_then(|a| a.to_str()?.parse().ok());
    let goodbye = number.and_then(|guard| Goodbye::open(guard).ok());
    let has_keys = arguments.next().is_some_and(|a| a == KEYS);
    GUARD.with(|guard| _ = guard.set((goodbye, has_keys)));
}

/// Tells the guard that Windows has been given back, so this end is not a crash.
pub fn say_goodbye() {
    GUARD.with(|guard| {
        if let Some((Some(goodbye), _)) = guard.get() {
            goodbye.say();
        }
    });
}

/// Whether the emergency keys close this program.
pub fn has_keys() -> bool {
    GUARD.with(|guard| guard.get().is_some_and(|(_, has_keys)| *has_keys))
}

/// Starts the program and stays with it until there is nothing left to do. Fails only if it
/// couldn't be started at all.
pub fn watch() -> std::result::Result<(), String> {
    let number = std::process::id();
    let goodbye = Goodbye::create(number).map_err(|e| e.to_string())?;
    let has_keys = register_keys();
    let start = || -> std::io::Result<Child> {
        let mut command = Command::new(std::env::current_exe()?);
        command.arg(APP).arg(number.to_string());
        if has_keys {
            command.arg(KEYS);
        }
        command.spawn()
    };
    let mut program = start().map_err(|e| e.to_string())?;
    let mut restarted: Option<Instant> = None;
    loop {
        let by_keys = wait(&mut program);
        let end = match (goodbye.was_said(), by_keys) {
            (true, _) => End::Goodbye,
            (false, true) => End::Keys,
            (false, false) => End::Crash,
        };
        let next = after_end(end, restarted.map(|at| at.elapsed()));
        if next != Next::Leave {
            give_windows_back();
        }
        match next {
            Next::Leave | Next::Restore => return Ok(()),
            Next::Restart => restarted = Some(Instant::now()),
            Next::Ask => {
                if !wants_it_again() {
                    return Ok(());
                }
                // The owner's choice starts the count afresh.
                restarted = None;
            }
        }
        goodbye.forget();
        match start() {
            Ok(child) => program = child,
            Err(problem) => {
                let text = format!("Orbit Studio couldn't start again. {problem}");
                tell(&HSTRING::from(text), MB_OK | MB_ICONWARNING);
                return Ok(());
            }
        }
    }
}

fn register_keys() -> bool {
    let modifiers = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
    unsafe { RegisterHotKey(None, KEYS_ID, modifiers, u32::from(b'O')) }.is_ok()
}

/// Waits for the program to end, and closes it when the keys are pressed. Returns whether they
/// were.
fn wait(program: &mut Child) -> bool {
    let process = [HANDLE(program.as_raw_handle())];
    let mut pressed = false;
    let mut deadline: Option<Instant> = None;
    loop {
        let mut message = MSG::default();
        // Also tells Windows that we have started, which ends its busy mouse pointer.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_HOTKEY && !pressed {
                pressed = true;
                deadline = Some(Instant::now() + GRACE);
                ask_to_close(program.id());
            }
            unsafe { DispatchMessageW(&message) };
        }
        let pause = deadline.map_or(INFINITE, |at| {
            at.saturating_duration_since(Instant::now()).as_millis() as u32
        });
        let woke = unsafe { MsgWaitForMultipleObjects(Some(&process), false, pause, QS_ALLINPUT) };
        if woke == WAIT_TIMEOUT {
            // It is frozen. Ending it can only fail if it has just ended by itself.
            _ = program.kill();
            deadline = None;
        } else if woke == WAIT_OBJECT_0 || woke == WAIT_FAILED {
            break;
        }
    }
    _ = program.wait();
    pressed
}

/// The same request Windows sends a window whose close button was pressed.
fn ask_to_close(process: u32) {
    let mut previous = None;
    while let Ok(window) =
        unsafe { FindWindowExW(None, previous, crate::app::WINDOW_CLASS, PCWSTR::null()) }
    {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
        if owner == process {
            unsafe { _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        previous = Some(window);
    }
}

/// What the program would have done on its way out.
fn give_windows_back() {
    let state = recovery::default_path();
    let until = Instant::now() + EXPLORER_WAIT;
    while let Some(original) = recovery::load(&state) {
        if let Ok(taskbar) = Taskbar::find() {
            taskbar.give_back(original, &state);
            break;
        }
        if Instant::now() > until {
            // The file stays, so the next start puts things right.
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    top_bar::free_left_strip();
}

fn wants_it_again() -> bool {
    let text = w!(
        "Orbit Studio crashed twice in a short time, so it stays closed. Windows is back to \
         normal.\n\nStart it again?"
    );
    tell(text, MB_YESNO | MB_ICONWARNING) == IDYES
}

/// A message on top of everything, since we have no window of our own to put it in front of.
fn tell(text: impl windows::core::Param<PCWSTR>, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let style = style | MB_SETFOREGROUND | MB_TOPMOST;
    unsafe { MessageBoxW(None, text, w!("Orbit Studio"), style) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goodbye_or_the_keys_never_start_the_program_again() {
        for since in [None, Some(Duration::ZERO), Some(AGAIN_SOON)] {
            assert_eq!(after_end(End::Goodbye, since), Next::Leave);
            assert_eq!(after_end(End::Keys, since), Next::Restore);
        }
    }

    #[test]
    fn a_crash_restarts_once_and_asks_when_it_happens_again_soon() {
        assert_eq!(after_end(End::Crash, None), Next::Restart);
        let just_before = AGAIN_SOON - Duration::from_secs(1);
        for since in [Duration::ZERO, just_before] {
            assert_eq!(after_end(End::Crash, Some(since)), Next::Ask);
        }
        assert_eq!(after_end(End::Crash, Some(AGAIN_SOON)), Next::Restart);
    }

    #[test]
    fn a_goodbye_is_heard_only_after_it_is_said() {
        let guard = std::process::id();
        let heard = Goodbye::create(guard).unwrap();
        assert!(!heard.was_said());
        Goodbye::open(guard).unwrap().say();
        assert!(heard.was_said());
        heard.forget();
        assert!(!heard.was_said());
    }
}
