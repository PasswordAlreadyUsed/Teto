//! Several people watching for a long time, with players that obey late, load after a jump or
//! stand still, and a Jellyfin that counts the seconds by itself between two reports. The rules
//! of `follow` have to hold in that weather: nobody is dropped, and nothing is wished that no
//! user did.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use tokio::sync::watch;

use super::follow::{Able, Command, Follower, Own, bring};
use super::host::{Granted, GuestId, Host, WishId};
use super::limits::Limits;
use super::protocol::{Bounded, Control, Count, Episode, Moment, Standing};
use crate::domain::watchlist::AnimeIds;

const TICK: f64 = 0.1;
/// How long after a user touched their player, and it loaded, a wish may still be theirs: two
/// readings.
const THEIRS: f64 = 4.5;

fn secs(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds.max(0.))
}

/// A player, and what its Jellyfin says of it.
struct Player {
    at: f64,
    paused: bool,
    /// How late it obeys, and how long it loads after a jump.
    obeys: f64,
    loads: f64,
    /// Until when it stands still without being paused.
    still: f64,
    loading: bool,
    told: VecDeque<(f64, Command)>,
    /// Its last report: where, whether paused, and when.
    said: (f64, bool, f64),
    /// Whether it always says exactly where it is, as a browser does.
    fine: bool,
}

impl Player {
    fn new(at: f64, obeys: f64, loads: f64) -> Self {
        Self {
            at,
            paused: false,
            obeys,
            loads,
            still: 0.,
            loading: false,
            told: VecDeque::new(),
            said: (at, false, 0.),
            fine: false,
        }
    }

    fn report(&mut self, now: f64) {
        self.said = (self.at, self.paused, now);
    }

    fn act(&mut self, command: Command, now: f64) {
        match command {
            Command::Pause | Command::Resume => self.paused = command == Command::Pause,
            Command::Seek(to) => {
                self.at = to.as_secs_f64();
                self.stall(now, self.loads);
                if !self.paused && self.loads > 0. {
                    return;
                }
            }
            Command::Skip(_) => unreachable!("nobody changes episode here"),
        }
        self.report(now);
    }

    fn stall(&mut self, now: f64, seconds: f64) {
        self.still = now + seconds;
        self.loading = true;
    }

    fn tick(&mut self, now: f64) {
        while self.told.front().is_some_and(|(when, _)| *when <= now) {
            let (_, command) = self.told.pop_front().expect("one");
            self.act(command, now);
        }
        // A player that loads says nothing, and says where it is once it has loaded.
        if now < self.still {
            return;
        }
        if std::mem::take(&mut self.loading) || now - self.said.2 >= 10. {
            self.report(now);
        }
        if !self.paused {
            self.at += TICK;
        }
    }

    fn read(&self, now: f64, instant: Instant) -> Own {
        let (at, paused, when) = self.said;
        let counted = match paused {
            true => 0.,
            false if self.fine => now - when,
            false => (now - when).floor(),
        };
        let ids = AnimeIds {
            mal: Some(1),
            ..AnimeIds::default()
        };
        Own {
            moment: Moment {
                episode: Episode::new(&ids, None, 1, 1, 1, false).expect("an episode"),
                position: secs(at + counted),
                paused,
                at: instant,
            },
            able: Able::all(true),
            length: Some(secs(80_000.)),
            exact: false,
            fine: self.fine,
        }
    }
}

struct Guest {
    id: GuestId,
    answers: watch::Receiver<Option<(Count, bool)>>,
    player: Player,
    follower: Follower,
    heard: Option<Moment>,
    reads: f64,
    standing: Standing,
    touched: f64,
}

/// What a host who is asked says, and after how long.
#[derive(Clone, Copy, Debug)]
enum Says {
    Yes(f64),
    No(f64),
    Nothing,
}

/// A host and their guests, in a session that is the real one but for the network.
struct World {
    zero: Instant,
    now: f64,
    room: Host,
    granted: watch::Receiver<Option<Granted>>,
    /// The wish the host's player was told to carry out, and when it is read again.
    carrying: Option<(u64, f64)>,
    says: Says,
    /// The questions on the host's screen, since when.
    questions: Vec<(GuestId, WishId, f64)>,
    host: Player,
    shares: f64,
    guests: Vec<Guest>,
    /// Wishes although their user had touched nothing.
    nobodys: usize,
}

