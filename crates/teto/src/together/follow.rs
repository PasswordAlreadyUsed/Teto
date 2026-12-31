//! How a guest's playback follows the host's: when to act, what to do, and when to leave the
//! user alone. Nothing here talks to anyone.
//!
//! What the user does is told apart from everything else by their own playback only: what it was
//! at the last reading, and what the app itself told it since. The host has no part in that, so
//! nothing it says can hide what the user did.

use std::time::{Duration, Instant};

use super::protocol::{Control, Episode, Moment, Standing, Way};

/// How far apart two playbacks may be and still be together.
const TOLERANCE: Duration = Duration::from_secs(3);
/// How far apart they may stay when one is resumed anyway, since a jump then costs little, and
/// when one is paused: it then costs nothing, and everyone stands on the same image.
const ALIGNED: Duration = Duration::from_secs(1);
const SAME_IMAGE: Duration = Duration::from_millis(100);
/// How far from where it was sent a player that stands still may be and still be there.
const STILL: Duration = Duration::from_millis(500);
/// How far back a playback that goes on may fall and still only be loading. Jellyfin counts the
/// seconds itself between two reports of a player, so one that stood still jumps back at the
/// next report. It is also how far from its target a jump may land.
const LAG: Duration = Duration::from_secs(15);
/// How long before the end of an episode a jump stops, so that nobody is thrown past it.
const ENDING: Duration = Duration::from_secs(5);
/// How long the host has to answer a wish. A yes comes once they are there.
const ANSWER: Duration = Duration::from_secs(90);
/// How long a command is given to show its effect. Nothing is done meanwhile, nor for a moment
/// after it showed.
const COOLDOWN: Duration = Duration::from_secs(6);
const PAUSE: Duration = Duration::from_secs(2);
/// How long a jump may take to load before it is ordered again, which would start it over.
const LOADING: Duration = Duration::from_secs(12);
/// How long after a command its effect is still the app's doing and not the user's.
const LATE: Duration = Duration::from_secs(20);
/// How many commands in a row may change nothing before no other is tried.
const TRIES: u32 = 3;
/// How many jumps in a row may land too far before the next waits for [`REST`].
const JUMPS: u32 = 3;
const REST: Duration = Duration::from_secs(60);
/// How long the host may be gone, or on something else, and the two still be watching together:
/// long enough to find the next episode and start it by hand.
const ABSENCE: Duration = Duration::from_secs(180);

/// How far apart two playbacks that are together may stay, once it lasts: they are brought
/// closer without waiting for [`TOLERANCE`], when both say exactly where they are.
const FINE: Duration = Duration::from_millis(500);
/// How many readings in a row have to say the same drift, and how much they may differ.
const READINGS: usize = 3;
const STEADY: i64 = 300;
/// How many times they are, before the host does something again: each one is a small jump.
const TUNINGS: u32 = 2;

/// What a playback can be told. There is no other command, whatever the host sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Pause,
    Resume,
    Seek(Duration),
    /// To the episode right before or right after, from its start.
    Skip(Way),
}

/// What a player can be told now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Able {
    /// To pause and to go on.
    pub toggle: bool,
    /// To go to another time of the episode.
    pub seek: bool,
    /// To go to the episode before and to the one after.
    pub previous: bool,
    pub next: bool,
}

impl Able {
    /// Everything or nothing.
    pub fn all(able: bool) -> Self {
        Self {
            toggle: able,
            seek: able,
            previous: able,
            next: able,
        }
    }

    /// Whether it can be kept where someone else is.
    pub fn follows(self) -> bool {
        self.toggle && self.seek
    }

    pub fn skips(self, way: Way) -> bool {
        match way {
            Way::Previous => self.previous,
            Way::Next => self.next,
        }
    }
}

/// The user's own playback.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub moment: Moment,
    pub able: Able,
    /// How long what plays lasts, when it is known.
    pub length: Option<Duration>,
    /// Whether its position is the player's own word, and not counted by something that cannot
    /// tell loading from playing.
    pub exact: bool,
    /// Whether that position is good to a fraction of a second.
    pub fine: bool,
}

/// What the user wishes for everyone, with a number so that an answer finds its question.
#[derive(Clone, Debug, PartialEq)]
pub struct Wished {
    pub number: u32,
    pub moment: Moment,
}

/// Whether the user took over their own playback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Hold {
    /// They follow.
    #[default]
    No,
    /// They wish everyone were where they are, and nobody answered yet.
    Asked(Instant),
    /// They are on their own: nothing is done until they ask for it, play or pause as the host
    /// does again, or go back beside them.
    Alone,
}

/// What a playback did between two readings that the app did not tell it to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Nothing,
    Paused,
    Resumed,
    Jumped,
    /// Fell back a little while it went on, as a player that loads does.
    Slipped,
}

impl Act {
    /// Whether only a user does that.
    fn takes_over(self) -> bool {
        matches!(self, Self::Paused | Self::Resumed | Self::Jumped)
    }
}

