//! The media sessions of Windows (`GlobalSystemMediaTransportControlsSessionManager`), which
//! many players publish to: what they play, and the buttons they answer to.

use std::path::Path;
use std::time::Duration;

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::core::Result as WindowsResult;

use super::{stem, steps_by_file};
use crate::platform::browsers::MediaState;
use crate::platform::browsers::windows::{ticks_since_told, timeline};
use crate::platform::players::control::{Abilities, Address, Order, OrderError, Reading, Remote};
use crate::platform::players::seen::Seen;

#[derive(Default)]
pub(in crate::platform) struct Sessions {
    manager: Option<Manager>,
}

/// A session, the application it belongs to and what it plays.
pub(in crate::platform) struct Published {
    pub app: String,
    session: Session,
    pub reading: Reading,
    /// How long ago it last said where it is.
    pub told: Option<Duration>,
}

impl Sessions {
    /// Gives each player the session it publishes. One that could be of two players is given to
    /// none.
    pub(super) fn give(&mut self, players: &mut [Seen]) {
        let sessions = match self.list() {
            Ok(sessions) => sessions,
            Err(error) => {
                log::debug!("players: the media sessions cannot be read ({error})");
                return;
            }
        };
        for at in 0..players.len() {
            let Some(program) = players[at].program.clone() else {
                continue;
            };
            let twins = players
                .iter()
                .filter(|player| {
                    let other = player.program.as_deref().and_then(stem);
                    other
                        .zip(stem(&program))
                        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b))
                })
                .count();
            let own = sessions
                .iter()
                .filter(|published| is_of(&published.app, &program));
            let own: Vec<&Published> = match twins > 1 || own.clone().count() > 1 {
                true => own.filter(|session| names(&players[at], session)).collect(),
                false => own.collect(),
            };
            let [published] = own.as_slice() else {
                continue;
            };
            let mut reading = published.reading.clone();
            if !steps_by_file(Some(&program)) {
                (reading.can.next, reading.can.previous) = (false, false);
            }
            let title = reading.title.clone().unwrap_or_default();
            let app = published.app.clone();
            players[at].session = Some((Address::Session { app, title }, reading));
        }
    }

    /// The session of an application that plays exactly that title: a browser gives its only
    /// session to whichever of its tabs played last.
    pub(in crate::platform) fn page(
        &mut self,
        app: &str,
        title: &str,
    ) -> Result<Opened, OrderError> {
        let found = self.find(app, title)?;
        let shown = read(&found.session).ok().flatten();
        match shown.and_then(|reading| reading.title).as_deref() == Some(title) {
            true => Ok(found),
            false => Err(OrderError::Gone),
        }
    }

    /// The session of an application. The title only decides between several.
    pub(super) fn find(&mut self, app: &str, title: &str) -> Result<Opened, OrderError> {
        let mut sessions = self.list().map_err(|_| OrderError::NotConnected)?;
        sessions.retain(|published| published.app == app);
        if sessions.len() > 1 {
            sessions.retain(|published| published.reading.title.as_deref() == Some(title));
        }
        match sessions.pop() {
            None => Err(OrderError::Gone),
            Some(_) if !sessions.is_empty() => Err(OrderError::Ambiguous),
            Some(published) => Ok(Opened {
                session: published.session,
                steps: true,
            }),
        }
    }

    pub(in crate::platform) fn list(&mut self) -> WindowsResult<Vec<Published>> {
        let manager = match &self.manager {
            Some(manager) => manager.clone(),
            None => Manager::RequestAsync()?.join()?,
        };
        // Taken again next time if it is lost now.
        self.manager = None;
        let sessions = manager.GetSessions()?;
        self.manager = Some(manager);
        let published = |session: Session| {
            // One that closes meanwhile does not hide the others.
            Some(Published {
                app: session.SourceAppUserModelId().ok()?.to_string_lossy(),
                reading: read(&session).ok()??,
                told: session
                    .GetTimelineProperties()
                    .ok()
                    .and_then(|line| ticks_since_told(&line))
                    .map(|ticks| Duration::from_nanos(ticks.unsigned_abs() * 100)),
                session,
            })
        };
        Ok(sessions.into_iter().filter_map(published).collect())
    }
}

/// One session, to carry out orders.
pub(in crate::platform) struct Opened {
    session: Session,
    /// Whether its "next" is the next file.
    pub steps: bool,
}

impl Remote for Opened {
    fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
        let mut reading = read(&self.session).map_err(|_| OrderError::Gone)?;
        if let Some(reading) = reading.as_mut().filter(|_| !self.steps) {
            (reading.can.next, reading.can.previous) = (false, false);
        }
        Ok(reading)
    }

    fn send(&mut self, order: Order) -> Result<(), OrderError> {
        let session = &self.session;
        let pending = match order {
            Order::Pause => session.TryPauseAsync(),
            Order::Resume => session.TryPlayAsync(),
            Order::Seek(to) => {
                ticks(session, to).and_then(|to| session.TryChangePlaybackPositionAsync(to))
            }
            Order::Next => session.TrySkipNextAsync(),
            Order::Previous => session.TrySkipPreviousAsync(),
        };
        match pending.and_then(|pending| pending.join()) {
            Ok(true) => Ok(()),
            Ok(false) => Err(OrderError::Refused),
            Err(_) => Err(OrderError::Gone),
        }
    }
}

/// A position as the session counts it: in steps of 100 ns, and not always from zero.
fn ticks(session: &Session, to: Duration) -> WindowsResult<i64> {
    let start = session.GetTimelineProperties()?.StartTime()?.Duration;
    let ticks = i64::try_from(to.as_nanos() / 100).unwrap_or(i64::MAX);
    Ok(start.saturating_add(ticks))
}