impl World {
    /// A host who lets anyone do it for everyone.
    fn new(guests: [(f64, f64); 3]) -> Self {
        Self::ruled(&guests, Control::Anyone)
    }

    fn ruled(guests: &[(f64, f64)], control: Control) -> Self {
        let zero = Instant::now();
        let room = Host::unheard(Limits::default(), zero);
        room.inner().rule(control, zero);
        let guest = |(place, (obeys, loads)): (usize, &(f64, f64))| {
            let (id, answers) = room.seated(&format!("Guest {place}"));
            Guest {
                id,
                answers,
                player: Player::new(100., *obeys, *loads),
                follower: Follower::default(),
                heard: None,
                reads: 0.7 * (place + 1) as f64,
                standing: Standing::default(),
                touched: -100.,
            }
        };
        let guests = guests.iter().enumerate().map(guest).collect();
        Self {
            zero,
            now: 0.,
            granted: room.granted(),
            room,
            carrying: None,
            says: Says::Yes(1.),
            questions: Vec::new(),
            host: Player::new(100., 0.3, 0.5),
            shares: 0.,
            guests,
            nobodys: 0,
        }
    }

    fn instant(&self) -> Instant {
        self.zero + secs(self.now)
    }

    fn rule(&self, control: Control) {
        self.room.inner().rule(control, self.instant());
    }

    /// The user of guest `who` does something to their player, or the host for any other number.
    fn touch(&mut self, who: usize, command: Command) {
        match self.guests.get_mut(who) {
            Some(guest) => {
                guest.touched = self.now;
                guest.player.act(command, self.now);
            }
            None => self.host.act(command, self.now),
        }
    }

    /// The host answers what is on their screen, when they do.
    fn answer(&mut self) {
        let (people, instant) = (self.room.people().borrow().clone(), self.instant());
        self.questions.retain(|(id, wish, _)| {
            let mut asks = people.iter().filter(|person| person.id == *id);
            asks.any(|person| person.wish.as_ref().is_some_and(|own| own.id == *wish))
        });
        for person in people {
            let Some(wish) = person.wish else { continue };
            let asked = self.questions.iter().find(|(id, _, _)| *id == person.id);
            let Some((_, _, since)) = asked else {
                self.questions.push((person.id, wish.id, self.now));
                continue;
            };
            let waited = self.now - since;
            match self.says {
                Says::Yes(after) if waited >= after => {
                    assert!(self.room.inner().grant(person.id, wish.id, instant));
                }
                Says::No(after) if waited >= after => self.room.decline(person.id, wish.id),
                _ => {}
            }
        }
    }

    /// The host's app does what was granted last, then says where they are.
    fn lead(&mut self) {
        let instant = self.instant();
        if self.granted.has_changed().expect("open") {
            let given = self.granted.borrow_and_update().clone().expect("a wish");
            let own = self.host.read(self.now, instant);
            let when = self.now + self.host.obeys;
            let told = bring(&own, &given.moment, instant);
            self.host
                .told
                .extend(told.into_iter().map(|command| (when, command)));
            self.shares = self.now + 0.5;
            self.carrying = Some((given.turn, self.shares));
        }
        if self.now < self.shares {
            return;
        }
        self.shares = self.now + 2.;
        let shared = self.host.read(self.now, instant).moment;
        self.room.share(Some(shared.clone()));
        for guest in &mut self.guests {
            guest.heard = Some(shared.clone());
        }
        if let Some((turn, _)) = self.carrying.take_if(|(_, when)| self.now >= *when) {
            self.room.carried(turn, true);
        }
    }

    fn run(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end {
            self.now += TICK;
            let (now, instant) = (self.now, self.instant());
            self.host.tick(now);
            self.answer();
            self.lead();
            let room = self.room.inner();
            let control = self.room.control();
            for guest in &mut self.guests {
                guest.player.tick(now);
                if room.holds(guest.id) {
                    room.release_held(guest.id, instant);
                }
                room.forget_wish(guest.id, instant);
                guest.follower.ruled(control);
                if guest.answers.has_changed().expect("open") {
                    let answer = *guest.answers.borrow_and_update();
                    let (number, accepted) = answer.expect("an answer");
                    guest.follower.answered(number.get() as u32, accepted);
                }
                if now < guest.reads {
                    continue;
                }
                guest.reads = now + 2.;
                let own = guest.player.read(now, instant);
                let (standing, commands) =
                    guest
                        .follower
                        .step(guest.heard.as_ref(), Some(&own), instant);
                guest.standing = standing;
                room.report(guest.id, standing);
                let when = now + guest.player.obeys;
                let told = commands.into_iter().map(|command| (when, command));
                guest.player.told.extend(told);
                if let Some(wish) = guest.follower.wish() {
                    self.nobodys += usize::from(now - guest.touched > THEIRS + guest.player.loads);
                    let number = Bounded::clamped(u64::from(wish.number));
                    room.wish(guest.id, number, wish.moment, instant);
                }
            }
        }
    }