/// Decides what a guest's playback is told, one reading after another.
#[derive(Debug, Default)]
pub struct Follower {
    /// What the user watches. Only they can change it, so only that starts the rest over: a
    /// host that keeps changing episodes cannot.
    episode: Option<Episode>,
    /// The user's playback at the last reading.
    last: Option<Moment>,
    /// What the app told it and has not been seen to happen yet.
    expected: Vec<(Command, Instant)>,
    /// When the two were last in step. `None` until they were once: what a player does while the
    /// user opens the episode is nobody's wish.
    settled: Option<Instant>,
    commanded: Option<Instant>,
    /// Commands given in a row that changed nothing, and jumps that landed too far.
    tries: u32,
    jumps: u32,
    /// When the last jump was ordered.
    aimed: Option<Instant>,
    /// How far ahead to aim, for a player that loads after each jump.
    lead: Duration,
    /// How many milliseconds behind the host the last readings found the user, and how many times
    /// that was corrected.
    drifts: Vec<i64>,
    tunings: u32,
    /// The host's playback at the last reading.
    host: Option<Moment>,
    hold: Hold,
    /// Who decides for everyone, as the host said last.
    control: Control,
    /// Where the user told the app to jump, and when.
    meant: Option<(Duration, Instant)>,
    /// The user did something while the host could not be heard.
    owed: bool,
    /// The user pressed the button that brings everyone to them.
    insists: bool,
    /// Counts the wishes. The last one, while it is still to be said to the host.
    number: u32,
    wish: Option<Moment>,
}

impl Follower {
    /// How the user's playback stands beside the host's, and what to tell it now, in order.
    pub fn step(
        &mut self,
        host: Option<&Moment>,
        own: Option<&Own>,
        now: Instant,
    ) -> (Standing, Vec<Command>) {
        let insists = std::mem::take(&mut self.insists);
        let owed = std::mem::take(&mut self.owed);
        let Some(own) = own else {
            self.restart(None);
            return (Standing::NothingPlaying, Vec::new());
        };
        if self.episode.as_ref() != Some(&own.moment.episode) {
            self.restart(Some(own.moment.episode.clone()));
        }
        let act = self.observe(own, now);
        let Some(host) = host.filter(|host| host.episode.same(&own.moment.episode)) else {
            self.miss(act, host.is_none(), now);
            self.owed |= owed && host.is_none();
            if let Some(way) = host.and_then(|host| self.skips_to(host, own)) {
                self.commanded = Some(now);
                return (Standing::Adjusting, vec![Command::Skip(way)]);
            }
            let standing = match host {
                Some(_) => Standing::OtherEpisode,
                None => Standing::NothingPlaying,
            };
            return (standing, Vec::new());
        };
        // A host who does something is worth trying again for.
        let before = self.host.replace(host.clone());
        if before
            .as_ref()
            .is_none_or(|before| before.paused != host.paused)
        {
            (self.tries, self.jumps, self.tunings) = (0, 0, 0);
            self.aimed = None;
        } else if before.is_some_and(|before| {
            let expected = before.position_at(now);
            expected.abs_diff(host.position_at(now)) > TOLERANCE
        }) {
            // How far they are apart now says nothing of how the last jump landed.
            (self.jumps, self.tunings) = (0, 0);
            self.aimed = None;
        }

        let pause_differs = host.paused != own.moment.paused;
        let (target, at) = (host.position_at(now), own.moment.position_at(now));
        let apart = target.abs_diff(at) > TOLERANCE;
        // Where anyone may, what was wished is about to be done: the host beside whom the user
        // is now is not where the host will be, and what the user does meanwhile is wished too.
        let underway = self.control == Control::Anyone && matches!(self.hold, Hold::Asked(_));
        if !pause_differs && !apart && !(underway && act.takes_over()) {
            // A host who comes beside someone on their own does not get them back: they come
            // back by what they do, or because it is what they asked for.
            let asked = !underway && matches!(self.hold, Hold::Asked(_));
            if act != Act::Nothing || owed || asked {
                self.hold = Hold::No;
            }
            if self.hold != Hold::No {
                self.wait(now);
                return (Standing::OnTheirOwn, Vec::new());
            }
            (self.tries, self.jumps) = (0, 0);
            self.settled = Some(now);
            let drift = millis(target) - millis(at);
            let closer = self.tune(own, host.paused || act != Act::Nothing, drift, target, now);
            return (Standing::InStep, closer.into_iter().collect());
        }
        self.drifts.clear();

        // Someone who plays or pauses as the host does is back with them, however far the pause
        // left them behind.
        let toggled = act == Act::Resumed || (act == Act::Paused && self.hold != Hold::No);
        let returns = toggled && !pause_differs && !underway && !insists;
        let wishes = (act.takes_over() || owed) && self.settled.is_some();
        if returns {
            self.hold = Hold::No;
            self.aimed = None;
        } else if wishes || insists {
            self.number = self.number.wrapping_add(1);
            self.wish = Some(own.moment.clone());
            self.hold = Hold::Asked(now);
        } else if act == Act::Paused && self.hold == Hold::No {
            // They were never together yet: a pause is respected, and not wished to anyone.
            self.hold = Hold::Alone;
        }
        self.wait(now);
        if self.hold != Hold::No {
            return (Standing::OnTheirOwn, Vec::new());
        }
        if !own.able.follows() {
            return (Standing::NoControl, Vec::new());
        }
        let rested = |long: Duration| self.commanded.is_none_or(|at| since(at, now) >= long);
        // Whether a command has not shown its effect yet.
        let awaited = |(command, given): &(Command, Instant)| match *command {
            Command::Seek(to) => at + TOLERANCE < to || at > to + since(*given, now) + TOLERANCE,
            _ => true,
        };
        let loads = |told: &(Command, Instant)| {
            let jump = matches!(told.0, Command::Seek(_));
            jump && awaited(told) && since(told.1, now) < LOADING
        };
        let loading = !pause_differs && self.expected.iter().any(loads);
        // A jump shows how well it landed only once the player has loaded.
        let rest = match pause_differs && !self.expected.iter().any(awaited) {
            true => PAUSE,
            false => COOLDOWN,
        };
        if loading || !rested(rest) {
            return (Standing::Adjusting, Vec::new());
        }
        if self.tries >= TRIES {
            return (Standing::NoControl, Vec::new());
        }
        if !pause_differs && self.jumps >= JUMPS && !rested(REST) {
            return (Standing::Adjusting, Vec::new());
        }

        // Where the last jump landed says how far ahead the next one has to aim.
        let aimed = self.aimed.is_some_and(|at| since(at, now) < REST);
        if aimed && !pause_differs && !host.paused {
            self.lead = match target.checked_sub(at) {
                Some(behind) if behind <= LAG => (self.lead + behind).min(LAG),
                Some(_) => self.lead,
                None => self.lead.saturating_sub(at.saturating_sub(target)),
            };
        }
        let commands = bring_ahead(own, host, self.lead, now);
        if commands.is_empty() {
            // Only a jump would do, and nobody knows how long the episode is.
            return (Standing::NoControl, Vec::new());
        }
        self.tries += 1;
        let jumps = |command: &Command| matches!(command, Command::Seek(_));
        if commands.iter().any(jumps) {
            self.jumps += 1;
            self.aimed = Some(now);
        }
        self.commanded = Some(now);
        self.expected
            .extend(commands.iter().map(|command| (*command, now)));
        (Standing::Adjusting, commands)
    }

