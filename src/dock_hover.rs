//! The icon under the mouse grows. We draw a larger copy above the taskbar; Explorer and its real
//! icons stay untouched, and all clicks reach them.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::canvas::Canvas;
use crate::dock_camera::{Answer, Camera, Picture, Request, front_window_at, is_uncovered, span};
use crate::magnifier::{self, Background, Item, Parts, Px};
use crate::overlay::Overlay;
use crate::taskbar::{Taskbar, window_rect};

const LARGE: f32 = 1.3;
/// Time constant of the movement: 95% is done after three of them.
const PACE_MS: f32 = 55.0;
/// A difference in size nobody can see.
const SAME_SCALE: f32 = 0.002;
/// How long Windows needs to fade its own highlight in or out, at least and at most.
const FADE_MS: (f32, f32) = (250.0, 900.0);

/// Pauses after something changed, before pictures can be trusted again.
const AFTER_MOVE: Duration = Duration::from_millis(60);
const AFTER_BAD_PICTURE: Duration = Duration::from_millis(100);
/// The pill behind the dock hides for fullscreen apps and screenshot tools, and comes back later.
const AFTER_COVERED: Duration = Duration::from_millis(300);
/// Explorer moves the icons itself while one is dragged, and slides it into place afterwards.
const AFTER_DRAG: Duration = Duration::from_millis(300);
/// How long a button may still show our drawing after we removed it.
const AFTER_RELEASE: Duration = Duration::from_millis(60);

/// Pauses between two pictures, and before the one that confirms a new background.
const PICTURE_PAUSE: Duration = Duration::from_millis(100);
const CONFIRM_PAUSE: Duration = Duration::from_millis(20);

/// Pauses between two looks at the mouse. Windows doesn't tell us when it reaches the dock.
const WATCH_NEAR: Duration = Duration::from_millis(8);
const WATCH_FAR: Duration = Duration::from_millis(30);

/// From this difference on, something else is behind an icon. Below it is noise.
const NEW_BACKGROUND: f32 = 8.0;

/// The running effect. It ends when this is dropped.
pub struct DockHover {
    /// The taskbar it belongs to.
    pub bar: HWND,
    is_wanted: Arc<AtomicBool>,
}

impl DockHover {
    pub fn start(bar: HWND) -> Self {
        let is_wanted = Arc::new(AtomicBool::new(true));
        let wanted = is_wanted.clone();
        std::thread::spawn(move || {
            // If this fails the icons simply keep their size.
            _ = run(&wanted);
        });
        Self { bar, is_wanted }
    }
}

impl Drop for DockHover {
    fn drop(&mut self) {
        self.is_wanted.store(false, Ordering::Relaxed);
    }
}

fn run(is_wanted: &AtomicBool) -> Result<()> {
    let mut effect = Effect::create()?;
    while is_wanted.load(Ordering::Relaxed) {
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
        }
        match effect.step() {
            Next::Frame => unsafe { _ = DwmFlush() }, // waits for the next screen refresh
            Next::Pause(time) => std::thread::sleep(time),
        }
    }
    Ok(())
}

/// Size and highlight of one icon over time.
struct Growth {
    scale: f32,
    /// The highlight we draw. It starts as it was before the mouse came, so the active app stays
    /// marked and the square Windows draws under the mouse doesn't show.
    shade: Px,
    away_ms: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Motion {
    Moving,
    Resting,
    /// Looks exactly like the real button, which can take over.
    Finished,
}

impl Growth {
    fn new(shade: Px) -> Self {
        Self {
            scale: 1.0,
            shade,
            away_ms: 0.0,
        }
    }