/// `None` when nothing plays.
fn read(session: &Session) -> WindowsResult<Option<Reading>> {
    let info = session.GetPlaybackInfo()?;
    let state = match info.PlaybackStatus()? {
        Status::Playing => MediaState::Playing,
        Status::Paused => MediaState::Paused,
        _ => return Ok(None),
    };
    let title = session
        .TryGetMediaPropertiesAsync()
        .and_then(|pending| pending.join())
        .and_then(|properties| properties.Title())
        .map(|title| title.to_string_lossy())
        .ok()
        .filter(|title| !title.trim().is_empty());
    let (position, duration) = timeline(session, state).unwrap_or_default();
    let buttons = info.Controls()?;
    let on = |button: WindowsResult<bool>| button.unwrap_or(false);
    // Windows turns off "play" while it plays and "pause" while it is paused.
    let toggles = on(buttons.IsPauseEnabled()) || on(buttons.IsPlayEnabled());
    Ok(Some(Reading {
        path: None,
        streamed: None,
        web: None,
        title,
        state: Some(state),
        position,
        duration,
        language: None,
        can: Abilities {
            pause: toggles,
            resume: toggles,
            seek: on(buttons.IsPlaybackPositionEnabled()) && duration.is_some(),
            next: on(buttons.IsNextEnabled()),
            previous: on(buttons.IsPreviousEnabled()),
        },
    }))
}

/// Whether an application id is the one of a program. Windows gives a desktop program the path
/// or the name of its executable; one may also choose its own, "Company.Program".
pub(in crate::platform) fn is_of(app: &str, program: &Path) -> bool {
    let Some(program) = stem(program) else {
        return false;
    };
    let name = app.rsplit(['\\', '/']).next().unwrap_or(app);
    let bare = match name.len().checked_sub(4).and_then(|at| name.get(at..)) {
        Some(end) if end.eq_ignore_ascii_case(".exe") => &name[..name.len() - 4],
        _ => name,
    };
    bare.eq_ignore_ascii_case(&program)
        || bare
            .split(['.', '!'])
            .any(|part| part.eq_ignore_ascii_case(&program))
}

/// Whether a player's windows or files name what a session plays.
fn names(player: &Seen, published: &Published) -> bool {
    let Some(title) = published.reading.title.as_deref() else {
        return false;
    };
    let title = title.to_lowercase();
    let files = player
        .files
        .iter()
        .filter_map(|file| Some(file.file_name()?.to_string_lossy().into_owned()));
    player
        .titles
        .iter()
        .cloned()
        .chain(files)
        .any(|shown| shown.to_lowercase().contains(&title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_application_id_is_matched_to_its_program() {
        let program = Path::new(r"C:\Program Files\mpv\mpv.exe");
        for app in [
            "mpv.exe",
            "mpv",
            r"C:\Program Files\mpv\mpv.exe",
            r"{6D809377-6AF0-444B-8957-A3773F02200E}\mpv\MPV.exe",
            "Some.mpv",
        ] {
            assert!(is_of(app, program), "{app}");
        }
        for app in [
            "",
            r"C:\Program Files\mpv\other.exe",
            "mpvnet.exe",
            "Spotify.exe",
            "é",
        ] {
            assert!(!is_of(app, program), "{app}");
        }
    }

    /// Needs an mpv that has media controls (0.39 or later). Only the session of the mpv started
    /// here is read and controlled: it is told by its title.
    #[test]
    #[ignore = "starts a real mpv and lists the real media sessions"]
    fn a_real_session_is_read_and_obeys() {
        use crate::platform::players::control::carry_out;
        use crate::platform::players::real_mpv::{RealMpv, until};

        super::super::start_com();
        let title = format!("teto test {}", std::process::id());
        let named = format!("--force-media-title={title}");
        let _real = RealMpv::start("session", &["--media-controls=yes", &named]);
        let mut sessions = Sessions::default();
        let mut own = move || {
            let mut found = sessions.list().ok()?;
            found.retain(|published| published.reading.title.as_deref() == Some(title.as_str()));
            found.pop()
        };
        let mut wait = |what: &str, done: &dyn Fn(&Reading) -> bool| {
            let mut last = None;
            until(what, || {
                last = own().filter(|published| done(&published.reading));
                last.is_some()
            });
            last.expect("a session")
        };
        let first = wait("it plays", &|reading| {
            reading.state == Some(MediaState::Playing) && reading.duration.is_some()
        });
        assert!(is_of(&first.app, Path::new("mpv.exe")), "{}", first.app);
        assert!(first.reading.can.pause && first.reading.can.resume && first.reading.can.seek);
        let mut opened = Opened {
            session: first.session,
            steps: false,
        };
        let mut order = |order| carry_out(&mut opened, order);
        order(Order::Pause).expect("pause");
        wait("it is paused", &|reading| {
            reading.state == Some(MediaState::Paused)
        });
        order(Order::Seek(Duration::from_secs(300))).expect("seek");
        wait("it went there", &|reading| {
            let away = reading
                .position
                .map(|at| at.abs_diff(Duration::from_secs(300)));
            away.is_some_and(|away| away < Duration::from_secs(3))
        });
        order(Order::Resume).expect("resume");
        wait("it plays again", &|reading| {
            reading.state == Some(MediaState::Playing)
        });
        assert_eq!(
            order(Order::Next),
            Err(OrderError::NoNeighbour),
            "its next is a chapter"
        );
    }
}