    /// Brings two playbacks that are together closer, once it is sure how far apart they stay.
    fn tune(
        &mut self,
        own: &Own,
        busy: bool,
        drift: i64,
        target: Duration,
        now: Instant,
    ) -> Option<Command> {
        let awaited = self.commanded.is_some_and(|at| since(at, now) < COOLDOWN);
        if busy || awaited || !own.fine || !own.able.follows() || self.tunings >= TUNINGS {
            self.drifts.clear();
            return None;
        }
        self.drifts.push(drift);
        if self.drifts.len() < READINGS {
            return None;
        }
        let drifts = std::mem::take(&mut self.drifts);
        let (least, most) = (drifts.iter().min()?, drifts.iter().max()?);
        let mean = drifts.iter().sum::<i64>() / READINGS as i64;
        let far = Duration::from_millis(mean.unsigned_abs());
        if most - least > STEADY || far <= FINE {
            return None;
        }
        // What the last jump missed by, the next one adds.
        if self.aimed.is_some_and(|at| since(at, now) < REST) {
            self.lead = match mean > 0 {
                true => (self.lead + far).min(LAG),
                false => self.lead.saturating_sub(far),
            };
        }
        let to = target + self.lead;
        // Not at the very end, where a jump could go past it.
        own.length.filter(|length| to + ENDING < *length)?;
        self.tunings += 1;
        self.aimed = Some(now);
        self.commanded = Some(now);
        self.expected.push((Command::Seek(to), now));
        Some(Command::Seek(to))
    }

    /// Forgets everything but the pace of the commands and the count of the wishes.
    fn restart(&mut self, episode: Option<Episode>) {
        *self = Self {
            episode,
            commanded: self.commanded,
            number: self.number,
            control: self.control,
            ..Self::default()
        };
    }

    /// Takes a reading and says what the user did since the last one.
    fn observe(&mut self, own: &Own, now: Instant) -> Act {
        let (exact, own) = (own.exact, &own.moment);
        self.expected.retain(|(_, at)| since(*at, now) <= LATE);
        self.meant.take_if(|(_, at)| since(*at, now) > LATE);
        let Some(before) = self.last.replace(own.clone()) else {
            return Act::Nothing;
        };
        let at = own.position_at(now);
        // Standing still is loading, not jumping: it only has not to be behind where it was.
        let ahead = at > before.position_at(now) + TOLERANCE;
        let back = before.position.saturating_sub(at);
        let jumped = ahead || back > TOLERANCE;
        let flipped = before.paused != own.paused;

        let toggle = match own.paused {
            true => Command::Pause,
            false => Command::Resume,
        };
        let told_to_flip = flipped && self.obeyed(|command, _| command == toggle);
        let landed = |to: Duration, given: Instant| {
            at + TOLERANCE >= to && at <= to + since(given, now) + TOLERANCE
        };
        let meant = self.meant.take_if(|(to, given)| landed(*to, *given));
        let told_to_jump = jumped
            && meant.is_none()
            && self.obeyed(|command, given| match command {
                Command::Seek(to) => at + LAG >= to && at <= to + since(given, now) + LAG,
                _ => false,
            });
        // A jump too short to show is done all the same once the player stands still at its very
        // end: what comes after it is the user's.
        let toggles = |(command, _): &(Command, Instant)| !matches!(command, Command::Seek(_));
        if own.paused && !self.expected.iter().any(toggles) {
            self.expected.retain(
                |(command, _)| !matches!(command, Command::Seek(to) if at.abs_diff(*to) <= STILL),
            );
        }
        match (flipped && !told_to_flip, own.paused) {
            (true, true) => Act::Paused,
            (true, false) => Act::Resumed,
            _ if !jumped || told_to_jump => Act::Nothing,
            _ if !exact && meant.is_none() && !ahead && !flipped && !own.paused && back <= LAG => {
                Act::Slipped
            }
            _ => Act::Jumped,
        }
    }

