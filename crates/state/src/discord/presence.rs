//! What the Discord status says of a viewing: plain data, with every rule about what may leave
//! this computer in one place. A status holds the anime's title, its season and episode, a public
//! poster, the times, the public pages of the anime and that of Teto, and has no field for anything else.

use std::time::{Duration, Instant};

use i18n::t;

use crate::detection::{Site, ids_page};
use crate::sources::{PlayState, Seen};

/// Teto's own application on Discord, whose name everyone's status goes under. An id is public: it
/// opens neither the application nor an account. Its secret and its tokens never come here.
const TETO: &str = "1586487049391837418";
/// How many digits the id Discord gives an application has.
const ID_DIGITS: std::ops::RangeInclusive<usize> = 17..=20;
/// The longest line, picture address and button label Discord takes, in UTF-16 units.
const TEXT_UNITS: usize = 128;
const IMAGE_UNITS: usize = 300;
const LABEL_UNITS: usize = 32;
/// How many buttons Discord draws under a status.
const BUTTONS: usize = 2;
/// How far the start measured from the progress may stray before the status is given another one.
/// Jellyfin tells the progress every ten seconds or so, whenever it is asked.
const DRIFT: u64 = 15;
/// How long a paused episode stays on the profile when the user did not ask to keep it there.
const PAUSE_SHOWN: Duration = Duration::from_secs(3 * 60);

/// The id of an application on Discord, which names the status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationId(String);

/// Why a text is no application id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdProblem {
    /// Something else than digits is in it.
    NotDigits,
    /// It has too few or too many digits.
    Length,
}

impl ApplicationId {
    /// Teto's own.
    pub fn teto() -> Self {
        Self(TETO.to_owned())
    }

    /// Reads what the user pasted, spaces around it aside.
    pub fn read(text: &str) -> Result<Self, IdProblem> {
        let text = text.trim();
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(IdProblem::NotDigits);
        }
        match ID_DIGITS.contains(&text.len()) {
            true => Ok(Self(text.to_owned())),
            false => Err(IdProblem::Length),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The status as Discord shows it and as the settings draw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presence {
    /// The title of the anime.
    pub title: String,
    /// Its season and episode, nothing for a film, and that it is paused when it is.
    pub place: Option<String>,
    /// The public address of its poster.
    pub poster: Option<String>,
    /// When the episode started and when it ends, in seconds since 1970, while it plays and its
    /// source tells how far it is.
    pub times: Option<(i64, i64)>,
    pub buttons: Vec<PresenceButton>,
    /// Whether Teto's icon stands on the corner of the poster and opens Teto's page.
    pub signed: bool,
}

/// A link under the status. Discord shows it to other people only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresenceButton {
    pub label: String,
    pub url: String,
}

/// The links the user wants on the status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Buttons {
    pub mal: bool,
    pub anilist: bool,
    pub teto: bool,
}

/// Keeps the start of the episode still from one reading of its progress to the next, so the
/// status is not sent again for a second more or less.
#[derive(Default)]
pub(super) struct Clock {
    episode: Option<(String, u32, u32)>,
    start: i64,
}

impl Clock {
    fn start(&mut self, seen: &Seen, measured: i64) -> i64 {
        let now = &seen.now;
        let episode = Some((now.series.clone(), now.season, now.episode));
        if self.episode != episode || self.start.abs_diff(measured) > DRIFT {
            self.episode = episode;
            self.start = measured;
        }
        self.start
    }
}

/// Since when the episode has been paused.
#[derive(Default)]
pub(super) struct Pause {
    since: Option<((String, u32, u32), Instant)>,
}

impl Pause {
    /// How much longer the paused episode is shown at `at`: nothing left once it was long enough,
    /// `None` while it plays or nothing is watched.
    pub(super) fn left(&mut self, seen: Option<&Seen>, at: Instant) -> Option<Duration> {
        let Some(seen) = seen.filter(|seen| is_paused(seen)) else {
            self.since = None;
            return None;
        };
        let now = &seen.now;
        let episode = (now.series.clone(), now.season, now.episode);
        let since = match &self.since {
            Some((paused, since)) if *paused == episode => *since,
            _ => {
                self.since = Some((episode, at));
                at
            }
        };
        Some(PAUSE_SHOWN.saturating_sub(at.duration_since(since)))
    }
}

