//! The media players of this computer, as `Teto` watches them: the loop that reads them, what the
//! user chose about them, and the offer to let mpv be controlled.
//!
//! What a player plays stays here: only the anime an episode was recognized as goes anywhere, as
//! for every other source.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::Context;
use teto_core::data::players::{VLC_PASSWORD_SECRET, save_players};
use teto_core::domain::site::SiteRule;
use teto_core::domain::spoken::Spoken;
use teto_core::platform::players::{
    Channel, ConfStatus, Connections, MpvConf, OpenVideo, Order, OrderError, PlayerScanner,
    PlayerState, SUPPORTED, ScanError, VlcAccess,
};

use crate::sources::{DetectionSource, PlayState, Seen, compiled, read_open};
use crate::teto::{ScanScope, SiteFailure, Snapshot, Teto};
use crate::{Outcome, Toasts};

/// How many scans in a row may fail before what they last saw is dropped.
const MISSES: u32 = 3;

/// What reads the players and gives them orders, both blocking.
pub(crate) trait Players: Send + Sync {
    fn scan(&self) -> Result<Vec<OpenVideo>, ScanError>;
    fn order(&self, video: &OpenVideo, order: Order) -> Result<(), OrderError>;
}

impl Players for PlayerScanner {
    fn scan(&self) -> Result<Vec<OpenVideo>, ScanError> {
        Self::scan(self)
    }

    fn order(&self, video: &OpenVideo, order: Order) -> Result<(), OrderError> {
        Self::order(self, video, order)
    }
}

/// A player that runs, for Settings to say how far the app can go with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningPlayer {
    pub name: String,
    /// Whether it can be paused, resumed and moved, which watching together needs.
    pub controlled: bool,
    /// The way of its own of being controlled that is still off.
    pub offers: Option<Channel>,
}

/// The line that lets the app control mpv, waiting for the user to accept or refuse it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MpvOffer {
    pub file: PathBuf,
    pub line: String,
    conf: MpvConf,
}

impl MpvOffer {
    /// What `conf` lacks, or `None` when there is nothing to add to it.
    fn of(conf: MpvConf) -> Option<Self> {
        match conf.status() {
            Ok(ConfStatus::Missing { file, line }) => Some(Self { file, line, conf }),
            _ => None,
        }
    }
}

impl Teto {
    /// Starts reading the players over, or stops when the user turned them off.
    pub(crate) fn restart_player_loop(&mut self, cx: &mut Context<Self>) {
        if !self.players.enabled || !SUPPORTED {
            self._players = None;
            self.player_scanner = None;
            self.running.clear();
            self.file(DetectionSource::is_player, Vec::new(), None);
            cx.notify();
            return;
        }
        let connections = self.connections_of_players();
        let scanner = Arc::new(PlayerScanner::new(connections));
        self.player_scanner = Some(scanner.clone());
        let scanner: Arc<dyn Players> = scanner;
        self._players = Some(cx.spawn(async move |this, cx| {
            let (mut misses, mut read_at) = (0, None);
            loop {
                let Ok((snapshot, rest)) = this.update(cx, |this, _| {
                    let rest = this.scan_values(ScanScope::Players).interval();
                    (this.snapshot(), rest)
                }) else {
                    return;
                };
                let (revision, scanner) = (snapshot.revision, scanner.clone());
                let read = cx
                    .background_executor()
                    .spawn(async move { read_players(&*scanner, &snapshot) })
                    .await;
                let applied = this.update(cx, |this, cx| {
                    if revision != this.revision {
                        return;
                    }
                    match read {
                        Ok(read) => {
                            misses = 0;
                            this.apply_players(read, read_at.replace(Instant::now()), cx);
                        }
                        Err(error) => {
                            misses += 1;
                            if misses == MISSES {
                                log::warn!("teto: the media players are not read ({error})");
                                this.running.clear();
                                this.file(DetectionSource::is_player, Vec::new(), None);
                                cx.notify();
                            }
                        }
                    }
                });
                if applied.is_err() {
                    return;
                }
                cx.background_executor().timer(rest).await;
            }
        }));
    }

    fn apply_players(&mut self, read: Read, since: Option<Instant>, cx: &mut Context<Self>) {
        // Nothing open twice in a row, which is most of the time, changes nothing.
        let idle = read.running.is_empty() && self.running.is_empty();
        self.running = read.running;
        self.file(DetectionSource::is_player, read.seen, since);
        if self.mpv_offer.is_none() && !self.players.mpv_declined && !self.mpv_answered {
            self.mpv_offer = read.offer;
        }
        if !idle {
            self.look_up_links(cx);
            cx.notify();
        }
    }

