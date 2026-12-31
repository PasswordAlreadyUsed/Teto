//! The media players Taiga knows, and how each is recognised.
//!
//! The list is `data/players.anisthesia`, copied unchanged from
//! [anisthesia](https://github.com/erengy/anisthesia) (Eren Okka, MIT; the file itself is in the
//! public domain), and this reader follows its `player.cpp`: tabs give the structure, and a line
//! starting with `^` is an ECMAScript regular expression that must match a whole name.

use std::sync::LazyLock;

use regex::Regex;

const DATA: &str = include_str!("data/players.anisthesia");

/// The players of the list, without the web browsers, which `platform::browsers` reads.
static PLAYERS: LazyLock<Vec<Player>> = LazyLock::new(|| {
    let players = parse(DATA).unwrap_or_else(|error| {
        log::error!("players: the list of players cannot be read ({error})");
        Vec::new()
    });
    players.into_iter().filter(|p| !p.browser).collect()
});

/// The players to look for.
pub(super) fn players() -> &'static [Player] {
    &PLAYERS
}

/// Where a player's current media can be found out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Strategy {
    WindowTitle,
    OpenFiles,
    UiAutomation,
}

/// A name to compare with a window class or an executable.
#[derive(Debug, Clone)]
enum Name {
    /// The whole name, whatever the case of its ASCII letters.
    Exact(String),
    /// A pattern for the whole name, and its text, which also matches as it is written.
    Pattern(Regex, String),
}

/// One player of the list.
#[derive(Debug, Clone)]
pub(super) struct Player {
    pub name: String,
    windows: Vec<Name>,
    executables: Vec<Name>,
    strategies: Vec<Strategy>,
    /// What to keep of the title of its windows.
    title: Option<Regex>,
    browser: bool,
}

/// What the title of a window says of the media.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WindowTitle {
    /// The player's own format, with the media's name.
    Media(String),
    /// A title the player shows with no media open, or one of its other windows.
    Empty,
    /// Another format, as when the user chose their own.
    Unknown(String),
}

/// Why a list was refused, and at which line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ListError {
    line: usize,
    reason: &'static str,
}

impl std::fmt::Display for ListError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.reason)
    }
}

impl Player {
    /// Whether a window belongs to this player: its class and its program both have to match.
    /// `executable` has no extension. Linux has neither these classes nor a use for them.
    #[cfg(any(windows, test))]
    pub(super) fn owns(&self, class: &str, executable: &str) -> bool {
        self.windows.iter().any(|name| name.is(class)) && self.runs(executable)
    }

    /// Whether an executable, without its extension, is this player's.
    pub(super) fn runs(&self, executable: &str) -> bool {
        self.executables.iter().any(|name| name.is(executable))
    }

    pub(super) fn uses(&self, strategy: Strategy) -> bool {
        self.strategies.contains(&strategy)
    }

    /// Reads the title of one of its windows: the first group that is not empty names the media.
    pub(super) fn media_title(&self, title: &str) -> WindowTitle {
        let Some(found) = self.title.as_ref().and_then(|t| t.captures(title)) else {
            return WindowTitle::Unknown(title.to_owned());
        };
        found
            .iter()
            .skip(1)
            .flatten()
            .find(|group| !group.is_empty())
            .map_or(WindowTitle::Empty, |group| {
                WindowTitle::Media(group.as_str().to_owned())
            })
    }
}

impl Name {
    fn read(text: &str) -> Option<Self> {
        match text.starts_with('^') {
            true => Some(Self::Pattern(whole(text)?, text.to_owned())),
            false => Some(Self::Exact(text.to_owned())),
        }
    }

    fn is(&self, name: &str) -> bool {
        match self {
            Self::Exact(text) => text.eq_ignore_ascii_case(name),
            Self::Pattern(pattern, text) => {
                pattern.is_match(name) || text.eq_ignore_ascii_case(name)
            }
        }
    }
}

/// What the next line has to be.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Expect {
    Player,
    Section,
    Window,
    Executable,
    Strategy,
    Type,
    Title,
}

impl Expect {
    fn indentation(self) -> usize {
        match self {
            Self::Player => 0,
            Self::Section => 1,
            Self::Window | Self::Executable | Self::Strategy | Self::Type => 2,
            Self::Title => 3,
        }
    }
}