impl Presence {
    /// The status of `seen` at `at`, in seconds since 1970. `listed` is the poster the user's own
    /// list has of the anime, and `server` the address of their Jellyfin, which no picture may
    /// come from. `None` unless the anime was recognized: what a source read may be anything the user
    /// plays, or the name of a file.
    pub(super) fn of(
        seen: &Seen,
        listed: Option<&str>,
        server: &str,
        buttons: Buttons,
        clock: &mut Clock,
        at: i64,
    ) -> Option<Self> {
        let now = &seen.now;
        let ids = now.ids();
        let title = now.resolved_title.as_deref().filter(|_| !ids.is_empty())?;
        let poster = now.poster_url.as_deref().or(listed);
        let page = |wanted: bool, site: Site| wanted.then(|| ids_page(&ids, site)).flatten();

        Some(Self {
            title: fit(title, TEXT_UNITS)?,
            place: standing(
                (!now.is_movie).then(|| place(now.season, now.episode)),
                is_paused(seen),
            ),
            poster: poster.and_then(|poster| picture(poster, server)),
            times: (!is_paused(seen))
                .then(|| now.progress.zip(now.duration_secs))
                .flatten()
                .filter(|(_, length)| *length >= 1.)
                .map(|(progress, length)| {
                    let seen_for = (progress.clamp(0., 1.) * length) as i64;
                    let start = clock.start(seen, at - seen_for);
                    (start, start + length as i64)
                }),
            buttons: links(
                page(buttons.mal, Site::Mal),
                page(buttons.anilist, Site::AniList),
                buttons.teto,
            ),
            signed: buttons.teto,
        })
    }

    /// A status of no anime in particular, to draw while nothing is watched.
    pub(super) fn sample(buttons: Buttons, at: i64) -> Self {
        const LENGTH: i64 = 24 * 60;
        let start = at - LENGTH / 3;
        let page = |wanted: bool| wanted.then(String::new);
        Self {
            title: t!("settings-preview-title").to_string(),
            place: Some(place(1, 1)),
            poster: None,
            times: Some((start, start + LENGTH)),
            buttons: links(page(buttons.mal), page(buttons.anilist), buttons.teto),
            signed: buttons.teto,
        }
    }
}

/// Whether the episode stands still. A tracking site's page that makes no sound counts as paused.
pub(super) fn is_paused(seen: &Seen) -> bool {
    seen.now.paused || matches!(seen.state, PlayState::Paused | PlayState::Silent)
}

fn place(season: u32, episode: u32) -> String {
    t!(
        "discord-episode",
        season = season.to_string(),
        episode = episode.to_string()
    )
    .to_string()
}

/// The line under the title: the episode's `place`, and that it is paused.
fn standing(place: Option<String>, paused: bool) -> Option<String> {
    let paused = paused.then(|| t!("discord-paused").to_string());
    match (place, paused) {
        (Some(place), Some(paused)) => Some(format!("{place} · {paused}")),
        (place, paused) => place.or(paused),
    }
}

/// The pages of the anime, then Teto's own in the room they leave.
fn links(mal: Option<String>, anilist: Option<String>, teto: bool) -> Vec<PresenceButton> {
    [
        (mal, t!("discord-button-mal")),
        (anilist, t!("discord-button-anilist")),
        (
            teto.then(|| crate::REPOSITORY.to_owned()),
            t!("discord-button-teto"),
        ),
    ]
    .into_iter()
    .filter_map(|(url, label)| {
        Some(PresenceButton {
            label: fit(&label, LABEL_UNITS)?,
            url: url?,
        })
    })
    .take(BUTTONS)
    .collect()
}

/// The address of a poster, when Discord can show it and it says nothing of the user: `https`, on
/// a host with a public name that is not their Jellyfin server, with neither a password nor a
/// query. Nothing is uploaded, so any other poster is left out.
fn picture(url: &str, server: &str) -> Option<String> {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let host = host(url.strip_prefix("https://")?)?;
    let named = host
        .rsplit_once('.')
        .is_some_and(|(_, last)| last.len() > 1 && last.bytes().all(|b| b.is_ascii_alphabetic()));
    let hidden = ["local", "lan", "home", "internal", "localhost"];
    let public = named
        && !hidden
            .iter()
            .any(|last| host.ends_with(&format!(".{last}")));
    let own = server
        .split_once("://")
        .map_or(server, |(_, rest)| rest)
        .to_ascii_lowercase();
    let own = self::host(&own).is_some_and(|own| own == host);
    (public && !own && url.encode_utf16().count() <= IMAGE_UNITS).then(|| url.to_owned())
}

