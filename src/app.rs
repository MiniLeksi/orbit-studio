//! The hidden main window: it listens for changes and keeps the dock and top bar up to date.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::ABN_POSCHANGED;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::backdrop::Backdrop;
use crate::calendar;
use crate::card_window::{self, Event};
use crate::clock;
use crate::dock_hover::DockHover;
use crate::guard;
use crate::icon_meter::IconMeter;
use crate::island_panel::Island;
use crate::layout::{self, Layout};
use crate::make_room::MakeRoom;
use crate::media::{self, Media, Playing};
use crate::menu::{self, CardCommand, Command, State};
use crate::music_card;
use crate::opacity_slider;
use crate::parts::Part;
use crate::recovery;
use crate::screen::{self, DockState};
use crate::settings::{self, Settings};
use crate::startup::Startup;
use crate::surface;
use crate::taskbar::{Taskbar, replaces_clock, set_auto_hide, window_rect};
use crate::top_bar::{self, TopBar};
use crate::tray_icon::{self, TrayIcon};
use crate::widgets::{self, Widgets};

/// The class of the hidden main window, by which the guard finds it.
pub const WINDOW_CLASS: PCWSTR = w!("OrbitStudioMain");
const SYNC: u32 = WM_APP + 2;
/// Another window was opened, closed, maximized or brought to the front.
const WINDOWS_CHANGED: u32 = WM_APP + 3;
/// The icon meter has an answer; WPARAM is the width.
const ICONS_MEASURED: u32 = WM_APP + 4;
const SAFETY_TIMER: usize = 1;
const SETTLED_TIMER: usize = 2;
const CLOCK_TIMER: usize = 3;
/// Draws the music panel while it is open.
const ISLAND_TIMER: usize = 4;
/// Slide steps come about 15 ms apart; a longer pause means the slide is over.
const SETTLED_AFTER_MS: u32 = 50;
/// Catches the few changes Windows sends no event for, and paces the CPU and memory readings.
const SAFETY_INTERVAL_MS: u32 = 2000;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static MAIN_WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static SYNC_PENDING: Cell<bool> = const { Cell::new(false) };
    static WINDOWS_PENDING: Cell<bool> = const { Cell::new(false) };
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
    taskbar_events: Option<EventHook>,
    /// Foreground and minimize changes of every window.
    _window_events: [EventHook; 2],
    /// Size changes of the window in front; following every window would be costly.
    front_events: Option<(HWND, EventHook)>,
    backdrop: Backdrop,
    /// Exists only while the effect can show.
    dock_hover: Option<DockHover>,
    top_bar: TopBar,
    make_room: MakeRoom,
    widgets: Widgets,
    island: Island,
    /// Runs only while something shows the music.
    media: Option<Media>,
    tray_icon: TrayIcon,
    state_file: PathBuf,
    settings_file: PathBuf,
    settings: Settings,
    dock: DockState,
    /// What we last told Explorer; `None` until the first time.
    auto_hide: Option<bool>,
    icon_meter: IconMeter,
    /// `None` until the first measurement arrives.
    icons_width: Option<i32>,
    layout: Option<Layout>,
    /// Where the taskbar was at the last sync; a change means it is sliding.
    bar_top: i32,
}

impl App {
    fn create(window: HWND) -> Result<Self> {
        let settings_file = settings::default_path();
        let settings = Settings::load(&settings_file);
        let mut app = Self {
            taskbar: None,
            taskbar_events: None,
            _window_events: [
                EventHook::new(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    0,
                    on_window_event,
                ),
                EventHook::new(
                    EVENT_SYSTEM_MINIMIZESTART,
                    EVENT_SYSTEM_MINIMIZEEND,
                    0,
                    on_window_event,
                ),
            ],
            front_events: None,
            backdrop: Backdrop::create(settings.look)?,
            dock_hover: None,
            top_bar: TopBar::create(window)?,
            make_room: MakeRoom::default(),
            widgets: Widgets::new(window),
            island: Island::create(window)?,
            media: None,
            settings,
            settings_file,
            dock: DockState::Shown,
            auto_hide: None,
            tray_icon: TrayIcon::create(window)?,
            state_file: recovery::default_path(),
            icon_meter: IconMeter::start(window, ICONS_MEASURED),
            icons_width: None,
            layout: None,
            bar_top: 0,
        };
        // Also with the bar switched off: claiming space makes Explorer drop the strip that a crashed
        // run left behind. `show_top_bar` gives our own claim back.
        app.top_bar.reserve();
        app.look_for_taskbar();
        app.show_top_bar();
        Ok(app)
    }