/// Reads a whole list. One line out of place refuses it all, as in anisthesia.
pub(super) fn parse(data: &str) -> Result<Vec<Player>, ListError> {
    let mut players: Vec<Player> = Vec::new();
    let mut expect = Expect::Player;
    for (at, line) in data.split('\n').enumerate() {
        let refuse = |reason| ListError {
            line: at + 1,
            reason,
        };
        let line = line.trim_end_matches('\r');
        let text = line.trim_start_matches('\t');
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let indentation = line.len() - text.len();
        if indentation > expect.indentation() {
            return Err(refuse("too much indentation"));
        }
        if indentation < expect.indentation() {
            let done = players.last().is_some_and(|player| match expect {
                Expect::Window => !player.windows.is_empty(),
                Expect::Executable => !player.executables.is_empty(),
                Expect::Strategy => !player.strategies.is_empty(),
                Expect::Title => false,
                Expect::Player | Expect::Section | Expect::Type => true,
            });
            if !done {
                return Err(refuse("a section is empty"));
            }
            expect = match indentation {
                0 => Expect::Player,
                _ => Expect::Section,
            };
        }
        if expect == Expect::Player {
            players.push(Player {
                name: text.to_owned(),
                windows: Vec::new(),
                executables: Vec::new(),
                strategies: Vec::new(),
                title: None,
                browser: false,
            });
            expect = Expect::Section;
            continue;
        }
        let Some(player) = players.last_mut() else {
            return Err(refuse("a player's name is expected"));
        };
        let bad_pattern = || refuse("a pattern cannot be read");
        match expect {
            Expect::Player => {}
            Expect::Section => {
                expect = match text.trim_end_matches(':') {
                    "windows" => Expect::Window,
                    "executables" => Expect::Executable,
                    "strategies" => Expect::Strategy,
                    "type" => Expect::Type,
                    _ => return Err(refuse("unknown section")),
                };
            }
            Expect::Window => player
                .windows
                .push(Name::read(text).ok_or_else(bad_pattern)?),
            Expect::Executable => player
                .executables
                .push(Name::read(text).ok_or_else(bad_pattern)?),
            Expect::Strategy => {
                let strategy = match text.trim_end_matches(':') {
                    "window_title" => Strategy::WindowTitle,
                    "open_files" => Strategy::OpenFiles,
                    "ui_automation" => Strategy::UiAutomation,
                    _ => return Err(refuse("unknown strategy")),
                };
                player.strategies.push(strategy);
                if strategy == Strategy::WindowTitle {
                    expect = Expect::Title;
                }
            }
            Expect::Type => match text {
                "default" => player.browser = false,
                "web_browser" => player.browser = true,
                _ => return Err(refuse("unknown type")),
            },
            Expect::Title => {
                player.title = Some(whole(text).ok_or_else(bad_pattern)?);
                expect = Expect::Strategy;
            }
        }
    }
    match players.is_empty() {
        true => Err(ListError {
            line: 0,
            reason: "no player",
        }),
        false => Ok(players),
    }
}