    /// Whether something the app told the playback explains what it did. It is then done, with
    /// what was told before it of the same kind.
    fn obeyed(&mut self, explains: impl Fn(Command, Instant) -> bool) -> bool {
        let done = self
            .expected
            .iter()
            .rposition(|(command, given)| explains(*command, *given));
        let Some(done) = done else {
            return false;
        };
        let kind = std::mem::discriminant(&self.expected[done].0);
        let mut place = 0;
        self.expected.retain(|(command, _)| {
            let kept = place > done || std::mem::discriminant(command) != kind;
            place += 1;
            kept
        });
        self.tries = 0;
        true
    }

    /// Which way the user's player has to go for the episode the host just moved on to. Only
    /// someone who was watching with them on the episode before is taken along, to the one right
    /// beside it, and once: the host is forgotten here until the two are together again.
    fn skips_to(&mut self, host: &Moment, own: &Own) -> Option<Way> {
        let with = self.settled.is_some() && self.hold == Hold::No;
        let left = self.host.take()?;
        let way = own.moment.episode.neighbour(&host.episode)?;
        let moved_on = left.episode.same(&own.moment.episode);
        (with && moved_on && own.able.skips(way)).then_some(way)
    }

    /// The host is on nothing the user watches. For a moment that changes nothing: what the user
    /// does still is their doing, and is not undone when the host is back. When the host was only
    /// `silent`, it is wished then.
    fn miss(&mut self, act: Act, silent: bool, now: Instant) {
        let recent = self.settled.is_some_and(|at| since(at, now) <= ABSENCE);
        if !recent {
            self.settled = None;
        } else if act.takes_over() {
            self.owed = silent;
            if self.hold == Hold::No {
                self.hold = Hold::Alone;
            }
        }
        self.wait(now);
    }

    /// Gives up a wish that waited too long for an answer.
    fn wait(&mut self, now: Instant) {
        if matches!(self.hold, Hold::Asked(at) if since(at, now) > ANSWER) {
            self.hold = Hold::Alone;
        }
    }

    /// Takes who decides for everyone, as the host says it.
    pub fn ruled(&mut self, control: Control) {
        self.control = control;
    }

    /// The user told the app to take their player there: however short the jump is, it is theirs.
    pub fn meant(&mut self, to: Duration, now: Instant) {
        self.meant = Some((to, now));
    }

    /// Another player of the user's takes the place of the one followed so far, and is at `own`.
    /// What it does is nobody's wish, and one that stands paused somewhere is not started from
    /// afar.
    pub fn change_player(&mut self, own: Option<&Moment>) {
        self.restart(own.map(|own| own.episode.clone()));
        if own.is_some_and(|own| own.paused) {
            self.hold = Hold::Alone;
        }
    }

    /// Follows again and at once, because the user asked.
    pub fn catch_up(&mut self) {
        *self = Self {
            number: self.number,
            control: self.control,
            ..Self::default()
        };
    }

    /// Wishes, at the next reading, that everyone were where the user is.
    pub fn insist(&mut self) {
        self.insists = true;
    }

    /// What the readings left to say to the host. It is given once.
    pub fn wish(&mut self) -> Option<Wished> {
        let moment = self.wish.take()?;
        Some(Wished {
            number: self.number,
            moment,
        })
    }

    /// Takes the host's answer to the wish of that number. Any other answer means nothing. A yes
    /// is said once the host went there, or further on to where someone wished after: the user
    /// is with them again.
    pub fn answered(&mut self, number: u32, accepted: bool) {
        if number == self.number && self.asking() {
            self.aimed = None;
            self.hold = match accepted {
                true => Hold::No,
                false => Hold::Alone,
            };
        }
    }

    /// Whether the user wished something for everyone and it is not settled yet.
    pub fn asking(&self) -> bool {
        matches!(self.hold, Hold::Asked(_))
    }
}

/// What to tell a playback, in order, for it to be where `to` is. It has to be on that episode.
pub fn bring(own: &Own, to: &Moment, now: Instant) -> Vec<Command> {
    bring_ahead(own, to, Duration::ZERO, now)
}

/// The same, with a jump aimed `lead` further while `to` plays on.
fn bring_ahead(own: &Own, to: &Moment, lead: Duration, now: Instant) -> Vec<Command> {
    let target = to.position_at(now);
    let toggles = to.paused != own.moment.paused;
    let allowed = match (toggles, to.paused) {
        (true, true) => SAME_IMAGE,
        (true, false) => ALIGNED,
        (false, _) => TOLERANCE,
    };
    let aim = match to.paused {
        true => target,
        false => target + lead,
    };
    // Without a known length there is no telling where the end is, so there is no jump.
    let seek = own
        .length
        .filter(|_| target.abs_diff(own.moment.position_at(now)) > allowed)
        .map(|length| Command::Seek(aim.min(length.saturating_sub(ENDING))));
    let toggle = toggles.then_some(match to.paused {
        true => Command::Pause,
        false => Command::Resume,
    });
    // The jump is made while the picture stands still.
    let commands = match to.paused {
        true => [toggle, seek],
        false => [seek, toggle],
    };
    commands.into_iter().flatten().collect()
}