    fn together(&self) -> bool {
        self.guests.iter().all(|guest| {
            guest.standing == Standing::InStep
                && guest.player.paused == self.host.paused
                && (guest.player.at - self.host.at).abs() < 5.
        })
    }

    /// Whether they are together, or soon are: two that stand right at the tolerance are brought
    /// nearer when they pass it.
    fn settles(&mut self) -> bool {
        for _ in 0..40 {
            if self.together() {
                return true;
            }
            self.run(1.);
        }
        false
    }

    fn state(&self) -> String {
        let one = |player: &Player| format!("{:.1} {}", player.at, player.paused);
        let guests = self
            .guests
            .iter()
            .map(|guest| format!("{} {:?}", one(&guest.player), guest.standing));
        let guests: Vec<String> = guests.collect();
        format!("host {}, guests {}", one(&self.host), guests.join(", "))
    }
}

const QUICK: (f64, f64) = (0.3, 0.5);

#[test]
fn a_player_that_obeys_late_never_speaks_for_its_user() {
    for obeys in [1., 2., 2.5, 3.5, 5.] {
        for case in 0..120 {
            let mut world = World::new([(obeys, 0.), QUICK, QUICK]);
            world.run(20. + f64::from(case % 20) * 0.1);
            // The host pauses then resumes, or jumps by mistake then back.
            let [first, second] = match case % 2 {
                0 => [Command::Pause, Command::Resume],
                _ => [Command::Seek(secs(700.)), Command::Seek(secs(122.))],
            };
            world.touch(3, first);
            world.run(1. + f64::from(case / 20) * 1.1);
            world.touch(3, second);
            world.run(60.);
            assert_eq!(world.nobodys, 0, "{obeys} {case}: {}", world.state());
            assert!(!world.host.paused, "{obeys} {case}");
            assert!(world.settles(), "{obeys} {case}: {}", world.state());
        }
    }
}

#[test]
fn a_player_that_stands_still_to_load_moves_nobody_and_catches_up() {
    for stall in [3., 5., 8., 10., 14.] {
        for case in 0..40 {
            let mut world = World::new([QUICK; 3]);
            world.run(30. + f64::from(case) * 0.25);
            let expected = world.host.at + 60.;
            let now = world.now;
            world.guests[0].player.stall(now, stall);
            world.run(60.);
            assert_eq!(world.nobodys, 0, "{stall} {case}: {}", world.state());
            assert!((world.host.at - expected).abs() < 1., "the host moved");
            assert!(world.settles(), "{stall} {case}: {}", world.state());
        }
    }
}

#[test]
fn a_player_that_loads_after_each_jump_is_still_brought_beside_the_host() {
    for loads in [0.5, 2., 3., 4., 5., 8.] {
        let mut world = World::new([(0.3, loads), QUICK, QUICK]);
        world.touch(3, Command::Seek(secs(600.)));
        world.run(60.);
        assert!(world.settles(), "{loads}: {}", world.state());
        world.touch(3, Command::Pause);
        world.run(20.);
        assert!(world.settles(), "{loads}: {}", world.state());
        assert!(world.guests[0].player.paused);
    }
}

#[test]
fn players_that_say_exactly_where_they_are_end_very_close() {
    for (obeys, loads) in [(0.1, 0.2), (0.3, 0.9), (0.3, 1.5), (1., 2.5)] {
        for case in 0..30 {
            let mut world = World::new([(obeys, loads), QUICK, QUICK]);
            world.host.fine = true;
            for guest in &mut world.guests {
                guest.player.fine = true;
            }
            world.run(10. + f64::from(case) * 0.13);
            world.touch(3, Command::Pause);
            world.run(12.);
            world.touch(3, Command::Resume);
            world.run(20.);
            world.touch(3, Command::Seek(secs(900.)));
            world.run(90.);
            assert_eq!(world.nobodys, 0, "{obeys} {loads} {case}");
            for guest in &world.guests {
                let apart = (guest.player.at - world.host.at).abs();
                assert!(apart <= 0.8, "{obeys} {loads} {case}: {}", world.state());
            }
        }
    }
}