    /// `native` is the highlight Windows shows right now.
    fn advance(&mut self, ms: f32, is_hovered: bool, native: Px) -> Motion {
        let step = 1.0 - (-ms / PACE_MS).exp();
        let goal = if is_hovered { LARGE } else { 1.0 };
        let before = self.scale;
        self.scale += (goal - self.scale) * step;
        if (self.scale - goal).abs() < SAME_SCALE {
            self.scale = goal;
        }
        if is_hovered {
            self.away_ms = 0.0;
            return if self.scale == before {
                Motion::Resting
            } else {
                Motion::Moving
            };
        }
        self.away_ms += ms;
        if self.scale > 1.0 {
            return Motion::Moving;
        }
        self.shade = std::array::from_fn(|i| self.shade[i] + (native[i] - self.shade[i]) * step);
        let is_same = (0..4).all(|i| (self.shade[i] - native[i]).abs() <= 1.0);
        if self.away_ms > FADE_MS.1 || (is_same && self.away_ms > FADE_MS.0) {
            Motion::Finished
        } else {
            Motion::Moving
        }
    }
}

/// An icon that is larger than normal or on its way.
struct Active {
    item: Item,
    parts: Parts,
    /// The background as it was read before the button was covered, and as we draw it now.
    seen: Background,
    behind: Background,
    /// A different background, seen once. The second time it counts.
    maybe_behind: Option<Background>,
    native: Px,
    growth: Growth,
}

impl Active {
    fn update(&mut self, picture: &Picture, is_alone: bool) {
        // Badges and the line under open apps can change at any time.
        self.parts = magnifier::take_apart(&picture.bar, &self.item);
        self.native = magnifier::highlight(&picture.bar, &self.item);
        // Beside a button that is still changing, the estimate would be wrong.
        let is_ready = is_alone && self.growth.scale == LARGE;
        let behind = picture.behind.iter().find(|(id, _)| *id == self.item.id);
        let new = behind
            .filter(|(_, new)| is_ready && self.behind.difference(new) > NEW_BACKGROUND)
            .map(|(_, new)| new.clone());
        let before = std::mem::replace(&mut self.maybe_behind, new.clone());
        if let (Some(before), Some(new)) = (before, new)
            && before.difference(&new) <= NEW_BACKGROUND
        {
            self.behind = self.seen.changed_as_beside(&new);
            self.maybe_behind = None;
        }
    }
}

/// Tells a click on an icon from picking it up.
#[derive(Default)]
enum Press {
    #[default]
    None,
    /// Began somewhere else, for example with a file that is dragged onto an icon.
    Elsewhere,
    OnIcon(POINT),
    Drag,
}

impl Press {
    /// Windows calls it dragging from `limit` pixels on.
    fn follow(&mut self, is_down: bool, mouse: POINT, is_on_icon: bool, limit: i32) {
        *self = match *self {
            _ if !is_down => Press::None,
            Press::None if is_on_icon => Press::OnIcon(mouse),
            Press::None => Press::Elsewhere,
            Press::OnIcon(start)
                if (mouse.x - start.x).abs().max((mouse.y - start.y).abs()) >= limit =>
            {
                Press::Drag
            }
            Press::Elsewhere | Press::OnIcon(_) | Press::Drag => return,
        };
    }
}

/// What to do before the next step.
enum Next {
    Frame,
    Pause(Duration),
}

struct Effect {
    taskbar: Taskbar,
    overlay: Overlay,
    camera: Camera,
    /// When the camera was asked, while it hasn't answered.
    asked: Option<Instant>,
    answered: Instant,
    items: Vec<Item>,
    /// The taskbar in the latest picture. `None` while no picture can be trusted.
    bar: Option<Canvas>,
    /// By icon: what is behind it, and its highlight without the mouse.
    backgrounds: HashMap<u64, Background>,
    shades: HashMap<u64, Px>,
    active: Vec<Active>,
    released: Vec<(Item, Instant)>,
    press: Press,
    /// Where the taskbar and its icon list were at the last step.
    place: (RECT, RECT),
    /// Pictures from before this moment don't count.
    calm_from: Instant,
    stepped: Instant,
}

impl Effect {
    fn create() -> Result<Self> {
        let now = Instant::now();
        Ok(Self {
            taskbar: Taskbar::find()?,
            overlay: Overlay::create()?,
            camera: Camera::start(),
            asked: None,
            answered: now,
            items: vec![],
            bar: None,
            backgrounds: HashMap::new(),
            shades: HashMap::new(),
            active: vec![],
            released: vec![],
            press: Press::None,
            place: Default::default(),
            calm_from: now,
            stepped: now,
        })
    }

