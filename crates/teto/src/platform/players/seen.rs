//! What a scan saw of one player, and the video it makes of it.

use std::path::{Path, PathBuf};

use super::control::{self, Address, Channel, Connections, Reading, Target};
use super::list::{Player, Strategy, WindowTitle};
use super::{Control, MpvConf, OpenVideo, PlayerState};
use crate::domain::file_name::{MediaKind, media_kind};
use crate::platform::browsers::MediaState;

/// Everything the system says of one player.
#[derive(Default)]
pub(super) struct Seen {
    pub name: String,
    /// The player in the list, if it is there.
    pub known: Option<&'static Player>,
    pub process: Option<u32>,
    pub program: Option<PathBuf>,
    /// Its windows, the front one first.
    pub windows: Vec<isize>,
    /// The titles of its windows, as they are shown.
    pub titles: Vec<String>,
    /// The files it holds open, whatever they are.
    pub files: Vec<PathBuf>,
    /// What it publishes to the system.
    pub session: Option<(Address, Reading)>,
    pub audible: Option<bool>,
}

/// What a player's own interface answered.
enum Own {
    /// It has none, or not one that is known here.
    None,
    /// It has one, which is off or does not answer.
    Off(Channel),
    On(Address, Reading),
    /// It answers that nothing is open.
    Idle,
}

impl Seen {
    /// Asks the player itself, then puts together what is known. `None` when no video is open.
    pub(super) fn video(self, connections: &Connections) -> Option<OpenVideo> {
        let own = self.ask(connections);
        self.describe(own)
    }

    fn ask(&self, connections: &Connections) -> Own {
        let Some(channel) = self.known.and_then(|player| Channel::of(&player.name)) else {
            return Own::None;
        };
        let address = match channel {
            Channel::Mpv => MpvConf::of_player(&self.name, self.program.as_deref())
                .and_then(|conf| conf.address())
                .map(Address::Mpv),
            Channel::Vlc => connections.vlc.is_some().then_some(Address::Vlc),
            Channel::Mpc => connections.mpc.map(|_| Address::Mpc),
            Channel::Kodi => connections.kodi.map(|_| Address::Kodi),
            Channel::PotPlayer => self.windows.first().copied().map(Address::PotPlayer),
            Channel::MediaSession | Channel::Mpris => None,
        };
        let (Some(address), Some(process)) = (address, self.process) else {
            return Own::Off(channel);
        };
        let answer = control::connect(&address, process, connections)
            .and_then(|mut remote| remote.reading());
        match answer {
            Ok(Some(reading)) => Own::On(address, reading),
            Ok(None) => Own::Idle,
            Err(error) => {
                log::debug!("players: {} is not connected ({error})", self.name);
                Own::Off(channel)
            }
        }
    }

    fn describe(self, own: Own) -> Option<OpenVideo> {
        let (own, offers) = match own {
            Own::Idle => return None,
            Own::On(address, reading) => (Some((address, reading)), None),
            Own::Off(channel) => (None, Some(channel)),
            Own::None => (None, None),
        };
        let shown = self.shown_title();
        let readings = || {
            [&own, &self.session]
                .into_iter()
                .flatten()
                .map(|(_, reading)| reading)
        };
        let named = readings().find_map(|reading| reading.path.clone());
        let streamed = readings().find_map(|reading| reading.streamed.clone());
        let web = readings().find_map(|reading| reading.web.clone());
        let kinds = |kind| {
            self.files
                .iter()
                .filter(move |file| kind_of(file) == Some(kind))
        };
        let clues: Vec<&str> = readings()
            .filter_map(|reading| reading.title.as_deref())
            .chain(shown.as_deref())
            .chain(self.titles.iter().map(String::as_str))
            .collect();
        let videos: Vec<&PathBuf> = kinds(MediaKind::Video).collect();
        // The player's own word comes first, then the files it holds open.
        let path = match named.as_deref().and_then(kind_of) {
            Some(MediaKind::Sound) => return None,
            Some(MediaKind::Video) => named,
            None => pick(&videos, &clues).or_else(|| {
                shown
                    .as_deref()
                    .filter(|title| is_full_path(title))
                    .map(PathBuf::from)
                    .filter(|path| kind_of(path) == Some(MediaKind::Video))
            }),
        };
        let title = shown
            .or_else(|| readings().find_map(|reading| reading.title.clone()))
            .filter(|title| !title.trim().is_empty());
        let music = videos.is_empty() && kinds(MediaKind::Sound).next().is_some()
            || title.as_deref().and_then(media_kind) == Some(MediaKind::Sound);
        if path.is_none() && (title.is_none() || music) {
            return None;
        }
        let state = readings().find_map(|reading| reading.state);
        let position = readings().find_map(|reading| reading.position);
        let duration = readings().find_map(|reading| reading.duration);
        let language = readings().find_map(|reading| reading.language);
        // A player that takes no order at all is only read.
        let (control, target) = own
            .or(self.session)
            .filter(|(_, reading)| reading.can.any())
            .map(|(address, reading)| {
                let control = Control {
                    channel: address.channel(),
                    can: reading.can,
                };
                let target = Target {
                    process: self.process,
                    program: self.program.clone(),
                    address,
                };
                (control, target)
            })
            .unzip();
        Some(OpenVideo {
            player: self.name,
            process: self.process,
            program: self.program,
            path,
            streamed,
            web,
            title,
            state: match state {
                Some(MediaState::Playing) => PlayerState::Playing,
                Some(MediaState::Paused) => PlayerState::Paused,
                None => PlayerState::Unknown,
            },
            audible: self.audible,
            position,
            duration,
            language,
            control,
            offers,
            target,
        })
    }