    /// Right after signing in there may be no taskbar yet; the safety timer then tries again.
    fn look_for_taskbar(&mut self) {
        self.tray_icon.retry();
        if self.settings.parts.shows(Part::TopBar) {
            self.top_bar.reserve();
        }
        if !self.settings.parts.shows(Part::Dock) {
            self.give_back_taskbar();
        } else if self.taskbar.is_none()
            && let Ok(taskbar) = Taskbar::find()
        {
            _ = self.take_over(taskbar);
        }
    }

    /// Does nothing if the taskbar isn't ours. It can be without us knowing, after a crash.
    fn give_back_taskbar(&mut self) {
        let original = recovery::load(&self.state_file);
        if original.is_none() && self.taskbar.is_none() {
            return;
        }
        self.dock_hover = None;
        self.backdrop.hide();
        self.taskbar_events = None;
        if let Some(taskbar) = self.taskbar.take().or_else(|| Taskbar::find().ok()) {
            taskbar.give_back(original.unwrap_or_default(), &self.state_file);
        }
        self.layout = None;
    }

    fn take_over(&mut self, taskbar: Taskbar) -> Result<()> {
        // A leftover file holds the true original; the taskbar's current state may be ours.
        if let Some(original) = recovery::load(&self.state_file) {
            taskbar.restore(original);
        } else {
            recovery::save(&self.state_file, taskbar.original())?;
        }
        self.taskbar_events = Some(EventHook::new(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_LOCATIONCHANGE,
            taskbar.thread_id(),
            on_taskbar_event,
        ));
        self.taskbar = Some(taskbar);
        self.auto_hide = None;
        self.windows_changed();
        self.sync();
        Ok(())
    }

    fn windows_changed(&mut self) {
        self.follow_front_window();
        let dock = screen::dock_state(self.settings.when_maximized, screen::observe());
        let auto_hide = match dock {
            DockState::Shown => Some(false),
            DockState::SlidAway => Some(true),
            // Windows already puts the taskbar behind the app; changing auto-hide now would
            // only resize the windows underneath.
            DockState::Covered => self.auto_hide,
        };
        // Even reading the state waits for Explorer, which would freeze the pills mid-slide.
        if self.taskbar.is_some() && self.auto_hide != auto_hide {
            if let Some(on) = auto_hide {
                set_auto_hide(on);
            }
            self.auto_hide = auto_hide;
        }
        if self.dock != dock {
            self.dock = dock;
            self.sync();
        }
        self.follow_mouse();
        self.show_top_bar();
        self.make_room();
        self.show_widgets();
    }

    /// Starts or stops the icon effect, whichever fits the moment.
    fn follow_mouse(&mut self) {
        let is_wanted =
            self.settings.parts.shows(Part::IconEffect) && self.dock != DockState::Covered;
        let taskbar = self.taskbar.as_ref().filter(|_| is_wanted);
        let bar = taskbar.map(|t| t.window);
        if self.dock_hover.as_ref().map(|hover| hover.bar) != bar {
            self.dock_hover = bar.map(DockHover::start);
        }
    }

    /// Not while an app is fullscreen: the bar is hidden then and covers nothing.
    fn make_room(&mut self) {
        if self.dock != DockState::Covered
            && let Some(bar) = self.top_bar.reserved_area()
        {
            self.make_room.below(bar, self.floor());
        }
    }

    /// Where the dock starts, also while it is slid away: it comes back for windows of normal size.
    fn floor(&self) -> i32 {
        let bar = self.taskbar.as_ref().map(|t| window_rect(t.window));
        let height = bar.map_or(0, |bar| bar.bottom - bar.top);
        unsafe { GetSystemMetrics(SM_CYSCREEN) - height }
    }

