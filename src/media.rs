//! What is playing, from every app that reports its music to Windows. Asking an app can take a
//! while, so all of it happens on its own thread.
//!
//! A session's playback state and timeline are read inside its own change events, never whenever
//! it suits us: Windows can otherwise free the same memory twice and end the program. See
//! `docs/how-to/troubleshooting/media.md`.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::{Error, HSTRING, Ref, Result};

use crate::canvas::Canvas;
use crate::picture;

/// Sent to the owner window when `song` has something new.
pub const MESSAGE: u32 = WM_APP + 7;
/// Right after signing in the service may not run yet.
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// Once in a while the song right after a change is still the old one, with no further event.
/// So it is read again shortly after each change, and now and then in between.
const SETTLED_AFTER: Duration = Duration::from_millis(300);
const RECHECK_AFTER: Duration = Duration::from_secs(5);

/// Covers are far smaller. A larger one is left out, to stay light.
const LARGEST_COVER: u64 = 8 * 1024 * 1024;

pub struct Cover {
    /// Differs when the picture or its size does.
    pub id: u64,
    /// At least as large as the square asked for.
    pub picture: Canvas,
}

/// What is playing now.
#[derive(Clone, Default)]
pub struct Playing {
    /// `None` while no app has a song.
    pub song: Option<Song>,
    /// Only while covers are asked for.
    pub cover: Option<Arc<Cover>>,
    /// `None` when the app doesn't say how long the song is.
    pub timeline: Option<Timeline>,
}

/// How far the song was when the app last said so.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Timeline {
    pub position: Duration,
    pub length: Duration,
    pub measured: Instant,
}