    /// The players that run now.
    pub fn running_players(&self) -> &[RunningPlayer] {
        &self.running
    }

    pub fn players_enabled(&self) -> bool {
        self.players.enabled
    }

    /// Turns the detection of the media players on or off.
    pub fn set_players_enabled(
        &mut self,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut players = self.players.clone();
        players.enabled = enabled;
        save_players(&self.paths, &players).map_err(|error| error.to_string())?;
        self.players = players;
        // A scan on its way is dropped.
        self.revision += 1;
        self.restart_player_loop(cx);
        Ok(())
    }

    /// Whether VLC needs its web interface to be controlled. A desktop that has media controls
    /// for every player needs nothing of it.
    pub const VLC_NEEDS_SETUP: bool = cfg!(windows);

    /// The port VLC's web interface is asked on, and whether its password is known.
    pub fn vlc_access(&self) -> (u16, bool) {
        let known = self.secret(VLC_PASSWORD_SECRET).is_some();
        (self.players.vlc_port, known)
    }

    /// Keeps the port and the password of VLC's web interface. Without a password the saved one
    /// stays, and an empty one forgets it.
    pub fn save_vlc(
        &mut self,
        port: u16,
        password: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut players = self.players.clone();
        players.vlc_port = port;
        save_players(&self.paths, &players).map_err(|error| error.to_string())?;
        self.players = players;
        if let Some(password) = password {
            self.store_secret(VLC_PASSWORD_SECRET, password)?;
        }
        if let Some(scanner) = &self.player_scanner {
            scanner.connect(self.connections_of_players());
        }
        cx.notify();
        Ok(())
    }

    /// The user's own rules for what mpv shows, none at first.
    pub fn mpv_rules(&self) -> &[SiteRule] {
        &self.players.mpv_rules
    }

    /// Keeps the rules for mpv, once every one of them can be used. A blank one is left out.
    pub fn save_mpv_rules(
        &mut self,
        mut rules: Vec<SiteRule>,
        cx: &mut Context<Self>,
    ) -> Result<(), SiteFailure> {
        rules.retain(|rule| !rule.pattern.trim().is_empty());
        if rules == self.players.mpv_rules {
            return Ok(());
        }
        let ready = compiled(&rules).map_err(SiteFailure::Draft)?;
        let mut players = self.players.clone();
        players.mpv_rules = rules;
        save_players(&self.paths, &players)
            .map_err(|error| SiteFailure::Storage(error.to_string()))?;
        self.players = players;
        self.mpv_rules = ready;
        // A scan on its way read with the rules of before.
        self.revision += 1;
        self.restart_player_loop(cx);
        cx.notify();
        Ok(())
    }

    fn connections_of_players(&self) -> Connections {
        let password = self.secret(VLC_PASSWORD_SECRET);
        Connections {
            vlc: password.map(|password| VlcAccess::new(self.players.vlc_port, password)),
            ..Connections::default()
        }
    }

    /// Reads the players for a session watched together. `None` while they are turned off.
    pub(crate) fn own_players(&self) -> Option<Arc<dyn Players>> {
        let scanner = self.player_scanner.clone()?;
        Some(scanner)
    }

    /// The line mpv needs, to be shown to the user. It is written only by [`Self::accept_mpv`].
    pub fn mpv_offer(&self) -> Option<&MpvOffer> {
        self.mpv_offer.as_ref()
    }

    /// Looks for what mpv lacks because the user asked, even one that said no before. The answer
    /// is an offer, or a message when there is nothing to add.
    pub fn look_for_mpv(&mut self, cx: &mut Context<Self>) {
        let conf = MpvConf::locate(None);
        match conf.as_ref().map(MpvConf::status) {
            Some(Ok(ConfStatus::Missing { .. })) => {
                self.mpv_offer = conf.and_then(MpvOffer::of);
            }
            Some(Ok(ConfStatus::On)) => Toasts::show(Outcome::Info, "toast-mpv-on", cx),
            Some(Ok(ConfStatus::Set { .. })) => Toasts::show(Outcome::Info, "toast-mpv-set", cx),
            Some(Err(_)) | None => Toasts::show(Outcome::Warning, "toast-mpv-failed", cx),
        }
        cx.notify();
    }