    /// The part of the screen that neither the top bar nor the dock covers.
    fn free_area(&self) -> RECT {
        let mut area = RECT::default();
        let into = Some((&raw mut area).cast());
        let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, into, flags) }.is_err() {
            area.right = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            area.bottom = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        }
        let bar = self.top_bar.reserved_area().map_or(0, |bar| bar.bottom);
        area.top = area.top.max(bar);
        area.bottom = area.bottom.min(self.floor());
        area
    }

    fn follow_media(&mut self) {
        let parts = self.settings.parts;
        let has_panel = parts.shows(Part::TopBar) && parts.shows(Part::Music);
        // The panel under the bar shows the cover in the same size as the card.
        let panel = has_panel.then(|| music_card::cover_side(self.top_bar.dpi()));
        let cover_side = self.widgets.cover_side().max(panel);
        if cover_side.is_none() && !parts.shows(Part::Music) {
            self.media = None;
            return;
        }
        let media = self
            .media
            .get_or_insert_with(|| Media::start(MAIN_WINDOW.get()));
        media.set_cover_side(cover_side);
    }

    fn playing(&self) -> Playing {
        self.media.as_ref().map(Media::playing).unwrap_or_default()
    }

    fn click(&mut self, click: Option<top_bar::Click>) {
        match click {
            Some(top_bar::Click::Song) => self.toggle_island(),
            Some(top_bar::Click::Calendar) => {
                calendar::open(self.top_bar.under_date(), self.top_bar.dpi());
            }
            None => {}
        }
    }

    fn toggle_island(&mut self) {
        if let (Some(capsule), Some(bar)) = (self.top_bar.song_area(), self.top_bar.reserved_area())
        {
            self.island.toggle(capsule, bar.bottom);
            self.tick_island();
        }
    }

    /// Draws the music panel and sets the time for the next look at it.
    fn tick_island(&mut self) {
        let was_open = self.island.is_open();
        let playing = self.playing();
        let next = self
            .island
            .tick(&playing, self.settings.look, self.top_bar.dpi());
        let window = Some(MAIN_WINDOW.get());
        unsafe {
            match next {
                Some(pause) => {
                    SetTimer(window, ISLAND_TIMER, pause.as_millis() as u32, None);
                }
                None => _ = KillTimer(window, ISLAND_TIMER),
            }
        }
        // The capsule is highlighted while the panel is open.
        if was_open != self.island.is_open() {
            self.show_top_bar();
        }
    }

    fn press(&self, button: Option<media::Button>) {
        if let (Some(media), Some(button)) = (&self.media, button) {
            media.press(button);
        }
    }

    fn show_widgets(&mut self) {
        let area = self.free_area();
        self.follow_media();
        let playing = self.playing();
        self.widgets.show(self.settings.look, playing, area);
        if self.widgets.take_covered_news() {
            self.tray_icon
                .tell("Your new card is on the desktop. Win+D shows it.");
        }
    }

    fn show_top_bar(&mut self) {
        self.follow_media();
        let parts = self.settings.parts;
        if !parts.shows(Part::TopBar) {
            self.island.hide();
            self.top_bar.release();
        } else if self.dock == DockState::Covered {
            self.island.hide();
            self.top_bar.hide();
        } else {
            if !parts.shows(Part::Music) {
                self.island.hide();
            }
            self.top_bar.set_panel_open(self.island.is_open());
            // A failed paint is retried with the next change, or by the safety timer.
            let song = self.playing().song;
            _ = self.top_bar.show(self.settings.look, parts, song);
        }
    }

    fn screen_changed(&mut self) {
        if self.settings.parts.shows(Part::TopBar) {
            self.top_bar.claim_area();
        }
        self.show_top_bar();
    }

    fn follow_front_window(&mut self) {
        let front = unsafe { GetForegroundWindow() };
        if self.front_events.as_ref().map(|(h, _)| *h) == Some(front) {
            return;
        }
        let thread = unsafe { GetWindowThreadProcessId(front, None) };
        // Thread 0 would mean every thread.
        self.front_events = (thread != 0).then(|| {
            let location = EVENT_OBJECT_LOCATIONCHANGE;
            (
                front,
                EventHook::new(location, location, thread, on_window_event),
            )
        });
    }

    fn apply(&mut self, settings: Settings) {
        self.preview(settings);
        // If saving fails the choice still applies until the app closes.
        _ = self.settings.save(&self.settings_file);
    }

    fn preview(&mut self, settings: Settings) {
        let before = std::mem::replace(&mut self.settings, settings);
        self.backdrop.set_look(self.settings.look);
        if before.parts != self.settings.parts {
            self.parts_changed(replaces_clock(before.parts));
        }
        self.windows_changed();
        self.show_pills();
    }

    fn parts_changed(&mut self, replaced_clock: bool) {
        if replaced_clock != replaces_clock(self.settings.parts) {
            // Taking the taskbar over again starts from its original state, clock included.
            self.taskbar = None;
        }
        self.look_for_taskbar();
        self.sync();
    }

    fn sync(&mut self) {
        let Some(taskbar) = &self.taskbar else { return };
        if !unsafe { IsWindow(Some(taskbar.window)) }.as_bool() {
            // Explorer is gone; TaskbarCreated announces the new taskbar.
            self.taskbar = None;
            return;
        }
        let bar = window_rect(taskbar.window);
        if self.layout.is_some() && bar.top != self.bar_top {
            // Sliding: only the pills move along until it is over.
            self.bar_top = bar.top;
            self.show_pills();
            unsafe {
                SetTimer(
                    Some(MAIN_WINDOW.get()),
                    SETTLED_TIMER,
                    SETTLED_AFTER_MS,
                    None,
                )
            };
            return;
        }
        self.bar_top = bar.top;
        self.icon_meter.request(taskbar.icon_list);
        let Some(icons_width) = self.icons_width else {
            return;
        };
        taskbar.make_transparent();
        let parts = self.settings.parts;
        if replaces_clock(parts) {
            taskbar.hide_clock();
        }
        let layout = layout::arrange(taskbar.measure(icons_width, parts));
        taskbar.place_dock(&layout);
        self.layout = Some(layout);
        self.show_pills();
    }

    fn icons_measured(&mut self, width: i32) {
        if self.icons_width != Some(width) {
            self.icons_width = Some(width);
            self.sync();
        }
    }

    /// Asks Explorer nothing, so it stays smooth while the taskbar slides.
    fn show_pills(&mut self) {
        let (Some(taskbar), Some(layout)) = (&self.taskbar, &self.layout) else {
            return;
        };
        let bar = window_rect(taskbar.window);
        if self.dock == DockState::Covered || is_slid_out(&bar) {
            self.backdrop.hide();
        } else {
            // A failed paint is retried on the next sync.
            _ = self.backdrop.follow(taskbar.window, &bar, layout);
        }
    }

    fn explorer_restarted(&mut self) {
        self.tray_icon.add();
        self.taskbar = None;
        self.top_bar.release();
        self.look_for_taskbar();
        self.show_top_bar();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.give_back_taskbar();
        // Explorer keeps the strip of a program that has gone until another bar asks for space.
        self.top_bar.release();
    }
}