/// A pattern that has to match a whole text, as `std::regex_match` does. The leading `^` belongs
/// to the first alternative only, so the pattern is wrapped rather than given an ending.
fn whole(pattern: &str) -> Option<Regex> {
    Regex::new(&format!(r"\A(?:{pattern})\z")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEDIA: &str = "Some Show - 05.mkv";

    fn player(name: &str) -> &'static Player {
        players()
            .iter()
            .find(|player| player.name == name)
            .unwrap_or_else(|| panic!("{name} is in the list"))
    }

    fn media(text: &str) -> WindowTitle {
        WindowTitle::Media(text.to_owned())
    }

    #[test]
    fn the_whole_list_is_read_and_browsers_are_left_out() {
        let all = parse(DATA).expect("the list");
        assert_eq!(all.iter().filter(|player| player.browser).count(), 8);
        assert_eq!(players().len(), all.len() - 8);
        assert_eq!(players().len(), 35);
        for player in &all {
            assert!(!player.windows.is_empty(), "{}", player.name);
            assert!(!player.executables.is_empty(), "{}", player.name);
            assert!(!player.strategies.is_empty(), "{}", player.name);
            assert_eq!(
                player.uses(Strategy::WindowTitle),
                player.title.is_some(),
                "{}",
                player.name
            );
        }
        assert!(
            !players()
                .iter()
                .any(|player| player.uses(Strategy::UiAutomation))
        );
    }

    /// One window of every player, so that each pattern of the file is run and not only compiled.
    #[test]
    fn every_player_is_known_by_its_class_and_its_program() {
        for (name, class, executable) in [
            ("5KPlayer", "Qt5QWindowIcon", "5kplayer"),
            ("Ace Player HD", "QWidget", "ace_player"),
            ("ALLPlayer", "TApplication", "ALLPlayer"),
            ("Baka MPlayer", "Qt5QWindowIcon", "Baka MPlayer"),
            ("BESTplayer", "TBESTplayerApp.UnicodeClass", "BESTplayer"),
            ("bomi", "Qt5QWindowGLOwnDCIcon", "bomi"),
            ("BS.Player", "BSPlayer", "bsplayer"),
            ("DivX Player", "QWidget", "DivX Plus Player"),
            ("GOM Player", "GomPlayerPlus64_2.x", "GOM64"),
            ("Haruna", "Qt683QWindowOwnDCIcon", "haruna"),
            ("Haruna", "Qt5QWindowIcon", "haruna"),
            (
                "Kantaris",
                "WindowsForms10.Window.20008.app.0.378734a",
                "KantarisMain",
            ),
            ("KMPlayer", "KMPlayer 64X", "KMPlayer64"),
            ("Kodi", "Kodi", "kodi"),
            ("Light Alloy", "TApplication", "LA"),
            ("Media Player Classic", "MediaPlayerClassicW", "mplayerc64"),
            (
                "Media Player Classic Qute Theater",
                "Qt6QWindowIcon",
                "mpc-qt",
            ),
            ("Memento", "Qt652QWindowIcon", "memento"),
            ("Miro", "gdkWindowToplevel", "Miro"),
            ("MPC-BE", "MPC-BE", "mpc-be64"),
            ("MPC-HC", "MediaPlayerClassicW", "mpc-hc64"),
            ("MPC-HC", "MediaPlayerClassicW", "mpc-hc64_nvo"),
            ("MPC-HC", "MediaPlayerClassicW", "shoukaku"),
            ("MPCSTAR", "wxWindow@00AB", "mpcstar"),
            (
                "MPDN",
                "WindowsForms10.Window.8.app.0.2bf8098_r6",
                "MediaPlayerDotNet",
            ),
            ("mpv", "mpv", "mpv"),
            (
                "mpv.net",
                "WindowsForms10.Window.8.app.0.2bf8098_r6",
                "mpvnet",
            ),
            ("MV2Player", "TApplication", "Mv2PlayerPlus"),
            ("PotPlayer", "PotPlayer64", "PotPlayerMini64"),
            ("SMPlayer", "Qt5152QWindowIcon", "smplayer"),
            ("Splash", "DX_DISPLAY0", "SplashLite"),
            ("SPlayer", "MediaPlayerClassicW", "splayer"),
            ("UMPlayer", "QWidget", "umplayer"),
            ("VLC media player", "Qt5151QWindowIcon", "vlc"),
            ("VLC media player", "SkinWindowClass", "vlc"),
            ("WebTorrent Desktop", "Chrome_WidgetWin_1", "WebTorrent"),
            ("Winamp", "Winamp v1.x", "winamp"),
            ("Windows Media Player", "WMP Skin Host", "wmplayer"),
            ("Zoom Player", "TApplication", "zplayer"),
        ] {
            let owners: Vec<&str> = players()
                .iter()
                .filter(|player| player.owns(class, executable))
                .map(|player| player.name.as_str())
                .collect();
            assert_eq!(owners, [name], "{class} of {executable}");
        }
    }

    #[test]
    fn a_class_or_a_program_alone_is_not_a_player() {
        assert!(!player("mpv").owns("mpv", "notepad"));
        assert!(!player("mpv").owns("Notepad", "mpv"));
        // The patterns match whole names, not a part of one.
        assert!(!player("Haruna").owns("Qt5QWindowIconExtra", "haruna"));
        assert!(!player("MPC-HC").runs("not-mpc-hc64"));
        assert!(!player("MPC-HC").runs("mpc-be64"));
    }

    /// The titles of every player whose windows are read.
    #[test]
    fn every_title_format_gives_the_media() {
        for (name, title) in [
            ("Ace Player HD", "{} - Ace Player HD 3.1"),
            ("Baka MPlayer", "{}"),
            ("BESTplayer", "{} - BESTplayer 2.106"),
            ("bomi", "{} - bomi"),
            ("GOM Player", "{}[Subtitle] - GOM Player Plus"),
            ("Haruna", "{} - Haruna"),
            ("Kantaris", "{} 00:01:02 - 00:23:40"),
            ("KMPlayer", "[3/12] {} - The KMPlayer"),
            ("KMPlayer", "{} - KMPlayer"),
            ("Light Alloy", "{} - Light Alloy 4.10"),
            ("Media Player Classic", "{} - Media Player Classic"),
            (
                "Media Player Classic Qute Theater",
                "Media Player Classic Qute Theater - {}",
            ),
            ("Memento", "{} - Memento"),
            ("MPC-BE", "{} - MPC-BE x64 1.8.0"),
            ("MPC-HC", "{}"),
            ("MPCSTAR", "{} - MPCSTAR 6"),
            ("MPDN", "{} - MPDN (64-bit Edition)"),
            ("mpv", "{} - mpv"),
            ("mpv", "mpv - {}"),
            ("mpv.net", "{} - mpv.net 7.1.1"),
            ("MV2Player", "{}"),
            ("PotPlayer", "{} - PotPlayer"),
            ("SMPlayer", "{} - SMPlayer"),
            ("SPlayer", "[GPU Accel+EVR] {} - SPlayer"),
            ("UMPlayer", "{} - UMPlayer"),
            ("VLC media player", "{} - VLC media player"),
            ("WebTorrent Desktop", "{}"),
            ("Winamp", "4. {} - Winamp [Paused]"),
            ("Zoom Player", "{} - Zoom Player MAX"),
        ] {
            assert_eq!(
                player(name).media_title(&title.replace("{}", MEDIA)),
                media(MEDIA),
                "{name}: {title}"
            );
        }
    }

    #[test]
    fn a_player_with_nothing_open_has_no_media() {
        for (name, title) in [
            ("Ace Player HD", "Ace Player HD 3.1"),
            ("Baka MPlayer", "Baka MPlayer"),
            ("BESTplayer", "BESTplayer 2.106"),
            ("bomi", "bomi"),
            ("GOM Player", "GOM Player Plus"),
            ("Haruna", "Haruna"),
            ("Kantaris", "Kantaris 0.7"),
            ("KMPlayer", "The KMPlayer"),
            ("Light Alloy", "Light Alloy 4.10"),
            ("Media Player Classic", "Media Player Classic"),
            (
                "Media Player Classic Qute Theater",
                "Media Player Classic Qute Theater",
            ),
            ("Media Player Classic Qute Theater", "Options"),
            ("Memento", "Memento"),
            ("MPC-BE", "MPC-BE x64 1.8.0"),
            ("MPC-HC", "Media Player Classic Home Cinema"),
            ("MPC-HC", "MPC-HC"),
            ("MPCSTAR", "MPCSTAR 6"),
            ("MPDN", "MPDN - Media Player .NET (64-bit Edition)"),
            ("mpv", "No file - mpv"),
            ("mpv.net", "mpv.net 7.1.1"),
            ("MV2Player", "MV2 Player"),
            ("PotPlayer", "PotPlayer"),
            ("SMPlayer", "Preferences"),
            ("SPlayer", "SPlayer"),
            ("UMPlayer", "UMPlayer"),
            ("VLC media player", "VLC media player"),
            ("VLC media player", "Simple Preferences"),
            ("WebTorrent Desktop", "WebTorrent (BETA)"),
            ("WebTorrent Desktop", "Preferences"),
            ("Winamp", "Winamp 5.8 Build 3660"),
            ("Zoom Player", "Zoom Player"),
        ] {
            assert_eq!(
                player(name).media_title(title),
                WindowTitle::Empty,
                "{name}: {title}"
            );
        }
        // A title the user chose is kept whole, as anisthesia does.
        assert_eq!(
            player("mpv").media_title(MEDIA),
            WindowTitle::Unknown(MEDIA.to_owned())
        );
    }

    #[test]
    fn a_list_out_of_shape_is_refused() {
        let good = "One\n\twindows:\n\t\tA\n\texecutables:\n\t\ta\r\n\n\tstrategies:\n\t\t\
                    # why\n\t\twindow_title:\n\t\t\t^One|(.+)\n\t\topen_files\nTwo\n";
        let players = parse(good).expect("a list");
        assert_eq!(players.len(), 2);
        assert!(players[0].owns("a", "A"));
        assert_eq!(
            players[0].strategies,
            [Strategy::WindowTitle, Strategy::OpenFiles]
        );
        for (bad, line) in [
            ("", 0),
            ("One\n\t\tA\n", 2),
            ("One\n\tcolours:\n", 2),
            ("One\n\twindows:\n\texecutables:\n", 3),
            ("One\n\tstrategies:\n\t\twindow_title:\n\t\topen_files\n", 4),
            ("One\n\tstrategies:\n\t\tguess\n", 3),
            ("One\n\twindows:\n\t\t^(\n", 3),
            ("One\n\ttype:\n\t\tradio\n", 3),
        ] {
            assert_eq!(parse(bad).map(|_| ()).map_err(|e| e.line), Err(line));
        }
    }
}