    fn step(&mut self) -> Next {
        let now = Instant::now();
        let ms = (now - self.stepped).as_secs_f32() * 1000.0;
        self.stepped = now;
        let bar = window_rect(self.taskbar.window);
        let is_out = !is_fully_shown(&bar);
        let mut mouse = POINT::default();
        // On failure, such as on the lock screen, the mouse counts as far away.
        unsafe { _ = GetCursorPos(&mut mouse) };
        let hovered = self.item_at(mouse, &bar).filter(|_| !is_out);
        let limit = unsafe { GetSystemMetrics(SM_CXDRAG) };
        let is_down = is_main_button_down();
        self.press.follow(is_down, mouse, hovered.is_some(), limit);
        let disturbance = self.disturbance(&bar, is_out);
        let answer = self.camera.answer();
        let is_new = answer.is_some();
        let bad_answer = answer.and_then(|a| self.take(a, hovered, disturbance.is_some()));
        if let Some(pause) = disturbance.max(bad_answer) {
            self.calm_from = self.calm_from.max(now + pause);
            self.forget();
        }
        let is_calm = !is_out && now >= self.calm_from;
        let is_near = !is_out && self.is_near(mouse, &bar);
        if !is_near && self.active.is_empty() {
            // Old pictures are no use at the next visit.
            self.forget();
        }
        if is_calm && (is_near || !self.active.is_empty()) {
            self.ask(bar, now);
        }
        // Compared with the current list, because the icons may have moved just now.
        let hovered = hovered.filter(|h| is_calm && self.items.contains(h));
        if let Some(item) = hovered {
            self.activate(item);
        }

        let is_moving = self.advance(ms, hovered, now);
        if self.active.is_empty() {
            self.overlay.hide();
            return Next::Pause(if is_near { WATCH_NEAR } else { WATCH_FAR });
        }
        if !self.overlay.stay_in_front_of(self.taskbar.window) {
            self.overlay.hide();
            return Next::Pause(WATCH_NEAR);
        }
        // A picture that was hidden has to be shown again, even if nothing moves.
        if is_moving || is_new || !self.overlay.is_shown() {
            self.draw(&bar);
        }
        if is_moving {
            Next::Frame
        } else {
            Next::Pause(WATCH_NEAR)
        }
    }

    /// The button under the mouse, unless something like the Start menu is in front of it.
    fn item_at(&self, mouse: POINT, bar: &RECT) -> Option<Item> {
        let is_on_bar = (bar.top..bar.bottom).contains(&mouse.y);
        let mut items = self.items.iter().filter(|_| is_on_bar);
        let item = items.find(|i| i.columns().contains(&(mouse.x - bar.left)))?;
        (front_window_at(mouse) == self.taskbar.window).then_some(*item)
    }

    /// Also a little around the dock, so that everything is ready when the mouse arrives.
    fn is_near(&self, mouse: POINT, bar: &RECT) -> bool {
        let height = bar.bottom - bar.top;
        if self.items.is_empty() {
            return mouse.y >= bar.top - 2 * height; // the first picture tells where they are
        }
        let (left, right) = span(&self.items);
        let columns = bar.left + left - height..bar.left + right + height;
        columns.contains(&mouse.x) && mouse.y >= bar.top - 2 * height
    }

    /// Notices what we can see without asking Explorer, and says how long to wait after it.
    fn disturbance(&mut self, bar: &RECT, is_out: bool) -> Option<Duration> {
        let place = (*bar, window_rect(self.taskbar.icon_list));
        let has_moved = std::mem::replace(&mut self.place, place) != place;
        let drawn: Vec<Item> = self.active.iter().map(|a| a.item).collect();
        if matches!(self.press, Press::Drag) {
            return Some(AFTER_DRAG);
        }
        if is_out || is_uncovered(self.taskbar.window, bar, &drawn) {
            has_moved.then_some(AFTER_MOVE)
        } else {
            Some(AFTER_COVERED)
        }
    }

    /// Uses a picture, or says how long to wait because it can't be trusted.
    fn take(&mut self, answer: Answer, hovered: Option<Item>, is_old: bool) -> Option<Duration> {
        self.answered = Instant::now();
        let asked = self.asked.take();
        let is_old = is_old || asked.is_none_or(|at| at < self.calm_from);
        if answer.items != self.items {
            self.items = answer.items;
            return Some(AFTER_MOVE);
        }
        if is_old {
            return None;
        }
        let Some(picture) = answer.picture else {
            return Some(AFTER_BAD_PICTURE);
        };
        let is_alone = self.covered().count() == 1;
        for active in &mut self.active {
            active.update(&picture, is_alone);
        }
        for item in &self.items {
            if !self.covered().any(|c| c.id == item.id) && hovered.is_none_or(|h| h.id != item.id) {
                let shade = magnifier::highlight(&picture.bar, item);
                self.shades.insert(item.id, shade);
            }
        }
        for (id, behind) in picture.behind {
            // Covered when the picture was asked for is not the same as covered now.
            if behind.is_exact && !self.covered().any(|c| c.id == id) {
                self.backgrounds.insert(id, behind);
            }
        }
        self.bar = Some(picture.bar);
        None
    }