type EventCallback = unsafe extern "system" fn(HWINEVENTHOOK, u32, HWND, i32, i32, u32, u32);

/// Listens for window events until dropped.
struct EventHook(HWINEVENTHOOK);

impl EventHook {
    /// If Windows refuses the hook, the safety timer still catches the changes, only later.
    fn new(first: u32, last: u32, thread: u32, callback: EventCallback) -> Self {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        Self(unsafe { SetWinEventHook(first, last, None, Some(callback), 0, thread, flags) })
    }
}

impl Drop for EventHook {
    fn drop(&mut self) {
        unsafe { _ = UnhookWinEvent(self.0) };
    }
}

/// Auto-hide leaves a strip of about two pixels on screen, where no pill should show.
fn is_slid_out(bar: &RECT) -> bool {
    let screen_bottom = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    screen_bottom - bar.top <= (bar.bottom - bar.top) / 8
}

/// Posts `message` to ourselves unless one is already waiting, so bursts of events cost one update.
fn request(pending: &'static std::thread::LocalKey<Cell<bool>>, message: u32) {
    if !pending.replace(true) {
        let window = Some(MAIN_WINDOW.get());
        if unsafe { PostMessageW(window, message, WPARAM(0), LPARAM(0)) }.is_err() {
            pending.set(false);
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
        request(&SYNC_PENDING, SYNC);
    }
}

unsafe extern "system" fn on_window_event(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_WINDOW.0 {
        request(&WINDOWS_PENDING, WINDOWS_CHANGED);
    }
}

fn warn(window: HWND, text: PCWSTR) {
    unsafe { MessageBoxW(Some(window), text, w!("Orbit Studio"), MB_ICONWARNING) };
}

/// Like `open_menu`: nothing may stay borrowed while a menu or a question is open.
fn open_card_menu(window: HWND, card: HWND) {
    let (mut kind, mut is_picking) = (None, false);
    with_app(|app| {
        kind = app.widgets.kind(card);
        is_picking = app.widgets.is_picking();
    });
    let Some(kind) = kind else { return };
    match menu::show_card(window, kind, is_picking) {
        Ok(Some(CardCommand::Edit(action))) => {
            with_app(|app| app.widgets.edit(card, action));
        }
        Ok(Some(CardCommand::SetSize(size))) => {
            with_app(|app| {
                app.widgets.set_size(card, size);
                app.show_widgets();
            });
        }
        Ok(Some(CardCommand::ChangePicture)) => pick_picture(window, Some(card)),
        Ok(Some(CardCommand::Remove)) => {
            let mut has_text = false;
            with_app(|app| has_text = app.widgets.has_text(card));
            if !has_text || confirm_removal(window) {
                with_app(|app| app.widgets.remove(card));
            }
        }
        Ok(None) | Err(_) => {}
    }
}

/// For a new card, or for the one that already is there.
fn pick_picture(window: HWND, card: Option<HWND>) {
    let mut started = Ok(());
    with_app(|app| started = app.widgets.pick_picture(card));
    if started.is_err() {
        warn(
            window,
            w!("The window for choosing a picture couldn't be opened."),
        );
    }
}

fn confirm_removal(window: HWND) -> bool {
    let text = w!("Remove this note? Its text will be deleted.");
    let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2;
    unsafe { MessageBoxW(Some(window), text, w!("Orbit Studio"), style) == IDYES }
}

fn schedule_clock(window: HWND) {
    unsafe {
        SetTimer(
            Some(window),
            CLOCK_TIMER,
            clock::until_next_minute_ms(),
            None,
        )
    };
}

fn open_menu(window: HWND) {
    let mut settings = None;
    let mut state = State::default();
    with_app(|app| {
        settings = Some(app.settings.clone());
        state.is_picking = app.widgets.is_picking();
        state.has_music_card = app.widgets.has_music();
    });
    state.has_emergency_keys = guard::has_keys();
    let Some(mut settings) = settings else { return };
    // The menu and the dialog keep handling messages, so the app must not be borrowed here.
    let startup = Startup::for_this_program().ok();
    state.starts_with_windows = startup.as_ref().is_some_and(Startup::is_on);
    let Ok(Some(command)) = menu::show(window, &settings, state) else {
        return;
    };
    match command {
        Command::SetStyle(style) => settings.look.style = style,
        Command::SetColor(color) => settings.choose_color(color),
        Command::PickColor => match menu::pick_color(window, &settings) {
            Some(color) => settings.choose_color(color),
            None => return,
        },
        Command::AdjustOpacity => {
            // Without the slider the opacity simply stays as it is.
            _ = opacity_slider::open(window, settings.look.opacity);
            return;
        }
        Command::TogglePart(part) => settings.parts.toggle(part),
        Command::SetWhenMaximized(choice) => settings.when_maximized = choice,
        Command::SetStartWithWindows(on) => {
            let changed = startup.map(|s| s.set(on));
            if !matches!(changed, Some(Ok(()))) {
                warn(
                    window,
                    w!("Windows didn't accept the startup setting. Try again."),
                );
            }
            return;
        }
        Command::ToggleMusicCard => {
            with_app(|app| {
                let area = app.free_area();
                app.widgets.toggle_music(area);
                app.show_widgets();
            });
            return;
        }
        Command::AddNote => {
            let mut added = Ok(());
            with_app(|app| {
                let area = app.free_area();
                added = app.widgets.add_note(area);
                app.show_widgets();
            });
            if added.is_err() {
                warn(
                    window,
                    w!("The note couldn't be created, because its file can't be saved."),
                );
            }
            return;
        }
        Command::AddPicture => {
            pick_picture(window, None);
            return;
        }
        Command::Exit => {
            unsafe { PostQuitMessage(0) };
            return;
        }
    }
    with_app(|app| app.apply(settings));
}

/// Handles `message` if it comes from the music panel.
fn with_island(message: card_window::Message) -> bool {
    let mut is_from_it = false;
    with_app(|app| {
        is_from_it = message.card == app.island.window();
        if is_from_it {
            let playing = app.playing();
            let pressed = app.island.handle(message, &playing, app.top_bar.dpi());
            app.press(pressed);
            app.tick_island();
        }
    });
    is_from_it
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
        ICONS_MEASURED => {
            with_app(|app| app.icons_measured(w.0 as i32));
        }
        WINDOWS_CHANGED => {
            WINDOWS_PENDING.set(false);
            with_app(App::windows_changed);
        }
        WM_TIMER if w.0 == SETTLED_TIMER => {
            unsafe { _ = KillTimer(Some(h), SETTLED_TIMER) };
            request(&SYNC_PENDING, SYNC);
        }
        WM_TIMER if w.0 == ISLAND_TIMER => {
            with_app(App::tick_island);
        }
        WM_TIMER if w.0 == CLOCK_TIMER => {
            with_app(App::show_top_bar);
            schedule_clock(h);
        }
        WM_TIMER => {
            with_app(|app| {
                app.look_for_taskbar();
                app.top_bar.measure_load();
            });
            request(&WINDOWS_PENDING, WINDOWS_CHANGED);
            request(&SYNC_PENDING, SYNC);
        }
        WM_TIMECHANGE => {
            with_app(App::show_top_bar);
            schedule_clock(h);
        }
        WM_DISPLAYCHANGE => {
            with_app(App::screen_changed);
        }
        top_bar::MESSAGE if w.0 as u32 == ABN_POSCHANGED => {
            with_app(App::screen_changed);
        }
        media::MESSAGE => {
            with_app(|app| {
                app.show_top_bar();
                app.show_widgets();
            });
        }
        surface::MOUSE => {
            // The low half of LPARAM is the horizontal position, which can be negative.
            let x = i32::from(l.0 as i16);
            with_app(|app| {
                let clicked = app.top_bar.mouse(w.0 as u32, x);
                app.click(clicked);
                app.show_top_bar();
            });
        }
        card_window::MESSAGE => match card_window::Message::unpack(w, l) {
            Some(message) if with_island(message) => {}
            Some(message) if message.event == Event::Menu => open_card_menu(h, message.card),
            Some(message) => {
                with_app(|app| {
                    let area = app.free_area();
                    let pressed = app.widgets.handle(message, area);
                    app.press(pressed);
                });
            }
            None => {}
        },
        widgets::PICKED => {
            with_app(|app| {
                let area = app.free_area();
                app.widgets.picked(w.0 != 0, area);
                app.show_widgets();
            });
        }
        tray_icon::MESSAGE if matches!(l.0 as u32, WM_RBUTTONUP | WM_LBUTTONUP) => {
            open_menu(h);
        }
        opacity_slider::MESSAGE => {
            with_app(|app| {
                let mut settings = app.settings.clone();
                settings.look.opacity = w.0 as u8;
                if l.0 == 0 {
                    app.preview(settings);
                } else {
                    app.apply(settings);
                }
            });
        }
        // Another copy of the app, or the user signing out, asks us to stop.
        WM_CLOSE => unsafe { PostQuitMessage(0) },
        WM_ENDSESSION if w.0 != 0 => {
            APP.with(|cell| cell.try_borrow_mut().ok().and_then(|mut app| app.take()));
            // Windows ends the process next, without coming back to `main`.
            guard::say_goodbye();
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
        let class = WINDOW_CLASS;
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
        schedule_clock(window);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        drop(APP.with(|cell| cell.borrow_mut().take()));
    }
    Ok(())
}