    /// Adds the offered line to mpv's configuration. Only a yes of the user leads here.
    pub fn accept_mpv(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self.mpv_offer.take() else {
            return;
        };
        self.mpv_answered = true;
        match offer.conf.add_line() {
            Ok(()) => Toasts::show(Outcome::Done, "toast-mpv-added", cx),
            Err(error) => {
                log::warn!("teto: cannot set mpv up ({error})");
                Toasts::show(Outcome::Failed, "toast-mpv-failed", cx);
            }
        }
        cx.notify();
    }

    /// Leaves mpv's configuration alone, and does not offer again on its own.
    pub fn refuse_mpv(&mut self, cx: &mut Context<Self>) {
        if self.mpv_offer.take().is_none() {
            return;
        }
        self.players.mpv_declined = true;
        if let Err(error) = save_players(&self.paths, &self.players) {
            log::warn!("teto: cannot save the player settings ({error})");
        }
        cx.notify();
    }
}

/// What one scan of the players gave.
struct Read {
    seen: Vec<Seen>,
    running: Vec<RunningPlayer>,
    offer: Option<MpvOffer>,
}

/// Reads the players once and resolves what they play. Blocking.
fn read_players(players: &dyn Players, snapshot: &Snapshot) -> Result<Read, ScanError> {
    let videos = players.scan()?;
    let running = videos
        .iter()
        .map(|video| RunningPlayer {
            name: video.player.clone(),
            controlled: controllable(video),
            offers: video.offers,
        })
        .collect();
    let offer = videos
        .iter()
        .filter(|video| video.offers == Some(Channel::Mpv))
        .find_map(|video| MpvOffer::of(video.mpv_conf()?));
    let seen = videos.iter().filter_map(|video| {
        let state = play_state(video);
        let share = video
            .position
            .zip(video.duration)
            .filter(|(_, duration)| !duration.is_zero())
            .map(|(position, duration)| position.as_secs_f64() / duration.as_secs_f64());
        let reading = crate::sources::Reading {
            progress: share.map(|share| share.clamp(0., 1.)),
            duration_secs: video.duration.map(|duration| duration.as_secs_f64()),
            paused: state == PlayState::Paused,
            device_name: video.player.clone(),
            ..read_open(video, &snapshot.mpv_rules)?
        };
        // What plays is surer than what a name says.
        let spoken = video.language.map(Spoken::In).or(reading.spoken);
        let place = reading.place.clone();
        let (odb, relations) = (&snapshot.odb, &snapshot.relations);
        let now = snapshot
            .known
            .recognize(reading, odb, relations, &snapshot.cases);
        // A file with an episode may be an anime nobody knows, which the user can name. A film
        // that is not one is simply a film.
        let known = !now.ids().is_empty();
        let source = DetectionSource::Player {
            name: video.player.clone(),
        };
        (known || !now.is_movie).then(|| Seen::new(now, source, state).spoken(spoken).placed(place))
    });
    Ok(Read {
        seen: seen.collect(),
        running,
        offer,
    })
}

/// Whether a player plays, by what it says, else by what is heard of it.
fn play_state(video: &OpenVideo) -> PlayState {
    match (video.state, video.audible) {
        (PlayerState::Playing, _) | (PlayerState::Unknown, Some(true)) => PlayState::Playing,
        (PlayerState::Paused, _) => PlayState::Paused,
        (PlayerState::Unknown, Some(false)) => PlayState::Silent,
        (PlayerState::Unknown, None) => PlayState::Unknown,
    }
}

/// Whether a player can be kept in step with others: it says where it is, and it can be paused,
/// resumed and moved.
pub(crate) fn controllable(video: &OpenVideo) -> bool {
    place_in(video).is_some()
        && video
            .control
            .is_some_and(|control| control.can.pause && control.can.resume && control.can.seek)
}