impl Timeline {
    /// Apps report only now and then; in between a playing song is counted on by the clock.
    pub fn at(&self, now: Instant, is_playing: bool) -> Duration {
        let since = if is_playing {
            now.saturating_duration_since(self.measured)
        } else {
            Duration::ZERO
        };
        (self.position + since).min(self.length)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub is_playing: bool,
    pub can_go_back: bool,
    pub can_skip: bool,
}

impl Song {
    pub fn text(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} \u{2013} {}", self.title, self.artist)
        }
    }

    pub fn allows(&self, button: Button) -> bool {
        match button {
            Button::Previous => self.can_go_back,
            Button::PlayPause => true,
            Button::Next => self.can_skip,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

impl Button {
    pub const ALL: [Self; 3] = [Self::Previous, Self::PlayPause, Self::Next];

    /// In Windows' own font for symbols.
    pub fn symbol(self, is_playing: bool) -> &'static str {
        match self {
            Self::Previous => "\u{E892}",
            Self::PlayPause if is_playing => "\u{E769}",
            Self::PlayPause => "\u{E768}",
            Self::Next => "\u{E893}",
        }
    }
}

enum Signal {
    /// An app started or stopped reporting its music.
    Sessions,
    /// Another song, or play and pause.
    Song,
    /// The app said how far the song is.
    Time,
    Press(Button),
    /// How large covers have to be, or `None` for no covers.
    CoverSide(Option<i32>),
    Stop,
}

pub struct Media {
    signals: Sender<Signal>,
    playing: Arc<Mutex<Playing>>,
    cover_side: Option<i32>,
}

impl Media {
    pub fn start(owner: HWND) -> Self {
        let (signals, waiting) = channel();
        let playing = Arc::new(Mutex::new(Playing::default()));
        let listener = Listener {
            signals: signals.clone(),
            playing: playing.clone(),
            owner: owner.0 as isize,
        };
        std::thread::spawn(move || listener.run(&waiting));
        Self {
            signals,
            playing,
            cover_side: None,
        }
    }

    pub fn playing(&self) -> Playing {
        self.playing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Asks for covers that fill a square of `side` pixels, or for none.
    pub fn set_cover_side(&mut self, side: Option<i32>) {
        if self.cover_side != side {
            self.cover_side = side;
            _ = self.signals.send(Signal::CoverSide(side));
        }
    }

    pub fn press(&self, button: Button) {
        // Fails only if the thread is gone, and then no song is shown to press buttons for.
        _ = self.signals.send(Signal::Press(button));
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        // The thread ends by itself; waiting for it could mean waiting for a slow app.
        _ = self.signals.send(Signal::Stop);
    }
}

struct Listener {
    signals: Sender<Signal>,
    playing: Arc<Mutex<Playing>>,
    /// The window handle as a number, because `HWND` can't cross threads.
    owner: isize,
}

impl Listener {
    fn run(&self, waiting: &Receiver<Signal>) {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut side = None;
        loop {
            // An error means the service isn't there, or restarted; then start over.
            if self.listen(waiting, &mut side).is_ok() {
                return;
            }
            self.publish(None, None, None);
            std::thread::sleep(RETRY_AFTER);
        }
    }

    /// Returns without an error only when told to stop.
    fn listen(&self, waiting: &Receiver<Signal>, side: &mut Option<i32>) -> Result<()> {
        let manager = Manager::RequestAsync()?.join()?;
        let signals = self.signals.clone();
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            _ = signals.send(Signal::Sessions);
            Ok(())
        }))?;
        let signals = self.signals.clone();
        manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            _ = signals.send(Signal::Song);
            Ok(())
        }))?;

        let mut sessions = self.watch_sessions(&manager, Vec::new())?;
        let mut patience = SETTLED_AFTER;
        // Unlike the song, the cover is only read again after a change: it can be large.
        let mut is_cover_due = true;
        let mut cover: Option<Arc<Cover>> = None;
        // A paused app's report is old by the time it plays again, so counting starts here.
        let mut resumed: Option<Instant> = None;
        let mut was_playing = false;
        loop {
            for watched in &mut sessions {
                watched.ask_if_silent();
            }
            let current = choose(&manager, &sessions).map(|w| (w.session.clone(), w.told()));
            // An app that closes mid-question has no song; its Sessions signal follows.
            let read = current
                .as_ref()
                .and_then(|(session, told)| read_song(session, told.playback?).ok().flatten());
            let (song, thumbnail) = read.unzip();
            let is_playing = song.as_ref().is_some_and(|song| song.is_playing);
            if is_playing && !was_playing {
                resumed = Some(Instant::now());
            }
            was_playing = is_playing;
            let timeline = current.as_ref().and_then(|(_, told)| told.timeline);
            let timeline = timeline.map(|mut timeline| {
                timeline.measured = resumed.map_or(timeline.measured, |r| timeline.measured.max(r));
                timeline
            });
            self.publish(song, cover.clone(), timeline);
            if is_cover_due {
                let known = cover.take();
                cover = side
                    .zip(thumbnail.flatten())
                    .and_then(|(side, thumbnail)| read_cover(&thumbnail, side, known).ok());
                self.publish_cover(cover.clone());
            }

            let first = match waiting.recv_timeout(patience) {
                Ok(first) => first,
                Err(RecvTimeoutError::Timeout) => {
                    // Some apps bring the cover a moment after the song.
                    is_cover_due = patience == SETTLED_AFTER;
                    patience = RECHECK_AFTER;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            let signals: Vec<Signal> = std::iter::once(first).chain(waiting.try_iter()).collect();
            // A new position alone changes neither the song nor its cover.
            is_cover_due = signals.iter().any(|s| !matches!(s, Signal::Time));
            if is_cover_due {
                patience = SETTLED_AFTER;
            }
            for signal in signals {
                match signal {
                    Signal::Sessions => {
                        sessions = self.watch_sessions(&manager, std::mem::take(&mut sessions))?;
                    }
                    Signal::Song | Signal::Time => {}
                    Signal::CoverSide(wanted) => *side = wanted,
                    Signal::Stop => return Ok(()),
                    Signal::Press(button) => {
                        if let Some((session, told)) = &current {
                            // The app may refuse; the bar keeps showing what really plays.
                            _ = press(session, button, told.is_playing());
                        }
                    }
                }
            }
        }
    }

    /// Sessions in `known` that are still there stay as they are, with what they told.
    fn watch_sessions(&self, manager: &Manager, mut known: Vec<Watched>) -> Result<Vec<Watched>> {
        let sessions = manager.GetSessions()?.into_iter();
        Ok(sessions
            .map(
                |session| match known.iter().position(|w| w.session == session) {
                    Some(at) => known.swap_remove(at),
                    None => Watched::new(session, &self.signals),
                },
            )
            .collect())
    }

    /// A new position is stored without a message: what shows it looks by itself.
    fn publish(&self, song: Option<Song>, cover: Option<Arc<Cover>>, timeline: Option<Timeline>) {
        let mut shared = self.playing.lock().unwrap_or_else(PoisonError::into_inner);
        shared.timeline = timeline;
        if shared.song != song {
            *shared = Playing {
                song,
                cover,
                timeline,
            };
            self.announce();
        }
    }

    fn publish_cover(&self, cover: Option<Arc<Cover>>) {
        let mut shared = self.playing.lock().unwrap_or_else(PoisonError::into_inner);
        let id = |cover: &Option<Arc<Cover>>| cover.as_ref().map(|c| c.id);
        if id(&shared.cover) != id(&cover) {
            shared.cover = cover;
            self.announce();
        }
    }

    fn announce(&self) {
        let owner = Some(HWND(self.owner as *mut _));
        // If this is lost, the regular update shows the change a little later.
        unsafe { _ = PostMessageW(owner, MESSAGE, WPARAM(0), LPARAM(0)) };
    }
}