    /// The media its windows name, when its windows are known to name one.
    fn shown_title(&self) -> Option<String> {
        let player = self.known?;
        if !player.uses(Strategy::WindowTitle) {
            return None;
        }
        self.titles.iter().find_map(|title| {
            let title = match player.media_title(title) {
                WindowTitle::Media(title) => title,
                WindowTitle::Empty => return None,
                WindowTitle::Unknown(title) => without_player(&title, &player.name).to_owned(),
            };
            let title = title.trim();
            (!title.is_empty() && !title.eq_ignore_ascii_case(&player.name))
                .then(|| title.to_owned())
        })
    }
}

/// The file a player plays, out of those it holds open. A player may keep the next one open
/// too: its titles then tell, and nothing is guessed when they do not.
fn pick(files: &[&PathBuf], clues: &[&str]) -> Option<PathBuf> {
    let mut files: Vec<&PathBuf> = files.to_vec();
    files.sort();
    files.dedup();
    if let [file] = files.as_slice() {
        return Some((*file).clone());
    }
    let stem = |file: &Path| {
        let stem = file.file_stem()?.to_string_lossy().to_lowercase();
        (!stem.is_empty()).then_some(stem)
    };
    let clues: Vec<String> = clues.iter().map(|clue| clue.to_lowercase()).collect();
    // "Show - 1" is in "Show - 12" as well: the longest name wins.
    let named = files
        .iter()
        .filter_map(|file| Some((stem(file)?, file)))
        .filter(|(stem, _)| clues.iter().any(|clue| clue.contains(stem.as_str())))
        .max_by_key(|(stem, _)| stem.len());
    if let Some((longest, file)) = named {
        let twins = files
            .iter()
            .filter(|file| stem(file).as_deref() == Some(longest.as_str()))
            .count();
        return (twins == 1).then(|| (*file).clone());
    }
    // A title cut short, or without what surrounds it in the name.
    let mut holding = files.iter().filter(|file| {
        stem(file).is_some_and(|stem| {
            clues
                .iter()
                .any(|clue| clue.chars().count() > 3 && stem.contains(clue.as_str()))
        })
    });
    let first = holding.next()?;
    holding.next().is_none().then(|| (*first).clone())
}

fn kind_of(path: &Path) -> Option<MediaKind> {
    media_kind(&path.file_name()?.to_string_lossy())
}

/// "C:\…", "\\server\…" or "/…", as a player set to show whole paths does.
fn is_full_path(title: &str) -> bool {
    let bytes = title.as_bytes();
    title.starts_with(r"\\")
        || title.starts_with('/')
        || bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes.get(1) == Some(&b':')
            && matches!(bytes.get(2), Some(b'\\' | b'/'))
}