/// Where a player is in its video and whether it is paused, when it tells both.
pub(crate) fn place_in(video: &OpenVideo) -> Option<(Duration, bool)> {
    let paused = match video.state {
        PlayerState::Playing => false,
        PlayerState::Paused => true,
        PlayerState::Unknown => return None,
    };
    Some((video.position?, paused))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use teto_core::domain::odb::{OdbEntry, OfflineDb};
    use teto_core::domain::relations::RelationsDb;
    use teto_core::domain::site::{RuleTarget, SiteError};

    use super::*;

    struct Desk(Mutex<Vec<OpenVideo>>);

    impl Players for Desk {
        fn scan(&self) -> Result<Vec<OpenVideo>, ScanError> {
            Ok(self.0.lock().expect("the videos").clone())
        }

        fn order(&self, _: &OpenVideo, _: Order) -> Result<(), OrderError> {
            panic!("detection only reads")
        }
    }

    fn entry(id: u32, title: &str, kind: &str, year: i32) -> OdbEntry {
        OdbEntry {
            mal_id: Some(id),
            anilist_id: None,
            anidb_id: None,
            title: title.to_owned(),
            synonyms: Vec::new(),
            kind: kind.to_owned(),
            episodes: Some(12),
            year: Some(year),
            season: None,
            related: Vec::new(),
        }
    }

    #[test]
    fn the_users_own_rules_read_mpv_before_the_usual_names() {
        let database = vec![entry(1, "Some Quiet Village Show", "TV", 2020)];
        let mut snapshot = Snapshot::of(OfflineDb::from_entries(database), RelationsDb::parse(""));
        let read = |snapshot: &Snapshot, player: &str, file: &str| {
            let (at, long) = (Duration::from_secs(300), Duration::from_secs(1200));
            let mut video = OpenVideo::stand_in(player, file, at, long);
            video.control = None;
            let desk = Desk(Mutex::new(vec![video]));
            let read = read_players(&desk, snapshot).expect("a scan");
            let seen = read.seen.into_iter().next()?;
            Some((seen.now.mal_id, seen.now.episode))
        };
        let odd = r"D:\v\Some Quiet Village Show @@ 7x\clip.mkv";
        assert_ne!(read(&snapshot, "mpv", odd), Some((Some(1), 7)));
        let rule = |pattern: &str| SiteRule {
            target: RuleTarget::Address,
            pattern: pattern.to_owned(),
        };
        let rules = [
            rule(r"/nothing/(?<title>.+)"),
            rule(r"/(?<title>[^/@]+) @@ (?<episode>\d+)x/"),
        ];
        snapshot.mpv_rules = compiled(&rules).expect("rules");
        assert_eq!(read(&snapshot, "mpv", odd), Some((Some(1), 7)));
        assert_ne!(read(&snapshot, "VLC", odd), Some((Some(1), 7)), "mpv's own");
        // What no rule reads is read as before.
        let usual = "/v/[Group] Some Quiet Village Show - 05 (1080p).mkv";
        assert_eq!(read(&snapshot, "mpv", usual), Some((Some(1), 5)));

        let trial = crate::try_mpv_rules(&rules, odd);
        assert!(matches!(trial, crate::RuleTrial::Match(1, found) if found.episode == Some(7)));
        let wrong = [rules[0].clone(), rule("(")];
        assert!(matches!(compiled(&wrong), Err(SiteError::Rule(1, _))));
    }

    #[test]
    fn only_a_video_that_is_surely_an_anime_is_taken_for_one() {
        let snapshot = Snapshot::of(
            OfflineDb::from_entries(vec![
                entry(1, "Some Quiet Village Show", "TV", 2020),
                entry(2, "Winter Film", "MOVIE", 1999),
            ]),
            RelationsDb::parse(""),
        );
        let read = |file: &str| {
            let video = OpenVideo::stand_in(
                "mpv",
                file,
                Duration::from_secs(300),
                Duration::from_secs(1200),
            );
            let desk = Desk(Mutex::new(vec![video]));
            let read = read_players(&desk, &snapshot).expect("a scan");
            assert!(read.running[0].controlled);
            read.seen
                .into_iter()
                .next()
                .map(|seen| (seen.now.mal_id, seen.now.episode, seen.now.progress))
        };
        assert_eq!(
            read("/v/[Group] Some Quiet Village Show - 05 (1080p).mkv"),
            Some((Some(1), 5, Some(0.25)))
        );
        // Half of the words are there, which is enough for a source that only has anime.
        assert_eq!(
            read("/v/Some.Quiet.Town.S01E05.mkv").map(|found| found.0),
            Some(None),
            "an episode stays, for the user to name"
        );
        assert_eq!(
            read("/v/Winter Film (1999).mkv").map(|found| found.0),
            Some(Some(2))
        );
        // The same title years later is another film, and a film nobody knows is no anime.
        assert_eq!(read("/v/Winter Film (2018).mkv"), None);
        assert_eq!(read("/v/Holidays (2018).mkv"), None);
        // A special has its own numbers.
        assert_eq!(read("/v/Some Quiet Village Show S00E02.mkv"), None);
    }
}