#[test]
fn hours_of_people_who_pause_and_jump_end_together_each_time() {
    for (guests, stalls) in [
        ([QUICK; 3], false),
        ([QUICK, QUICK, (2.5, 0.5)], false),
        ([QUICK, QUICK, (0.3, 4.)], false),
        ([QUICK; 3], true),
    ] {
        for seed in 1..=8u64 {
            // xorshift, so that it is the same each time
            let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut random = |below: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state % below
            };
            let mut world = World::new(guests);
            world.run(30.);
            for turn in 0..30 {
                let who = random(4) as usize;
                if random(4) == 0 {
                    let to = world.host.at + 5. + random(90) as f64;
                    world.touch(who, Command::Seek(secs(to)));
                } else {
                    world.touch(who, Command::Pause);
                    world.run(1. + random(200) as f64 / 10.);
                    world.touch(who, Command::Resume);
                }
                if stalls && random(3) == 0 {
                    world.run(20.);
                    let now = world.now;
                    world.guests[random(3) as usize].player.stall(now, 8.);
                }
                world.run(90.);
                let settled = world.settles();
                let place = format!("{guests:?} {stalls} {seed} {turn}: {}", world.state());
                assert_eq!(world.nobodys, 0, "{place}");
                assert!(settled, "{place}");
            }
        }
    }
}

/// What three people do one after the other, and what everyone does in the end.
const PEOPLE: usize = 3;

fn agree(world: &mut World, what: &str) {
    assert!(world.settles(), "{what}: {}", world.state());
    assert_eq!(world.nobodys, 0, "{what}: {}", world.state());
    let waits = |person: &super::Person| person.wish.is_some();
    assert!(!world.room.people().borrow().iter().any(waits), "{what}");
}

#[test]
fn three_people_who_may_all_do_it_end_where_the_last_one_said() {
    // Each one does something, and another right after, from at once to long after.
    for first in 0..PEOPLE {
        for second in 0..PEOPLE {
            for gap in [0., 0.2, 0.7, 1.5, 3., 5., 12.] {
                for start in [0., 0.4, 0.9, 1.6] {
                    let mut world = World::ruled(&[QUICK; 2], Control::Anyone);
                    world.run(20. + start);
                    world.touch(first, Command::Pause);
                    world.run(gap);
                    world.touch(second, Command::Resume);
                    world.run(20.);
                    let what = format!("{first} pauses, {second} resumes {gap} after, {start}");
                    agree(&mut world, &what);
                    // Whoever pressed last only started what already played, unless it is theirs.
                    if first == second || gap >= 12. {
                        assert!(!world.host.paused, "{what}: {}", world.state());
                    }
                    world.touch(second, Command::Pause);
                    world.run(20.);
                    agree(&mut world, &what);
                    assert!(world.host.paused, "{what}: {}", world.state());
                    let to = world.host.at + 300.;
                    world.touch(first, Command::Seek(secs(to)));
                    world.run(20.);
                    agree(&mut world, &what);
                    assert!((world.host.at - to).abs() < 1., "{what}");
                }
            }
        }
    }
}

#[test]
fn pressing_again_and_again_never_puts_anyone_out() {
    for (presses, every) in [(8, 0.5), (15, 1.), (15, 2.), (30, 0.3)] {
        for who in 0..PEOPLE {
            for control in [Control::Anyone, Control::Ask] {
                let mut world = World::ruled(&[QUICK; 2], control);
                world.run(20.);
                for press in 0..presses {
                    let command = match press % 2 {
                        0 => Command::Pause,
                        _ => Command::Resume,
                    };
                    world.touch(who, command);
                    world.run(every);
                }
                world.run(30.);
                let what = format!("{who} presses {presses} times, {every} apart, {control:?}");
                agree(&mut world, &what);
                assert_eq!(world.host.paused, presses % 2 == 1, "{what}");
            }
        }
    }
}