/// Takes the player's name off the end of a title.
fn without_player<'a>(title: &'a str, player: &str) -> &'a str {
    title
        .strip_suffix(player)
        .and_then(|rest| rest.trim_end().strip_suffix(['-', '–', '—']))
        .map_or(title, str::trim_end)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::platform::players::control::Abilities;
    use crate::platform::players::list::players;

    fn seen(player: &str, title: &str, files: &[&str]) -> Seen {
        Seen {
            name: player.to_owned(),
            known: players().iter().find(|known| known.name == player),
            process: Some(7),
            titles: vec![title.to_owned()],
            files: files.iter().map(PathBuf::from).collect(),
            ..Seen::default()
        }
    }

    fn reading(path: Option<&str>, title: Option<&str>) -> Reading {
        Reading {
            path: path.map(PathBuf::from),
            streamed: None,
            web: None,
            title: title.map(str::to_owned),
            state: Some(MediaState::Paused),
            position: Some(Duration::from_secs(60)),
            duration: Some(Duration::from_secs(1440)),
            language: None,
            can: Abilities {
                pause: true,
                resume: true,
                ..Abilities::default()
            },
        }
    }

    fn path(video: &OpenVideo) -> Option<&str> {
        video.path.as_deref().and_then(Path::to_str)
    }

    #[test]
    fn the_open_file_and_the_window_title_make_a_video() {
        let video = seen(
            "MPC-HC",
            "Show - 05.mkv",
            &["/a/Show - 05.mkv", "/a/Show - 05.ass"],
        )
        .describe(Own::Off(Channel::Mpc))
        .expect("a video");
        assert_eq!(path(&video), Some("/a/Show - 05.mkv"));
        assert_eq!(video.title.as_deref(), Some("Show - 05.mkv"));
        assert_eq!(video.state, PlayerState::Unknown);
        assert_eq!(
            (video.control, video.offers),
            (None, Some(Channel::Mpc)),
            "it can be turned on"
        );
    }

    #[test]
    fn a_player_with_no_video_is_left_out() {
        assert!(
            seen("MPC-HC", "MPC-HC", &[]).describe(Own::None).is_none(),
            "nothing open"
        );
        assert!(
            seen("GOM Player", "GOM Player", &[])
                .describe(Own::None)
                .is_none(),
            "a title that is only its name"
        );
        assert!(
            seen("Winamp", "4. Some Band - Song - Winamp", &["/a/song.mp3"])
                .describe(Own::None)
                .is_none(),
            "music"
        );
        assert!(
            seen("mpv", "song.flac - mpv", &[])
                .describe(Own::None)
                .is_none(),
            "music by its title"
        );
        assert!(
            seen("mpv", "Show - 05.mkv - mpv", &["/a/Show - 05.mkv"])
                .describe(Own::Idle)
                .is_none(),
            "the player says nothing plays"
        );
    }

    #[test]
    fn the_title_tells_which_of_two_open_files_plays() {
        let files = ["/a/Show - 1.mkv", "/a/Show - 12.mkv"];
        let playing = |title: &str| {
            seen("mpv", title, &files)
                .describe(Own::None)
                .expect("a video")
        };
        assert_eq!(
            path(&playing("Show - 12.mkv - mpv")),
            Some("/a/Show - 12.mkv")
        );
        assert_eq!(
            path(&playing("Show - 1.mkv - mpv")),
            Some("/a/Show - 1.mkv")
        );
        // The title of the file's metadata: neither file is chosen, the title is kept.
        let other = playing("The Name - mpv");
        assert_eq!(path(&other), None);
        assert_eq!(other.title.as_deref(), Some("The Name"));
        // The same name twice says nothing either.
        let twins = seen("mpv", "05.mkv - mpv", &["/a/05.mkv", "/b/05.mkv"]);
        assert_eq!(path(&twins.describe(Own::None).expect("a video")), None);
    }

    #[test]
    fn a_full_path_in_the_title_is_the_file() {
        let video = seen("MPC-BE", r"D:\Show\05.mkv - MPC-BE x64", &[])
            .describe(Own::None)
            .expect("a video");
        assert_eq!(path(&video), Some(r"D:\Show\05.mkv"));
    }

    #[test]
    fn the_players_own_word_wins_over_the_systems() {
        let mut player = seen("mpv", "Show - 05.mkv - mpv", &["/a/Show - 06.mkv"]);
        let mut session = reading(None, Some("Other"));
        session.state = Some(MediaState::Playing);
        player.session = Some((Address::Kodi, session));
        let own = reading(Some("/a/Show - 05.mkv"), Some("Show - 05"));
        let video = player
            .describe(Own::On(Address::Mpv("pipe".into()), own))
            .expect("a video");
        assert_eq!(path(&video), Some("/a/Show - 05.mkv"));
        assert_eq!(video.state, PlayerState::Paused);
        assert_eq!(video.position, Some(Duration::from_secs(60)));
        let control = video.control.expect("controlled");
        assert_eq!(control.channel, Channel::Mpv);
        assert!(control.can.pause && !control.can.seek);
        assert_eq!(video.offers, None);
    }

    #[test]
    fn a_session_is_used_while_the_players_own_way_is_off() {
        let mut player = seen("mpv", "Show - 05.mkv - mpv", &["/a/Show - 05.mkv"]);
        player.session = Some((Address::Kodi, reading(None, Some("Show - 05"))));
        let video = player.describe(Own::Off(Channel::Mpv)).expect("a video");
        assert_eq!(video.state, PlayerState::Paused);
        assert_eq!(video.control.map(|c| c.channel), Some(Channel::Kodi));
        assert_eq!(video.offers, Some(Channel::Mpv));
    }
}