    /// Buttons that show our drawing on the screen, or did until a moment ago.
    fn covered(&self) -> impl Iterator<Item = &Item> {
        let released = self.released.iter().map(|(item, _)| item);
        self.active.iter().map(|a| &a.item).chain(released)
    }

    fn forget(&mut self) {
        self.active.clear();
        self.bar = None;
        self.backgrounds.clear();
    }

    /// Asks for the next picture if it is time.
    fn ask(&mut self, bar: RECT, now: Instant) {
        self.released.retain(|(_, at)| now - *at < AFTER_RELEASE);
        let is_unsure = self.active.iter().any(|a| a.maybe_behind.is_some());
        let pause = if is_unsure {
            CONFIRM_PAUSE
        } else {
            PICTURE_PAUSE
        };
        if self.asked.is_none() && (self.bar.is_none() || now - self.answered > pause) {
            let covered = self.covered().copied().collect();
            self.camera.request(Request { bar, covered });
            self.asked = Some(now);
        }
    }

    /// Starts to enlarge an icon as soon as everything about it is known.
    fn activate(&mut self, item: Item) {
        if self.active.iter().any(|a| a.item.id == item.id) {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let Some(behind) = self.backgrounds.remove(&item.id) else {
            return;
        };
        let shade = self.shades.get(&item.id).copied().unwrap_or_default();
        self.active.push(Active {
            item,
            parts: magnifier::take_apart(bar, &item),
            seen: behind.clone(),
            behind,
            maybe_behind: None,
            native: magnifier::highlight(bar, &item),
            growth: Growth::new(shade),
        });
    }

    /// Moves every icon on by `ms` and says whether there is something new to draw.
    fn advance(&mut self, ms: f32, hovered: Option<Item>, now: Instant) -> bool {
        let mut is_moving = false;
        for mut active in std::mem::take(&mut self.active) {
            let is_hovered = hovered.is_some_and(|h| h.id == active.item.id);
            let motion = active.growth.advance(ms, is_hovered, active.native);
            is_moving |= motion != Motion::Resting;
            if motion != Motion::Finished {
                self.active.push(active);
                continue;
            }
            self.released.push((active.item, now));
            if active.behind.is_exact {
                // Still right if the mouse comes back at once.
                self.backgrounds.insert(active.item.id, active.behind);
            }
        }
        is_moving
    }

    fn draw(&mut self, bar: &RECT) {
        // Always the whole dock: a window that keeps its size can't flicker while changing it.
        let (left, right) = span(&self.items);
        let mut canvas = Canvas::new(right - left, bar.bottom - bar.top);
        for a in &self.active {
            let shade = a.growth.shade;
            magnifier::cover_button(
                &mut canvas,
                left,
                &a.item,
                &a.parts,
                shade,
                &a.behind.pixels,
            );
        }
        for a in &self.active {
            magnifier::draw_icon(&mut canvas, left, &a.item, &a.parts, a.growth.scale);
        }
        let position = POINT {
            x: bar.left + left,
            y: bar.top,
        };
        // A failed picture is replaced by the next one.
        _ = self.overlay.show(position, &canvas);
    }
}

fn is_main_button_down() -> bool {
    unsafe {
        // The keys are named by their place on the mouse, which left-handed people swap.
        let is_swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let main = if is_swapped { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(main.0 as i32) < 0
    }
}

fn is_fully_shown(bar: &RECT) -> bool {
    let height = bar.bottom - bar.top;
    let screen_bottom = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    height > 0 && screen_bottom - bar.top >= height
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADE: Px = [70.0, 40.0, 50.0, 80.0];
    const NATIVE: Px = [20.0, 20.0, 20.0, 30.0];

    /// Runs `seconds` at a frame rate and returns every size on the way.
    fn play(growth: &mut Growth, seconds: f32, rate: f32, is_hovered: bool) -> Vec<f32> {
        let frames = (seconds * rate).round() as usize;
        (0..frames)
            .map(|_| {
                growth.advance(1000.0 / rate, is_hovered, NATIVE);
                growth.scale
            })
            .collect()
    }

    #[test]
    fn an_icon_grows_and_shrinks_without_overshooting() {
        for rate in [30.0, 60.0, 180.0] {
            let mut growth = Growth::new(SHADE);
            let up = play(&mut growth, 0.5, rate, true);
            assert!(up.is_sorted() && up[0] > 1.0);
            assert_eq!(up.last(), Some(&LARGE));
            let down = play(&mut growth, 0.5, rate, false);
            assert!(down.is_sorted_by(|a, b| a >= b) && down[0] < LARGE);
            assert_eq!(down.last(), Some(&1.0));
        }
    }

    #[test]
    fn the_frame_rate_does_not_change_the_speed() {
        let size_after = |rate| {
            let mut growth = Growth::new(SHADE);
            play(&mut growth, 0.1, rate, true);
            growth.scale
        };
        assert!((size_after(60.0) - size_after(180.0)).abs() < 0.001);
    }

    #[test]
    fn a_resting_icon_needs_no_new_pictures() {
        let mut growth = Growth::new(SHADE);
        play(&mut growth, 1.0, 60.0, true);
        assert_eq!(growth.advance(16.0, true, NATIVE), Motion::Resting);
        assert_eq!(growth.shade, SHADE);
    }

    #[test]
    fn an_icon_is_released_when_it_looks_like_the_real_one() {
        let mut growth = Growth::new(SHADE);
        play(&mut growth, 0.5, 60.0, true);
        let mut ms = 0.0;
        while growth.advance(5.0, false, NATIVE) != Motion::Finished {
            ms += 5.0;
        }
        assert!((FADE_MS.0..FADE_MS.1).contains(&ms), "after {ms} ms");
        assert_eq!(growth.scale, 1.0);
        for (ours, windows) in growth.shade.iter().zip(NATIVE) {
            assert!((ours - windows).abs() <= 1.0);
        }
    }

    /// Follows the mouse, pressed or not, on an icon or not, and says whether it ends in a drag.
    fn is_drag(steps: &[(bool, i32, i32, bool)]) -> bool {
        let mut press = Press::None;
        for &(is_down, x, y, is_on_icon) in steps {
            press.follow(is_down, POINT { x, y }, is_on_icon, 4);
        }
        matches!(press, Press::Drag)
    }

    #[test]
    fn picking_up_an_icon_is_a_drag_until_the_button_is_released() {
        assert!(is_drag(&[(true, 100, 20, true), (true, 104, 20, true)]));
        assert!(is_drag(&[(true, 100, 20, true), (true, 100, 16, true)]));
        let there_and_back = [
            (true, 100, 20, true),
            (true, 200, -300, false),
            (true, 100, 20, true),
        ];
        assert!(is_drag(&there_and_back));
        let released = [there_and_back.as_slice(), &[(false, 100, 20, true)]].concat();
        assert!(!is_drag(&released));
    }

    #[test]
    fn a_click_and_a_file_from_elsewhere_are_no_drag_of_an_icon() {
        assert!(!is_drag(&[(true, 100, 20, true), (true, 103, 18, true)]));
        assert!(!is_drag(&[(false, 90, 20, true), (false, 200, 20, true)]));
        let file = [
            (true, 100, -500, false),
            (true, 100, 20, true),
            (true, 150, 20, true),
        ];
        assert!(!is_drag(&file));
    }

    /// Runs the real effect on the real taskbar beside an installed Orbit Studio:
    /// `cargo test --release real_dock -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a person or a script that moves the mouse"]
    fn real_dock() {
        use windows::Win32::UI::HiDpi::*;
        unsafe {
            _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let taskbar = Taskbar::find().unwrap();
        let seconds = std::env::var("ORBIT_SECONDS").ok();
        let seconds = seconds.and_then(|s| s.parse().ok()).unwrap_or(6);
        let effect = DockHover::start(taskbar.window);
        std::thread::sleep(Duration::from_secs(seconds));
        drop(effect);
        std::thread::sleep(Duration::from_millis(200));
    }
}