#[test]
fn a_host_who_is_asked_decides_and_who_was_refused_comes_back_by_playing() {
    for who in 0..2 {
        for after in [0.6, 3., 20., 50.] {
            let mut world = World::ruled(&[QUICK; 2], Control::Ask);
            world.says = Says::Yes(after);
            world.run(20.);
            world.touch(who, Command::Pause);
            world.run(3.);
            let waits = (0..PEOPLE - 1).filter(|at| world.guests[*at].player.paused);
            assert!(after < 3. || waits.count() == 1, "nobody else before a yes");
            world.run(after + 15.);
            agree(&mut world, "yes to a pause");
            assert!(world.host.paused);

            world.touch(who, Command::Resume);
            world.run(after + 15.);
            agree(&mut world, "yes to a resume");
            assert!(!world.host.paused);

            for says in [Says::No(after), Says::Nothing] {
                world.says = says;
                world.touch(who, Command::Pause);
                world.run(80.);
                assert!(!world.host.paused && !world.guests[1 - who].player.paused);
                assert_eq!(world.guests[who].standing, Standing::OnTheirOwn);
                assert!(world.guests[who].player.paused, "their pause is theirs");
                world.touch(who, Command::Resume);
                world.run(20.);
                agree(&mut world, "back after a no");
            }
        }
    }
}

#[test]
fn changing_who_decides_at_any_moment_leaves_nobody_behind() {
    for who in 0..PEOPLE {
        for gap in [0., 0.5, 1., 2., 3., 6., 30.] {
            for says in [Says::Yes(1.), Says::Nothing] {
                let what = format!("{who} {gap} {says:?}");
                let mut world = World::ruled(&[QUICK; 2], Control::Ask);
                world.says = says;
                world.run(20.);
                // Asked, then anyone may: what waits is done.
                world.touch(who, Command::Pause);
                world.run(gap);
                world.rule(Control::Anyone);
                world.run(20.);
                agree(&mut world, &what);
                assert!(world.host.paused, "{what}: {}", world.state());
                // Then the other way round, while something is on its way.
                world.touch(who, Command::Resume);
                world.run(gap);
                world.rule(Control::Ask);
                world.says = Says::Yes(1.);
                world.run(20.);
                agree(&mut world, &what);
                assert!(!world.host.paused, "{what}: {}", world.state());
                // Someone told no is heard as soon as anyone may.
                world.says = Says::No(1.);
                world.touch(who, Command::Pause);
                world.run(10.);
                world.rule(Control::Anyone);
                world.run(gap);
                let to = world.host.at + 200.;
                world.touch(who, Command::Seek(secs(to)));
                world.run(20.);
                agree(&mut world, &what);
                world.touch((who + 1) % PEOPLE, Command::Resume);
                world.run(20.);
                agree(&mut world, &what);
                assert!(!world.host.paused, "{what}: {}", world.state());
            }
        }
    }
}

#[test]
fn hours_of_three_people_and_a_host_who_keeps_changing_their_mind() {
    for seed in 1..=60u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut random = |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let slow = [(0.3, 0.5), (1., 0.), (2.5, 0.5), (0.3, 4.)][random(4) as usize];
        let mut world = World::ruled(&[QUICK, slow], Control::Ask);
        world.run(30.);
        for turn in 0..25 {
            for _ in 0..1 + random(5) {
                match random(8) {
                    0 => world.rule(Control::Ask),
                    1 => world.rule(Control::Anyone),
                    2 => world.says = Says::Yes(random(60) as f64 / 10.),
                    3 => world.says = Says::No(random(60) as f64 / 10.),
                    4 => {
                        let to = world.host.at + random(200) as f64 - 60.;
                        world.touch(random(3) as usize, Command::Seek(secs(to.max(1.))));
                    }
                    5 | 6 => world.touch(random(3) as usize, Command::Pause),
                    _ => world.touch(random(3) as usize, Command::Resume),
                }
                world.run(random(50) as f64 / 10.);
            }
            // Whatever was said before, the host plays and so does everyone.
            world.run(75.);
            for who in 0..PEOPLE {
                world.touch(who, Command::Resume);
            }
            world.says = Says::Yes(1.);
            world.run(40.);
            // Someone refused a jump, who never stopped, asks to be back.
            for guest in &mut world.guests {
                if guest.standing == Standing::OnTheirOwn {
                    guest.follower.catch_up();
                }
            }
            world.run(40.);
            let settled = world.settles();
            assert!(settled, "{seed} {turn} {slow:?}: {}", world.state());
            assert_eq!(world.nobodys, 0, "{seed} {turn} {slow:?}");
        }
    }
}