#[derive(Clone, Copy)]
struct Playback {
    status: Status,
    can_go_back: bool,
    can_skip: bool,
}

/// What a session last said about itself.
#[derive(Clone, Copy, Default)]
struct Told {
    playback: Option<Playback>,
    timeline: Option<Timeline>,
}

impl Told {
    fn is_playing(&self) -> bool {
        self.playback.is_some_and(|p| p.status == Status::Playing)
    }
}

fn lock(told: &Mutex<Told>) -> MutexGuard<'_, Told> {
    told.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A session that signals its changes and notes what it says, until dropped.
struct Watched {
    session: Session,
    /// The app it belongs to.
    app: HSTRING,
    told: Arc<Mutex<Told>>,
    /// `None` once it was asked.
    silent_since: Option<Instant>,
    song_event: Option<i64>,
    playback_event: Option<i64>,
    time_event: Option<i64>,
}

impl Watched {
    /// A session that just closed can't be watched and needs no watching.
    fn new(session: Session, signals: &Sender<Signal>) -> Self {
        let told = Arc::new(Mutex::new(Told::default()));
        let on_song = signals.clone();
        let song_event = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            _ = on_song.send(Signal::Song);
            Ok(())
        }));
        let (on_playback, notes) = (signals.clone(), told.clone());
        let playback_event =
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |sender: Ref<Session>, _| {
                if let Some(Ok(playback)) = sender.as_ref().map(read_playback) {
                    lock(&notes).playback = Some(playback);
                }
                _ = on_playback.send(Signal::Song);
                Ok(())
            }));
        let (on_time, notes) = (signals.clone(), told.clone());
        let time_event = session.TimelinePropertiesChanged(&TypedEventHandler::new(
            move |sender: Ref<Session>, _| {
                if let Some(Ok(timeline)) = sender.as_ref().map(read_timeline) {
                    lock(&notes).timeline = timeline;
                }
                _ = on_time.send(Signal::Time);
                Ok(())
            },
        ));
        Self {
            app: session.SourceAppUserModelId().unwrap_or_default(),
            session,
            told,
            silent_since: Some(Instant::now()),
            song_event: song_event.ok(),
            playback_event: playback_event.ok(),
            time_event: time_event.ok(),
        }
    }

    fn told(&self) -> Told {
        *lock(&self.told)
    }

    /// A paused app may send no events for hours, so what it never told is asked for, once.
    /// This is the one unprotected read. It waits out the burst of changes of a starting app.
    fn ask_if_silent(&mut self) {
        if self
            .silent_since
            .is_none_or(|t| t.elapsed() < SETTLED_AFTER)
        {
            return;
        }
        self.silent_since = None;
        let told = self.told();
        if told.playback.is_none() {
            let playback = read_playback(&self.session).ok();
            let mut told = lock(&self.told);
            told.playback = told.playback.or(playback);
        }
        if told.timeline.is_none() {
            let timeline = read_timeline(&self.session).ok().flatten();
            let mut told = lock(&self.told);
            told.timeline = told.timeline.or(timeline);
        }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        if let Some(token) = self.song_event {
            _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback_event {
            _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.time_event {
            _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

/// Windows' current session comes as an object of its own, so it is known by its app.
fn choose<'a>(manager: &Manager, sessions: &'a [Watched]) -> Option<&'a Watched> {
    let current = manager
        .GetCurrentSession()
        .and_then(|session| session.SourceAppUserModelId())
        .ok();
    let states: Vec<(bool, bool)> = sessions
        .iter()
        .map(|w| (w.told().is_playing(), current.as_ref() == Some(&w.app)))
        .collect();
    preferred(&states).map(|at| &sessions[at])
}

/// Which session to show, from whether each is playing and is the current one. Something that
/// plays wins over what Windows considers current, which may be paused.
fn preferred(sessions: &[(bool, bool)]) -> Option<usize> {
    let first = |wanted: fn(&(bool, bool)) -> bool| sessions.iter().position(wanted);
    first(|&(plays, is_current)| plays && is_current)
        .or_else(|| first(|&(plays, _)| plays))
        .or_else(|| first(|&(_, is_current)| is_current))
}

/// Only for a session's playback event, and `Watched::ask_if_silent`.
fn read_playback(session: &Session) -> Result<Playback> {
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    Ok(Playback {
        status: info.PlaybackStatus()?,
        can_go_back: controls.IsPreviousEnabled()?,
        can_skip: controls.IsNextEnabled()?,
    })
}

/// The song, and where its cover can be read.
fn read_song(
    session: &Session,
    playback: Playback,
) -> Result<Option<(Song, Option<IRandomAccessStreamReference>)>> {
    let status = playback.status;
    if !matches!(status, Status::Playing | Status::Paused | Status::Changing) {
        return Ok(None);
    }
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let title = properties.Title()?.to_string_lossy().trim().to_owned();
    if title.is_empty() {
        return Ok(None);
    }
    let song = Song {
        title,
        artist: properties.Artist()?.to_string_lossy().trim().to_owned(),
        is_playing: status == Status::Playing,
        can_go_back: playback.can_go_back,
        can_skip: playback.can_skip,
    };
    Ok(Some((song, properties.Thumbnail().ok())))
}

/// Windows counts time in tenths of a microsecond, its dates from the year 1601.
const TICKS_PER_SECOND: i64 = 10_000_000;
const UNIX_EPOCH_IN_TICKS: i64 = 11_644_473_600 * TICKS_PER_SECOND;

fn ticks(value: i64) -> Duration {
    Duration::from_nanos(value.max(0) as u64 * 100)
}

/// Only for a session's timeline event, and `Watched::ask_if_silent`.
fn read_timeline(session: &Session) -> Result<Option<Timeline>> {
    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.duration;
    let length = ticks(timeline.EndTime()?.duration - start);
    if length.is_zero() {
        return Ok(None);
    }
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now = UNIX_EPOCH_IN_TICKS + (since_1970.as_nanos() / 100) as i64;
    let age = ticks(now - timeline.LastUpdatedTime()?.universal_time);
    let read = Instant::now();
    Ok(Some(Timeline {
        position: ticks(timeline.Position()?.duration - start).min(length),
        length,
        measured: read.checked_sub(age).unwrap_or(read),
    }))
}

/// Gives `known` back if it is still the right one.
fn read_cover(
    from: &IRandomAccessStreamReference,
    side: i32,
    known: Option<Arc<Cover>>,
) -> Result<Arc<Cover>> {
    let stream = from.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if !(1..=LARGEST_COVER).contains(&size) {
        return Err(Error::from(ERROR_INVALID_DATA));
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    let loaded = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; loaded as usize];
    reader.ReadBytes(&mut bytes)?;
    let mut hasher = DefaultHasher::new();
    (side, &bytes).hash(&mut hasher);
    let id = hasher.finish();
    match known.filter(|known| known.id == id) {
        Some(known) => Ok(known),
        None => {
            let picture = picture::read_square(&bytes, side)?;
            Ok(Arc::new(Cover { id, picture }))
        }
    }
}

fn press(session: &Session, button: Button, is_playing: bool) -> Result<bool> {
    match button {
        Button::Previous => session.TrySkipPreviousAsync(),
        Button::Next => session.TrySkipNextAsync(),
        Button::PlayPause if is_playing => session.TryPauseAsync(),
        Button::PlayPause => session.TryPlayAsync(),
    }?
    .join()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_buttons_follow_the_song() {
        let mut song = Song {
            title: "Title".into(),
            artist: "Artist".into(),
            is_playing: true,
            can_go_back: false,
            can_skip: true,
        };
        assert_eq!(song.text(), "Title \u{2013} Artist");
        assert!(!song.allows(Button::Previous));
        assert!(song.allows(Button::PlayPause) && song.allows(Button::Next));
        song.artist.clear();
        assert_eq!(song.text(), "Title");
    }

    #[test]
    fn a_playing_session_wins_over_a_paused_current_one() {
        let (plays, current, idle) = ((true, false), (false, true), (false, false));
        assert_eq!(preferred(&[idle, current, plays]), Some(2));
        assert_eq!(preferred(&[plays, (true, true)]), Some(1));
        assert_eq!(preferred(&[idle, current]), Some(1));
        assert_eq!(preferred(&[idle, idle]), None);
        assert_eq!(preferred(&[]), None);
    }

    #[test]
    fn a_playing_song_is_counted_on_and_stays_within_its_length() {
        let measured = Instant::now();
        let timeline = Timeline {
            position: Duration::from_secs(60),
            length: Duration::from_secs(180),
            measured,
        };
        let later = measured + Duration::from_secs(5);
        assert_eq!(timeline.at(later, true), Duration::from_secs(65));
        assert_eq!(timeline.at(later, false), Duration::from_secs(60));
        let much_later = measured + Duration::from_secs(600);
        assert_eq!(timeline.at(much_later, true), timeline.length);
    }
}