fn millis(long: Duration) -> i64 {
    i64::try_from(long.as_millis()).unwrap_or(i64::MAX)
}

fn since(at: Instant, now: Instant) -> Duration {
    now.saturating_duration_since(at)
}

#[cfg(test)]
mod tests {
    use super::super::protocol::Episode;
    use super::*;
    use crate::domain::watchlist::AnimeIds;

    const SECOND: Duration = Duration::from_secs(1);

    /// A host and a guest on a clock that moves two seconds at a time, as the app reads them.
    struct Scene {
        now: Instant,
        host: Moment,
        own: Own,
        follower: Follower,
    }

    fn episode(number: u32) -> Episode {
        let ids = AnimeIds {
            mal: Some(1),
            ..AnimeIds::default()
        };
        Episode::new(&ids, None, 1, number, number, false).expect("an episode")
    }

    impl Scene {
        fn new() -> Self {
            let now = Instant::now();
            let moment = Moment {
                episode: episode(1),
                position: SECOND * 100,
                paused: false,
                at: now,
            };
            Self {
                now,
                host: moment.clone(),
                own: Own {
                    moment,
                    able: Able::all(true),
                    length: Some(SECOND * 80_000),
                    exact: false,
                    fine: false,
                },
                follower: Follower::default(),
            }
        }

        fn step(&mut self) -> (Standing, Vec<Command>) {
            self.now += SECOND * 2;
            for moment in [&mut self.host, &mut self.own.moment] {
                moment.position = moment.position_at(self.now);
                moment.at = self.now;
            }
            self.follower
                .step(Some(&self.host), Some(&self.own), self.now)
        }

        /// Steps until something is commanded, for at most `steps`.
        fn commands_within(&mut self, steps: usize) -> Vec<Command> {
            (0..steps)
                .map(|_| self.step().1)
                .find(|commands| !commands.is_empty())
                .unwrap_or_default()
        }
    }

    const IN_STEP: (Standing, Vec<Command>) = (Standing::InStep, Vec::new());

    #[test]
    fn close_enough_is_together_and_nothing_is_commanded() {
        let mut scene = Scene::new();
        scene.own.moment.position += TOLERANCE;
        for _ in 0..50 {
            assert_eq!(scene.step(), IN_STEP);
        }
    }

    #[test]
    fn a_small_drift_that_lasts_is_corrected_when_both_are_exact() {
        for (drift, ahead) in [(1_500, false), (900, true), (300, true)] {
            let mut scene = Scene::new();
            scene.own.fine = true;
            let apart = Duration::from_millis(drift);
            match ahead {
                true => scene.own.moment.position += apart,
                false => scene.own.moment.position -= apart,
            }
            let mut told = Vec::new();
            for _ in 0..40 {
                let (standing, commands) = scene.step();
                assert_eq!(standing, Standing::InStep);
                for command in commands {
                    let Command::Seek(to) = command else {
                        panic!("{command:?}");
                    };
                    told.push(to);
                    // It takes 700 ms to load.
                    scene.own.moment.position = to - Duration::from_millis(700);
                }
            }
            let own = scene.own.moment.position;
            let left = scene.host.position.abs_diff(own);
            assert!(left <= FINE, "{drift}: {left:?} after {told:?}");
            assert_eq!(told.len(), if drift == 300 { 0 } else { 2 }, "{drift}");
        }
    }

    #[test]
    fn a_drift_that_changes_all_the_time_is_left_alone() {
        let mut scene = Scene::new();
        scene.own.fine = true;
        for turn in 0..40 {
            let place = scene.host.position + Duration::from_millis([700, 1_500][turn % 2]);
            scene.own.moment.position = place;
            assert_eq!(scene.step(), IN_STEP);
        }
    }

    #[test]
    fn a_guest_is_brought_to_the_host_once_then_given_time() {
        let mut scene = Scene::new();
        scene.own.moment.position = Duration::ZERO;
        let (standing, commands) = scene.step();
        assert_eq!(standing, Standing::Adjusting);
        assert_eq!(commands, [Command::Seek(SECOND * 102)]);
        // Jellyfin has not shown it yet: the command is not given twice.
        assert_eq!(scene.step(), (Standing::Adjusting, Vec::new()));
        assert_eq!(scene.step(), (Standing::Adjusting, Vec::new()));
        scene.own.moment.position = scene.host.position;
        assert_eq!(scene.step(), IN_STEP);
    }

    #[test]
    fn the_host_pausing_resuming_and_jumping_is_followed() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.host.paused = true;
        let stopped = scene.host.position;
        // The guest played on until it was read: it stops where the host did, not where it was.
        assert_eq!(scene.step().1, [Command::Pause, Command::Seek(stopped)]);
        scene.own.moment.paused = true;
        scene.own.moment.position = stopped;
        assert_eq!(scene.step(), IN_STEP);

