//! What is playing, from every app that reports its music to Windows. Asking an app can take a
//! while, so all of it happens on its own thread.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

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
use windows::core::{Error, Result};

use crate::canvas::Canvas;
use crate::picture;

/// Sent to the owner window when `song` has something new.
pub const MESSAGE: u32 = WM_APP + 7;
/// Right after signing in the service may not run yet.
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// Once in a while the state right after a change is still the old one, with no further event.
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
            self.publish(None, None);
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

        let mut sessions = self.watch_sessions(&manager)?;
        let mut patience = SETTLED_AFTER;
        // Unlike the song, the cover is only read again after a change: it can be large.
        let mut is_cover_due = true;
        let mut cover: Option<Arc<Cover>> = None;
        loop {
            let current = choose(&manager, &sessions);
            // An app that closes mid-question has no song; its Sessions signal follows.
            let read = current.as_ref().and_then(|s| read_song(s).ok().flatten());
            let (song, thumbnail) = read.unzip();
            self.publish(song, cover.clone());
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
            patience = SETTLED_AFTER;
            is_cover_due = true;
            for signal in std::iter::once(first).chain(waiting.try_iter()) {
                match signal {
                    Signal::Sessions => sessions = self.watch_sessions(&manager)?,
                    Signal::Song => {}
                    Signal::CoverSide(wanted) => *side = wanted,
                    Signal::Stop => return Ok(()),
                    Signal::Press(button) => {
                        if let Some(session) = &current {
                            // The app may refuse; the bar keeps showing what really plays.
                            _ = press(session, button);
                        }
                    }
                }
            }
        }
    }

    fn watch_sessions(&self, manager: &Manager) -> Result<Vec<Watched>> {
        let sessions = manager.GetSessions()?.into_iter();
        Ok(sessions
            .map(|session| Watched::new(session, &self.signals))
            .collect())
    }

    fn publish(&self, song: Option<Song>, cover: Option<Arc<Cover>>) {
        let mut shared = self.playing.lock().unwrap_or_else(PoisonError::into_inner);
        if shared.song != song {
            *shared = Playing { song, cover };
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

/// A session that signals its changes until dropped.
struct Watched {
    session: Session,
    song_event: Option<i64>,
    playback_event: Option<i64>,
}

impl Watched {
    /// A session that just closed can't be watched and needs no watching.
    fn new(session: Session, signals: &Sender<Signal>) -> Self {
        let on_song = signals.clone();
        let song_event = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            _ = on_song.send(Signal::Song);
            Ok(())
        }));
        let on_playback = signals.clone();
        let playback_event = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            _ = on_playback.send(Signal::Song);
            Ok(())
        }));
        Self {
            session,
            song_event: song_event.ok(),
            playback_event: playback_event.ok(),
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
    }
}

/// Something that plays wins over what Windows considers current, which may be paused.
fn choose(manager: &Manager, sessions: &[Watched]) -> Option<Session> {
    let playing = sessions
        .iter()
        .map(|w| &w.session)
        .find(|s| is_playing(s))
        .cloned();
    let current = manager.GetCurrentSession().ok();
    match current {
        Some(current) if is_playing(&current) => Some(current),
        current => playing.or(current),
    }
}

fn status(session: &Session) -> Result<Status> {
    session.GetPlaybackInfo()?.PlaybackStatus()
}

fn is_playing(session: &Session) -> bool {
    status(session) == Ok(Status::Playing)
}

/// The song, and where its cover can be read.
fn read_song(session: &Session) -> Result<Option<(Song, Option<IRandomAccessStreamReference>)>> {
    let status = status(session)?;
    if !matches!(status, Status::Playing | Status::Paused | Status::Changing) {
        return Ok(None);
    }
    let controls = session.GetPlaybackInfo()?.Controls()?;
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let title = properties.Title()?.to_string_lossy().trim().to_owned();
    if title.is_empty() {
        return Ok(None);
    }
    let song = Song {
        title,
        artist: properties.Artist()?.to_string_lossy().trim().to_owned(),
        is_playing: status == Status::Playing,
        can_go_back: controls.IsPreviousEnabled()?,
        can_skip: controls.IsNextEnabled()?,
    };
    Ok(Some((song, properties.Thumbnail().ok())))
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

fn press(session: &Session, button: Button) -> Result<bool> {
    match button {
        Button::Previous => session.TrySkipPreviousAsync(),
        Button::Next => session.TrySkipNextAsync(),
        Button::PlayPause if is_playing(session) => session.TryPauseAsync(),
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
}
