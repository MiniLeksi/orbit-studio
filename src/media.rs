//! What is playing, from every app that reports its music to Windows. Asking an app can take a
//! while, so all of it happens on its own thread.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::Result;

/// Sent to the owner window when `song` has something new.
pub const MESSAGE: u32 = WM_APP + 7;
/// Right after signing in the service may not run yet.
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// Once in a while the state right after a change is still the old one, with no further event.
/// So it is read again shortly after each change, and now and then in between.
const SETTLED_AFTER: Duration = Duration::from_millis(300);
const RECHECK_AFTER: Duration = Duration::from_secs(5);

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
}

enum Signal {
    /// An app started or stopped reporting its music.
    Sessions,
    /// Another song, or play and pause.
    Song,
    Press(Button),
    Stop,
}

pub struct Media {
    signals: Sender<Signal>,
    song: Arc<Mutex<Option<Song>>>,
}

impl Media {
    pub fn start(owner: HWND) -> Self {
        let (signals, waiting) = channel();
        let song = Arc::new(Mutex::new(None));
        let listener = Listener {
            signals: signals.clone(),
            song: song.clone(),
            owner: owner.0 as isize,
        };
        std::thread::spawn(move || listener.run(&waiting));
        Self { signals, song }
    }

    /// `None` while no app has a song.
    pub fn song(&self) -> Option<Song> {
        self.song
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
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
    song: Arc<Mutex<Option<Song>>>,
    /// The window handle as a number, because `HWND` can't cross threads.
    owner: isize,
}

impl Listener {
    fn run(&self, waiting: &Receiver<Signal>) {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        loop {
            // An error means the service isn't there, or restarted; then start over.
            if self.listen(waiting).is_ok() {
                return;
            }
            self.publish(None);
            std::thread::sleep(RETRY_AFTER);
        }
    }

    /// Returns without an error only when told to stop.
    fn listen(&self, waiting: &Receiver<Signal>) -> Result<()> {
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
        loop {
            let current = choose(&manager, &sessions);
            // An app that closes mid-question has no song; its Sessions signal follows.
            self.publish(current.as_ref().and_then(|s| read_song(s).ok().flatten()));

            let first = match waiting.recv_timeout(patience) {
                Ok(first) => first,
                Err(RecvTimeoutError::Timeout) => {
                    patience = RECHECK_AFTER;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            patience = SETTLED_AFTER;
            for signal in std::iter::once(first).chain(waiting.try_iter()) {
                match signal {
                    Signal::Sessions => sessions = self.watch_sessions(&manager)?,
                    Signal::Song => {}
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

    fn publish(&self, song: Option<Song>) {
        let mut shared = self.song.lock().unwrap_or_else(PoisonError::into_inner);
        if *shared != song {
            *shared = song;
            let owner = Some(HWND(self.owner as *mut _));
            // If this is lost, the bar's regular update shows the song a little later.
            unsafe { _ = PostMessageW(owner, MESSAGE, WPARAM(0), LPARAM(0)) };
        }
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

fn read_song(session: &Session) -> Result<Option<Song>> {
    let status = status(session)?;
    if !matches!(status, Status::Playing | Status::Paused | Status::Changing) {
        return Ok(None);
    }
    let controls = session.GetPlaybackInfo()?.Controls()?;
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let title = properties.Title()?.to_string_lossy().trim().to_owned();
    Ok((!title.is_empty()).then_some(Song {
        title,
        artist: properties.Artist()?.to_string_lossy().trim().to_owned(),
        is_playing: status == Status::Playing,
        can_go_back: controls.IsPreviousEnabled()?,
        can_skip: controls.IsNextEnabled()?,
    }))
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