        scene.host.position = SECOND * 500;
        scene.host.paused = false;
        let commands = scene.commands_within(4);
        assert_eq!(
            commands,
            [Command::Seek(scene.host.position), Command::Resume]
        );
    }

    #[test]
    fn a_user_who_takes_over_is_left_alone_until_they_ask() {
        for take_over in [
            (|own: &mut Moment| own.paused = true) as fn(&mut Moment),
            |own| own.position += SECOND * 85,
            |own| own.position = Duration::ZERO,
        ] {
            let mut scene = Scene::new();
            assert_eq!(scene.step(), IN_STEP);
            take_over(&mut scene.own.moment);
            for _ in 0..50 {
                assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
            }
            // Even when the host moves, or changes episode and comes back.
            scene.host.position += SECOND * 300;
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
            scene.host.episode = episode(2);
            assert_eq!(scene.step(), (Standing::OtherEpisode, Vec::new()));
            scene.host.episode = episode(1);
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));

            scene.follower.catch_up();
            assert_eq!(scene.step().0, Standing::Adjusting);
        }
    }

    #[test]
    fn a_host_who_pauses_and_resumes_does_not_resume_someone_who_paused() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.own.moment.paused = true;
        scene.host.paused = true;
        // Both paused at the same time: that is together.
        assert_eq!(scene.step(), IN_STEP);

        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.own.moment.paused = true;
        assert_eq!(scene.step().0, Standing::OnTheirOwn);
        scene.follower.answered(1, false);
        scene.host.paused = true;
        assert_eq!(scene.step().0, Standing::OnTheirOwn);
        scene.host.paused = false;
        assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        // Playing beside the host again is following again.
        scene.own.moment.paused = false;
        scene.own.moment.position = scene.host.position;
        assert_eq!(scene.step(), IN_STEP);

        // A host who is asked to pause and does it in their own player has answered.
        scene.own.moment.paused = true;
        assert_eq!(scene.step().0, Standing::OnTheirOwn);
        scene.host = scene.own.moment.clone();
        assert_eq!(scene.step(), IN_STEP);
        scene.host.paused = false;
        assert_eq!(scene.commands_within(4).last(), Some(&Command::Resume));
    }

    #[test]
    fn a_pause_is_wished_once_and_shared_once_granted() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        assert_eq!(scene.follower.wish(), None);
        scene.own.moment.paused = true;
        assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        let Wished {
            number,
            moment: wish,
        } = scene.follower.wish().expect("a wish");
        assert!(wish.paused);
        assert_eq!(wish.position, scene.own.moment.position);
        assert!(scene.follower.asking());
        for _ in 0..3 {
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
            assert_eq!(scene.follower.wish(), None);
        }

        // The host comes to the very place and says yes: they follow each other again.
        scene.host = wish;
        scene.follower.answered(number, true);
        assert_eq!(scene.step(), IN_STEP);
        assert!(!scene.follower.asking());
        scene.host.paused = false;
        let commands = scene.step().1;
        assert_eq!(
            commands,
            [Command::Seek(scene.host.position), Command::Resume]
        );
        assert_eq!(scene.follower.wish(), None);
    }

    #[test]
    fn a_user_who_changes_their_mind_is_heard_and_only_their_last_wish_is_answered() {
        let mut scene = Scene::new();
        scene.follower.ruled(Control::Anyone);
        assert_eq!(scene.step(), IN_STEP);
        scene.own.moment.paused = true;
        scene.step();
        let first = scene.follower.wish().expect("a wish");
        assert!(first.moment.paused);
        // They play again before anyone paused: the host, who still plays, is about to pause.
        scene.own.moment.paused = false;
        assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        let second = scene.follower.wish().expect("another");
        assert!(!second.moment.paused);
        scene.host.paused = true;
        for _ in 0..3 {
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        }
        // The answer to the first one, late, says nothing of the second.
        scene.follower.answered(first.number, true);
        scene.follower.answered(first.number, false);
        assert!(scene.follower.asking());
        scene.host = scene.own.moment.clone();
        scene.follower.answered(second.number, true);
        assert_eq!(scene.step(), IN_STEP);
        assert_eq!(scene.follower.wish(), None);
    }

    #[test]
    fn someone_told_no_is_asked_about_again_and_is_back_once_they_play_as_the_host() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        for _ in 0..3 {
            scene.own.moment.paused = true;
            scene.step();
            let wish = scene.follower.wish().expect("a wish each time");
            scene.follower.answered(wish.number, false);
            for _ in 0..30 {
                assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
                assert_eq!(scene.follower.wish(), None);
            }
            // They play again a minute behind: they are brought back, and nothing is wished.
            scene.own.moment.paused = false;
            let commands = scene.step().1;
            assert_eq!(commands, [Command::Seek(scene.host.position)]);
            assert_eq!(scene.follower.wish(), None);
            scene.own.moment.position = scene.host.position;
            assert_eq!(scene.step(), IN_STEP);
        }
        // A yes nobody waits for changes nothing.
        scene.own.moment.paused = true;
        scene.step();
        let wish = scene.follower.wish().expect("a wish");
        scene.follower.answered(wish.number, false);
        scene.follower.answered(wish.number, true);
        assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        scene.follower.insist();
        scene.step();
        assert!(scene.follower.wish().is_some());
    }

    #[test]
    fn time_spent_paused_or_a_jump_of_the_host_is_not_taken_for_loading() {
        let mut scene = Scene::new();
        scene.own.moment.position = Duration::ZERO;
        assert!(!scene.step().1.is_empty());
        scene.own.moment.position = scene.host.position;
        for _ in 0..4 {
            assert_eq!(scene.step(), IN_STEP);
        }
        // Paused for eight seconds, refused, and back: brought to the host and no further.
        scene.own.moment.paused = true;
        scene.step();
        let number = scene.follower.wish().expect("a wish").number;
        scene.follower.answered(number, false);
        for _ in 0..3 {
            scene.step();
        }
        scene.own.moment.paused = false;
        assert_eq!(
            scene.commands_within(1),
            [Command::Seek(scene.host.position)]
        );
        scene.own.moment.position = scene.host.position;
        for _ in 0..4 {
            assert_eq!(scene.step(), IN_STEP);
        }
        scene.host.position += SECOND * 10;
        assert_eq!(
            scene.commands_within(4),
            [Command::Seek(scene.host.position)]
        );
    }

    #[test]
    fn a_yes_brings_along_whoever_was_overtaken_by_another_wish() {
        let mut scene = Scene::new();
        scene.follower.ruled(Control::Anyone);
        assert_eq!(scene.step(), IN_STEP);
        scene.own.moment.paused = true;
        scene.step();
        let wish = scene.follower.wish().expect("a wish");
        // Someone else jumped right after: that is where the host is when the yes comes.
        scene.host.position += SECOND * 300;
        scene.follower.answered(wish.number, true);
        let commands = scene.commands_within(4);
        assert_eq!(
            commands,
            [Command::Seek(scene.host.position), Command::Resume]
        );
    }

    #[test]
    fn a_rewind_is_the_users_even_right_after_the_app_moved_the_player() {
        let mut scene = Scene::new();
        scene.own.moment.position += SECOND;
        assert_eq!(scene.step(), IN_STEP);
        scene.host.paused = true;
        let stopped = scene.host.position;
        assert_eq!(scene.step().1, [Command::Pause, Command::Seek(stopped)]);
        scene.own.moment.paused = true;
        scene.own.moment.position = stopped;
        assert_eq!(scene.step(), IN_STEP);
        scene.own.moment.position -= SECOND * 10;
        assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        assert!(scene.follower.wish().is_some());

        // While it plays, one of a few seconds looks like loading, unless the player's word is
        // sure or the jump was made in the app.
        for (exact, meant) in [(false, false), (true, false), (false, true)] {
            let mut scene = Scene::new();
            scene.own.exact = exact;
            assert_eq!(scene.step(), IN_STEP);
            scene.own.moment.position -= SECOND * 10;
            if meant {
                let to = scene.own.moment.position;
                scene.follower.meant(to, scene.now);
            }
            scene.step();
            assert_eq!(scene.follower.wish().is_some(), exact || meant);
        }
    }

    #[test]
    fn what_is_done_while_the_host_is_silent_is_wished_when_they_are_back() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.now += SECOND * 2;
        scene.own.moment.paused = true;
        let silent = scene.follower.step(None, Some(&scene.own), scene.now);
        assert_eq!(silent.0, Standing::NothingPlaying);
        assert_eq!(scene.follower.wish(), None);
        assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        assert!(scene.follower.wish().is_some());
    }

    #[test]
    fn a_restless_host_cannot_undo_what_the_user_does() {
        // The host moves each time the guest does, so that both change in the same reading.
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.host.position += SECOND * 60;
        scene.own.moment.paused = true;
        for at in 0..60 {
            scene.host.position += SECOND * if at % 2 == 0 { 40 } else { 5 };
            scene.host.paused = at % 3 == 0;
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        }

        // Nor by coming beside them, which the wish told the host how to do.
        scene.follower.answered(scene.follower.number, false);
        scene.host = scene.own.moment.clone();
        for _ in 0..5 {
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        }
        scene.host.paused = true;
        scene.host.position = Duration::ZERO;
        assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
    }

    #[test]
    fn a_pause_is_not_undone_after_a_missed_reading_or_just_after_a_command() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        let nothing = scene.follower.step(None, Some(&scene.own), scene.now);
        assert_eq!(nothing, (Standing::NothingPlaying, Vec::new()));
        scene.own.moment.paused = true;
        scene.step();
        for _ in 0..10 {
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        }

        // Brought to the host when they join, they pause before they were ever together.
        let mut scene = Scene::new();
        scene.own.moment.position = Duration::ZERO;
        assert!(!scene.step().1.is_empty());
        scene.own.moment.position = scene.host.position;
        scene.own.moment.paused = true;
        for _ in 0..10 {
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        }
        assert_eq!(scene.follower.wish(), None, "they had nothing to say yet");
    }

    #[test]
    fn another_player_of_the_account_speaks_for_nobody_and_is_not_started() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        // The phone is closed: what is left is a television paused long ago.
        scene.own.moment.paused = true;
        scene.own.moment.position = SECOND * 42;
        scene.follower.change_player(Some(&scene.own.moment));
        for _ in 0..10 {
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        }
        assert_eq!(scene.follower.wish(), None);
    }

    #[test]
    fn without_a_known_length_nothing_is_moved_but_pauses_are_followed() {
        let mut scene = Scene::new();
        scene.own.length = None;
        scene.host.position = SECOND * 5000;
        assert_eq!(scene.step(), (Standing::NoControl, Vec::new()));
        scene.host.paused = true;
        assert_eq!(scene.step().1, [Command::Pause]);
    }

    #[test]
    fn a_wish_without_an_answer_is_forgotten() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.own.moment.paused = true;
        scene.step();
        assert!(scene.follower.wish().is_some());
        for _ in 0..50 {
            assert_eq!(scene.step(), (Standing::OnTheirOwn, Vec::new()));
        }
        assert!(!scene.follower.asking());
    }

    #[test]
    fn a_pause_lands_on_the_same_image_and_a_jump_never_past_the_end() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.own.moment.position += SECOND * 2;
        assert_eq!(scene.step(), IN_STEP);
        scene.host.paused = true;
        let stopped = scene.host.position;
        assert_eq!(scene.step().1, [Command::Pause, Command::Seek(stopped)]);

        // Even when they were less than a second apart.
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        scene.host.paused = true;
        let stopped = scene.host.position + SECOND * 2 - Duration::from_millis(900);
        scene.host.position = stopped;
        assert_eq!(scene.step().1, [Command::Pause, Command::Seek(stopped)]);

        let mut scene = Scene::new();
        scene.own.length = Some(SECOND * 1440);
        scene.host.position = SECOND * 80_000;
        assert_eq!(scene.step().1, [Command::Seek(SECOND * 1435)]);
    }

    #[test]
    fn a_playback_that_falls_behind_while_loading_is_caught_up_not_abandoned() {
        let mut scene = Scene::new();
        assert_eq!(scene.step(), IN_STEP);
        // It stood still for four seconds without being paused.
        for _ in 0..2 {
            scene.own.moment.position -= SECOND * 2;
            scene.step();
        }
        scene.own.moment.position -= SECOND * 2;
        let target = scene.host.position + SECOND * 2;
        let commands = scene.commands_within(4);
        assert!(
            matches!(commands[..], [Command::Seek(to)] if to >= target),
            "{commands:?}"
        );
    }

    #[test]
    fn commands_that_change_nothing_stop() {
        let mut scene = Scene::new();
        scene.own.moment.paused = true;
        let given = (0..500).map(|_| scene.step().1).filter(|c| !c.is_empty());
        assert_eq!(given.count(), TRIES as usize);
        assert_eq!(scene.step(), (Standing::NoControl, Vec::new()));
    }

    #[test]
    fn commands_are_never_given_one_after_the_other_whatever_the_host_does() {
        let mut scene = Scene::new();
        let mut last: Option<Instant> = None;
        for at in 0..500 {
            scene.host.position = SECOND * if at % 2 == 0 { 10 } else { 900 };
            scene.host.episode = episode(1 + at % 3 / 2);
            let (_, commands) = scene.step();
            if commands.is_empty() {
                continue;
            }
            assert!(last.is_none_or(|last| scene.now - last >= PAUSE));
            last = Some(scene.now);
            // The player obeys at once.
            scene.own.moment.position = scene.host.position;
        }
        assert!(last.is_some());
    }

    #[test]
    fn a_host_who_moves_on_takes_along_whoever_was_with_them_once() {
        let next = vec![Command::Skip(Way::Next)];
        let mut scene = Scene::new();
        scene.own.moment.episode = episode(4);
        scene.host.episode = episode(4);
        assert_eq!(scene.step(), (Standing::InStep, Vec::new()));
        scene.host.episode = episode(5);
        assert_eq!(scene.step(), (Standing::Adjusting, next));
        // A player that has no such episode is not told again.
        assert!(scene.commands_within(50).is_empty());
        // The one that went there follows from then on, back as well.
        scene.own.moment.episode = episode(5);
        assert_eq!(scene.step(), (Standing::InStep, Vec::new()));
        scene.host.episode = episode(4);
        assert_eq!(scene.step().1, [Command::Skip(Way::Previous)]);

        // Two episodes away, on their own, or without control, nobody is taken anywhere.
        type Change = fn(&mut Scene);
        let changes: [Change; 3] = [
            |scene| scene.host.episode = episode(3),
            |scene| {
                scene.own.moment.paused = true;
                scene.step();
                scene.host.episode = episode(2);
            },
            |scene| {
                scene.own.able = Able::default();
                scene.host.episode = episode(2);
            },
        ];
        for change in changes {
            let mut scene = Scene::new();
            scene.step();
            change(&mut scene);
            assert!(scene.commands_within(50).is_empty());
        }
    }

    #[test]
    fn another_episode_or_a_player_without_control_is_never_commanded() {
        let mut scene = Scene::new();
        scene.host.episode = episode(2);
        scene.host.paused = true;
        for _ in 0..50 {
            assert_eq!(scene.step(), (Standing::OtherEpisode, Vec::new()));
        }

        let mut scene = Scene::new();
        scene.own.able = Able::default();
        scene.host.paused = true;
        for _ in 0..50 {
            assert_eq!(scene.step(), (Standing::NoControl, Vec::new()));
        }

        let mut follower = Follower::default();
        let nothing = (Standing::NothingPlaying, Vec::new());
        assert_eq!(follower.step(None, Some(&scene.own), scene.now), nothing);
        assert_eq!(
            follower.step(Some(&scene.host), None, scene.now),
            (Standing::NothingPlaying, Vec::new())
        );
    }
}