/// The host at the start of an address without its scheme, or `None` when it holds a user name.
fn host(address: &str) -> Option<String> {
    let place = address.split('/').next().unwrap_or_default();
    let host = place.split(':').next().unwrap_or_default();
    (!place.contains('@') && !host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Cuts a text to what Discord takes, or drops one with nothing in it. Discord wants two
/// characters at least, so a lone one goes with a space that draws as nothing.
fn fit(text: &str, limit: usize) -> Option<String> {
    let mut units = 0;
    let mut fitted: String = text
        .trim()
        .chars()
        .take_while(|character| {
            units += character.len_utf16();
            units <= limit
        })
        .collect();
    fitted.truncate(fitted.trim_end().len());
    match fitted.chars().count() {
        0 => None,
        1 => {
            fitted.push('\u{a0}');
            Some(fitted)
        }
        _ => Some(fitted),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::sources::{DetectionSource, Reading};
    use crate::teto::TetoNow;
    use teto_core::data::detection_cases::DetectionCases;
    use teto_core::domain::site::SiteId;

    pub(in crate::discord) const BOTH: Buttons = Buttons {
        mal: true,
        anilist: true,
        teto: true,
    };

    /// A viewing full of what no one else may know.
    pub(in crate::discord) fn viewing() -> Seen {
        let reading = Reading {
            series: "A Read Title".to_owned(),
            episode_title: Some("Private Episode Title".to_owned()),
            season: Some(2),
            episode: 5,
            progress: Some(0.25),
            duration_secs: Some(1400.),
            user_name: "private-user".to_owned(),
            device_name: "private-device".to_owned(),
            ..Reading::default()
        };
        let now = crate::sources::resolve_reading(reading, None, None, &DetectionCases::default());
        let now = TetoNow {
            resolved_title: Some("A Known Title".to_owned()),
            mal_id: Some(11),
            anilist_id: Some(22),
            anidb_id: Some(33),
            poster_url: Some("https://cdn.example.org/poster.jpg".to_owned()),
            ..now
        };
        Seen::new(now, DetectionSource::Jellyfin, PlayState::Playing)
    }

    pub(in crate::discord) fn of(seen: &Seen) -> Option<Presence> {
        Presence::of(seen, None, "", BOTH, &mut Clock::default(), 10_000)
    }

    #[test]
    fn an_application_id_is_17_to_20_digits() {
        assert_eq!(
            ApplicationId::read(ApplicationId::teto().as_str()),
            Ok(ApplicationId::teto())
        );
        assert!(ApplicationId::read(&"1".repeat(17)).is_ok());
        assert!(ApplicationId::read(&format!("  {}\n", "9".repeat(20))).is_ok());
        assert_eq!(ApplicationId::read(&"1".repeat(16)), Err(IdProblem::Length));
        assert_eq!(ApplicationId::read(&"1".repeat(21)), Err(IdProblem::Length));
        assert_eq!(ApplicationId::read(""), Err(IdProblem::Length));
        assert_eq!(
            ApplicationId::read("1234567890123456a"),
            Err(IdProblem::NotDigits)
        );
        assert_eq!(
            ApplicationId::read("١٢٣٤٥٦٧٨٩٠١٢٣٤٥٦٧"),
            Err(IdProblem::NotDigits)
        );
    }

    #[test]
    fn a_viewing_gives_its_title_place_poster_times_and_pages() {
        let presence = of(&viewing()).expect("a status");
        assert_eq!(presence.title, "A Known Title");
        assert_eq!(presence.place.as_deref(), Some("Season 2 · Episode 5"));
        assert_eq!(
            presence.poster.as_deref(),
            Some("https://cdn.example.org/poster.jpg")
        );
        assert_eq!(presence.times, Some((10_000 - 350, 10_000 - 350 + 1400)));
        let urls: Vec<_> = presence.buttons.iter().map(|b| b.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://myanimelist.net/anime/11",
                "https://anilist.co/anime/22"
            ]
        );
    }

    #[test]
    fn teto_has_a_button_only_in_the_room_the_anime_leaves() {
        let urls = |mal, anilist, teto| {
            let buttons = Buttons { mal, anilist, teto };
            Presence::of(&viewing(), None, "", buttons, &mut Clock::default(), 10_000)
                .expect("a status")
                .buttons
                .into_iter()
                .map(|button| button.url)
                .collect::<Vec<_>>()
        };
        let (mal, anilist) = (
            "https://myanimelist.net/anime/11",
            "https://anilist.co/anime/22",
        );
        assert_eq!(urls(true, true, true), [mal, anilist]);
        assert_eq!(urls(true, false, true), [mal, crate::REPOSITORY]);
        assert_eq!(urls(false, false, true), [crate::REPOSITORY]);
        assert_eq!(urls(false, true, false), [anilist]);
    }

    #[test]
    fn a_film_has_no_episode_and_a_paused_one_no_times() {
        let mut seen = viewing();
        seen.now.is_movie = true;
        assert_eq!(of(&seen).expect("a status").place, None);
        seen.now.paused = true;
        let presence = of(&seen).expect("a status");
        assert_eq!(presence.place, Some(t!("discord-paused").to_string()));
        assert_eq!(presence.times, None);
    }

    #[test]
    fn a_pause_runs_out_after_three_minutes_and_starts_again_with_the_next() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut pause = Pause::default();
        let mut seen = viewing();
        assert_eq!(pause.left(Some(&seen), start), None);

        seen.now.paused = true;
        assert_eq!(pause.left(Some(&seen), start), Some(PAUSE_SHOWN));
        let left = pause.left(Some(&seen), after(170));
        assert_eq!(left, Some(Duration::from_secs(10)));
        assert_eq!(pause.left(Some(&seen), after(200)), Some(Duration::ZERO));

        seen.now.episode += 1;
        assert_eq!(pause.left(Some(&seen), after(201)), Some(PAUSE_SHOWN));
        seen.now.paused = false;
        assert_eq!(pause.left(Some(&seen), after(202)), None);
        seen.now.paused = true;
        assert_eq!(pause.left(Some(&seen), after(203)), Some(PAUSE_SHOWN));
        assert_eq!(pause.left(None, after(204)), None);
    }

    #[test]
    fn a_viewing_nobody_recognized_gives_no_status_whatever_its_source() {
        let sources = [
            DetectionSource::Jellyfin,
            DetectionSource::Site {
                id: SiteId(1),
                name: "private-site".to_owned(),
            },
            DetectionSource::Player {
                name: "private-player".to_owned(),
            },
        ];
        for source in sources {
            let mut seen = viewing();
            seen.source = source;
            assert!(of(&seen).is_some());
            let mut untitled = seen.clone();
            untitled.now.resolved_title = None;
            assert_eq!(of(&untitled), None, "{:?}", untitled.source);
            seen.now.mal_id = None;
            seen.now.anilist_id = None;
            seen.now.anidb_id = None;
            assert_eq!(of(&seen), None, "{:?}", seen.source);
        }
    }

    #[test]
    fn a_poster_leaves_only_with_a_public_address() {
        let public = "https://cdn.example.org/a.jpg";
        assert_eq!(picture(public, "").as_deref(), Some(public));
        assert_eq!(
            picture("https://cdn.example.org/a.jpg?key=secret", "").as_deref(),
            Some(public)
        );
        for refused in [
            "http://cdn.example.org/a.jpg",
            "https://192.168.1.4/a.jpg",
            "https://[fe80::1]/a.jpg",
            "https://nas:8920/a.jpg",
            "https://nas.local/a.jpg",
            "https://me:pass@cdn.example.org/a.jpg",
            "file:///home/me/a.jpg",
            "",
        ] {
            assert_eq!(picture(refused, ""), None, "{refused}");
        }
        let server = "https://Media.Example.org:8920/jellyfin";
        assert_eq!(picture("https://media.example.org/a.jpg", server), None);
        assert_eq!(
            picture("https://media.example.org/a.jpg", "media.example.org"),
            None
        );
    }

    #[test]
    fn the_start_holds_still_until_the_user_moves_in_the_episode() {
        let seen = viewing();
        let mut clock = Clock::default();
        let mut start = |at: i64| {
            Presence::of(&seen, None, "", BOTH, &mut clock, at)
                .and_then(|presence| presence.times)
                .map(|(start, _)| start)
        };
        let first = start(10_000);
        assert_eq!(start(10_009), first);
        assert_ne!(start(10_100), first);
    }

    #[test]
    fn a_long_title_is_cut_and_a_lone_character_padded() {
        let long = "あ".repeat(200);
        assert_eq!(fit(&long, TEXT_UNITS).unwrap().chars().count(), TEXT_UNITS);
        assert_eq!(fit("K", TEXT_UNITS).as_deref(), Some("K\u{a0}"));
        assert_eq!(fit("  ", TEXT_UNITS), None);
    }
}
