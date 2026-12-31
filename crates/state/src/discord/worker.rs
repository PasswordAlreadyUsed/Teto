//! The one who speaks to Discord: it connects only while there is a status to show, sends the
//! newest one at the pace Discord accepts, and takes it away at once when it has to go.

use std::sync::Arc;
use std::time::{Duration, Instant};

use discord_rich_presence::{DiscordIpc, activity, error::Error};
use serde_json::{Value, json};
use tokio::sync::{oneshot, watch};

use super::presence::{ApplicationId, Presence};

/// The frames of Discord's socket that are not a command: the first one, and a refusal.
const HANDSHAKE: u8 = 0;
const CLOSE: u32 = 2;

/// What the profile is to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Shown {
    #[default]
    Off,
    On(ApplicationId, Presence),
}

/// How far the status got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    /// Nothing is on the profile, and nothing is meant to be.
    #[default]
    Off,
    /// Discord is not open on this computer. It is tried again now and then.
    Waiting,
    /// Discord turned the status down, as it does for an application it does not know.
    Refused,
    /// The status is on the profile.
    Shown,
}

/// The waits between two exchanges with Discord.
#[derive(Clone, Copy)]
pub(super) struct Pace {
    /// How long a change waits for another one, so an episode that changes sends one status.
    pub settle: Duration,
    /// The least time between two statuses, which is Discord's own limit.
    pub gap: Duration,
    /// The first and the longest wait before trying again a Discord that is not open.
    pub retry: Duration,
    pub retry_cap: Duration,
    /// How often a status that stays is sent again, since a Discord that was closed and opened
    /// has forgotten it and says nothing.
    pub check: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            settle: Duration::from_secs(1),
            gap: Duration::from_secs(15),
            retry: Duration::from_secs(5),
            retry_cap: Duration::from_secs(60),
            check: Duration::from_secs(60),
        }
    }
}

/// Why a status did not land. Discord may open later, but refuses the same status again.
enum Failure {
    Unreachable(String),
    Refused(String),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Unreachable(error.to_string())
    }
}

/// The connection of one application, open while its status is on the profile.
type Line<C> = Option<(ApplicationId, C)>;

/// Follows `orders` until their sender is gone, telling `reach` how each went. `open` makes the
/// client of an application without connecting it.
pub(super) async fn run<C, F>(
    mut orders: watch::Receiver<Shown>,
    reach: watch::Sender<Reach>,
    open: F,
    pace: Pace,
) where
    C: DiscordIpc + Send + 'static,
    F: Fn(&str) -> C + Send + Sync + 'static,
{
    let open = Arc::new(open);
    let mut line: Line<C> = None;
    let mut shown = Shown::Off;
    let mut sent: Option<Instant> = None;
    let mut retry = pace.retry;
    let mut told: Option<String> = None;

    let mut checked = false;

    while let Some(wanted) = next(&mut orders, &shown, sent, checked, pace).await {
        let (used, result) = match exchange(line, wanted.clone(), open.clone()).await {
            Some(done) => done,
            None => {
                log::warn!("discord: cannot start the thread that speaks to it");
                return;
            }
        };
        line = used;
        let landed = match &result {
            Ok(()) if wanted == Shown::Off => Reach::Off,
            Ok(()) => Reach::Shown,
            Err(Failure::Refused(_)) => Reach::Refused,
            Err(Failure::Unreachable(_)) => Reach::Waiting,
        };
        reach.send_if_modified(|reach| std::mem::replace(reach, landed) != landed);
        checked = landed == Reach::Shown;
        match result {
            Ok(()) => {
                if wanted != Shown::Off {
                    sent = Some(Instant::now());
                }
                shown = wanted;
                retry = pace.retry;
                told = None;
            }
            // the same status would be refused again, so it waits for another one
            Err(Failure::Refused(reason)) => {
                complain(&mut told, reason);
                sent = Some(Instant::now());
                shown = wanted;
            }
            Err(Failure::Unreachable(reason)) => {
                complain(&mut told, reason);
                shown = Shown::Off;
                tokio::select! {
                    changed = orders.changed() => if changed.is_err() {
                        return;
                    },
                    () = tokio::time::sleep(retry) => {}
                }
                retry = (retry * 2).min(pace.retry_cap);
            }
        }
    }
}

/// The next order to carry out, or `None` once nobody gives any. A status waits for its turn and
/// gives way to a newer one meanwhile, while taking one away waits for nothing. The status of
/// another application is taken away before its own is shown. One that stays comes back every
/// `pace.check` while `checked`.
async fn next(
    orders: &mut watch::Receiver<Shown>,
    shown: &Shown,
    sent: Option<Instant>,
    checked: bool,
    pace: Pace,
) -> Option<Shown> {
    loop {
        let wanted = orders.borrow_and_update().clone();
        if wanted == *shown {
            tokio::select! {
                changed = orders.changed() => changed.ok()?,
                () = tokio::time::sleep(pace.check), if checked => return Some(wanted),
            }
            continue;
        }
        let leaves = match (&wanted, shown) {
            (Shown::Off, _) => true,
            (Shown::On(new, _), Shown::On(old, _)) => new != old,
            (Shown::On(..), Shown::Off) => false,
        };
        if leaves {
            return Some(Shown::Off);
        }
        let turn = sent.map_or(Duration::ZERO, |sent| {
            pace.gap.saturating_sub(sent.elapsed())
        });
        tokio::select! {
            changed = orders.changed() => changed.ok()?,
            () = tokio::time::sleep(turn.max(pace.settle)) => return Some(wanted),
        }
    }
}

/// Carries `wanted` out on a thread of its own, since the socket blocks for as long as Discord
/// pleases. It is no thread of the runtime, which would wait for it when the app quits.
async fn exchange<C, F>(
    mut line: Line<C>,
    wanted: Shown,
    open: Arc<F>,
) -> Option<(Line<C>, Result<(), Failure>)>
where
    C: DiscordIpc + Send + 'static,
    F: Fn(&str) -> C + Send + Sync + 'static,
{
    let (done, answer) = oneshot::channel();
    std::thread::Builder::new()
        .name("discord".to_owned())
        .spawn(move || {
            let result = carry_out(&mut line, &wanted, open.as_ref());
            done.send((line, result)).ok();
        })
        .ok()?;
    answer.await.ok()
}

fn carry_out<C: DiscordIpc>(
    line: &mut Line<C>,
    wanted: &Shown,
    open: &impl Fn(&str) -> C,
) -> Result<(), Failure> {
    let Shown::On(id, presence) = wanted else {
        // Discord drops the status of a line that is cut, so nothing is left to try again
        if let Some((_, mut client)) = line.take() {
            let cleared = client.clear_activity().and_then(|()| client.recv());
            if cleared.is_ok() {
                client.close().ok();
            }
        }
        return Ok(());
    };
    if let Some((_, client)) = line.as_mut().filter(|(held, _)| held == id) {
        match offer(client, presence) {
            // Discord was closed or started again since
            Err(Failure::Unreachable(_)) => {}
            result => return result,
        }
    }
    *line = None;
    let mut client = open(id.as_str());
    greet(&mut client)?;
    let result = offer(&mut client, presence);
    if result.is_ok() {
        *line = Some((id.clone(), client));
    }
    result
}

/// Connects and names the application, reading what Discord answers, which the crate does not.
fn greet(client: &mut impl DiscordIpc) -> Result<(), Failure> {
    client.connect_ipc()?;
    let hello = json!({ "v": 1, "client_id": client.get_client_id() });
    client.send(hello, HANDSHAKE)?;
    let (kind, answer) = client.recv()?;
    accepted(kind, &answer)
}

fn offer(client: &mut impl DiscordIpc, presence: &Presence) -> Result<(), Failure> {
    client.set_activity(activity(presence))?;
    let (kind, answer) = client.recv()?;
    accepted(kind, &answer)
}

fn accepted(kind: u32, answer: &Value) -> Result<(), Failure> {
    let failed = answer.get("evt").and_then(Value::as_str) == Some("ERROR");
    if kind != CLOSE && !failed {
        return Ok(());
    }
    let reason = answer
        .pointer("/data/message")
        .or_else(|| answer.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("no reason given");
    Err(Failure::Refused(reason.to_owned()))
}

/// Teto's icon where Discord can fetch it.
const ICON: &str =
    "https://raw.githubusercontent.com/PasswordAlreadyUsed/Teto/main/assets/app/teto.png";

/// The status in Discord's own terms.
fn activity(presence: &Presence) -> activity::Activity<'_> {
    let mut activity = activity::Activity::new()
        .activity_type(activity::ActivityType::Watching)
        .details(presence.title.as_str());
    if let Some(place) = &presence.place {
        activity = activity.state(place.as_str());
    }
    if let Some(poster) = &presence.poster {
        let assets = activity::Assets::new().large_image(poster.as_str());
        activity = activity.assets(match presence.signed {
            true => assets
                .small_image(ICON)
                .small_text("Teto")
                .small_url(crate::REPOSITORY),
            false => assets,
        });
    }
    if let Some((start, end)) = presence.times {
        activity = activity.timestamps(activity::Timestamps::new().start(start).end(end));
    }
    if !presence.buttons.is_empty() {
        let buttons = presence
            .buttons
            .iter()
            .map(|button| activity::Button::new(button.label.as_str(), button.url.as_str()))
            .collect();
        activity = activity.buttons(buttons);
    }
    activity
}

/// Says what went wrong once, however long it goes on.
fn complain(told: &mut Option<String>, reason: String) {
    if told.as_ref() != Some(&reason) {
        log::info!("discord: the status is not shown: {reason}");
        *told = Some(reason);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    use super::super::presence::tests::{of, viewing};
    use super::*;

    /// A pace that keeps the order of the waits without their length.
    const QUICK: Pace = Pace {
        settle: Duration::from_millis(5),
        gap: Duration::from_millis(200),
        retry: Duration::from_millis(10),
        retry_cap: Duration::from_millis(20),
        check: Duration::from_secs(60),
    };

    /// What went through every socket opened, and how Discord behaves.
    #[derive(Default)]
    struct Discord {
        frames: Vec<(Instant, String, Value)>,
        connections: usize,
        closed: bool,
        refuses: bool,
    }

    /// Discord's socket, without Discord.
    struct FakeSocket {
        id: String,
        discord: Arc<Mutex<Discord>>,
    }

    impl DiscordIpc for FakeSocket {
        fn get_client_id(&self) -> &str {
            &self.id
        }

        fn connect_ipc(&mut self) -> Result<(), Error> {
            let mut discord = self.discord.lock().unwrap();
            if discord.closed {
                return Err(Error::IPCNotFound);
            }
            discord.connections += 1;
            Ok(())
        }

        fn write(&mut self, data: &[u8]) -> Result<(), Error> {
            let mut discord = self.discord.lock().unwrap();
            if discord.closed {
                return Err(Error::NotConnected);
            }
            // a frame is written as a header, then as the text of its JSON
            if let Ok(frame) = serde_json::from_slice(data) {
                let id = self.id.clone();
                discord.frames.push((Instant::now(), id, frame));
            }
            Ok(())
        }

        fn read(&mut self, _: &mut [u8]) -> Result<(), Error> {
            Err(Error::NotConnected)
        }

        fn recv(&mut self) -> Result<(u32, Value), Error> {
            Ok(match self.discord.lock().unwrap().refuses {
                true => (
                    CLOSE,
                    json!({ "code": 4000, "message": "Invalid Client ID" }),
                ),
                false => (1, json!({ "evt": null })),
            })
        }

        fn close(&mut self) -> Result<(), Error> {
            Ok(())
        }
    }

    struct Bench {
        runtime: tokio::runtime::Runtime,
        discord: Arc<Mutex<Discord>>,
        orders: watch::Sender<Shown>,
        reach: watch::Receiver<Reach>,
    }

    impl Bench {
        fn new() -> Self {
            Self::paced(QUICK)
        }

        fn paced(pace: Pace) -> Self {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_time()
                .build()
                .unwrap();
            let discord = Arc::<Mutex<Discord>>::default();
            let (orders, given) = watch::channel(Shown::Off);
            let (told, reach) = watch::channel(Reach::Off);
            let shared = discord.clone();
            let open = move |id: &str| FakeSocket {
                id: id.to_owned(),
                discord: shared.clone(),
            };
            runtime.spawn(run(given, told, open, pace));
            Self {
                runtime,
                discord,
                orders,
                reach,
            }
        }

        fn order(&self, shown: Shown) {
            self.orders.send_replace(shown);
        }

        fn wait_for(&mut self, wanted: Reach) {
            let reached = self.reach.wait_for(|reach| *reach == wanted);
            let limit = Duration::from_secs(5);
            self.runtime
                .block_on(async { tokio::time::timeout(limit, reached).await.map(drop) })
                .expect("the worker gets there");
        }

        /// The activities sent, a null one for each time the status was taken away.
        fn activities(&self) -> Vec<(Instant, String, Value)> {
            let discord = self.discord.lock().unwrap();
            let sent = discord
                .frames
                .iter()
                .filter(|(.., frame)| frame["cmd"] == "SET_ACTIVITY");
            sent.map(|(at, id, frame)| (*at, id.clone(), frame["args"]["activity"].clone()))
                .collect()
        }
    }

    fn id(digit: &str) -> ApplicationId {
        ApplicationId::read(&digit.repeat(18)).unwrap()
    }

    fn on(digit: &str) -> Shown {
        Shown::On(id(digit), of(&viewing()).unwrap())
    }

    fn titled(digit: &str, title: &str) -> Shown {
        let mut presence = of(&viewing()).unwrap();
        presence.title = title.to_owned();
        Shown::On(id(digit), presence)
    }

    /// Every key and every text of a JSON value.
    fn walk(value: &Value, keys: &mut BTreeSet<String>, texts: &mut Vec<String>) {
        match value {
            Value::Object(fields) => {
                for (key, value) in fields {
                    keys.insert(key.clone());
                    walk(value, keys, texts);
                }
            }
            Value::Array(values) => values.iter().for_each(|value| walk(value, keys, texts)),
            Value::String(text) => texts.push(text.clone()),
            _ => {}
        }
    }

    #[test]
    fn the_payload_holds_the_anime_and_nothing_of_the_user() {
        let mut bench = Bench::new();
        bench.order(on("1"));
        bench.wait_for(Reach::Shown);
        let (_, client, activity) = bench.activities().remove(0);
        assert_eq!(client, "1".repeat(18));
        assert_eq!(
            activity,
            json!({
                "type": 3,
                "details": "A Known Title",
                "state": "Season 2 · Episode 5",
                "assets": {
                    "large_image": "https://cdn.example.org/poster.jpg",
                    "small_image": ICON,
                    "small_text": "Teto",
                    "small_url": crate::REPOSITORY,
                },
                "timestamps": { "start": 9_650, "end": 11_050 },
                "buttons": [
                    { "label": "View on MyAnimeList", "url": "https://myanimelist.net/anime/11" },
                    { "label": "View on AniList", "url": "https://anilist.co/anime/22" },
                ],
            })
        );

        // the whole of what went out, the greeting included
        let frames = bench.discord.lock().unwrap();
        let (mut keys, mut texts) = (BTreeSet::new(), Vec::new());
        for (.., frame) in &frames.frames {
            walk(frame, &mut keys, &mut texts);
        }
        let known = [
            "v",
            "client_id",
            "cmd",
            "args",
            "nonce",
            "pid",
            "activity",
            "type",
            "details",
            "state",
            "assets",
            "large_image",
            "small_image",
            "small_text",
            "small_url",
            "timestamps",
            "start",
            "end",
            "buttons",
            "label",
            "url",
        ];
        assert_eq!(keys, known.map(str::to_owned).into());
        for private in ["private", "Private", "Jellyfin", "A Read Title"] {
            assert!(
                !texts.iter().any(|text| text.contains(private)),
                "{private}"
            );
        }
    }

    #[test]
    fn nothing_is_opened_until_there_is_a_status() {
        let bench = Bench::new();
        bench.order(Shown::Off);
        std::thread::sleep(QUICK.gap);
        let discord = bench.discord.lock().unwrap();
        assert_eq!(discord.connections, 0);
        assert!(discord.frames.is_empty());
    }

    #[test]
    fn a_status_leaves_at_once_and_another_waits_for_its_turn() {
        let mut bench = Bench::new();
        bench.order(titled("1", "First"));
        bench.wait_for(Reach::Shown);
        // only the newest of what came in the meantime goes out
        bench.order(titled("1", "Second"));
        bench.order(titled("1", "Third"));
        std::thread::sleep(QUICK.gap * 2);
        let sent = bench.activities();
        let titles: Vec<_> = sent
            .iter()
            .map(|(.., sent)| sent["details"].clone())
            .collect();
        assert_eq!(titles, ["First", "Third"]);
        assert!(sent[1].0 - sent[0].0 >= QUICK.gap - Duration::from_millis(20));

        let ordered = Instant::now();
        bench.order(Shown::Off);
        bench.wait_for(Reach::Off);
        assert!(ordered.elapsed() < QUICK.gap / 2);
        assert_eq!(bench.activities().last().unwrap().2, Value::Null);
    }

    #[test]
    fn another_application_takes_the_status_of_the_first_away() {
        let mut bench = Bench::new();
        bench.order(on("1"));
        bench.wait_for(Reach::Shown);
        bench.order(on("2"));
        bench.wait_for(Reach::Off);
        bench.wait_for(Reach::Shown);
        let sent: Vec<_> = bench
            .activities()
            .into_iter()
            .map(|(_, id, sent)| (id[..1].to_owned(), sent.is_null()))
            .collect();
        let expected = [("1", false), ("1", true), ("2", false)];
        assert_eq!(sent, expected.map(|(id, gone)| (id.to_owned(), gone)));
    }

    #[test]
    fn the_status_shows_once_discord_is_open() {
        let mut bench = Bench::new();
        bench.discord.lock().unwrap().closed = true;
        bench.order(on("1"));
        bench.wait_for(Reach::Waiting);
        assert!(bench.activities().is_empty());
        bench.discord.lock().unwrap().closed = false;
        bench.wait_for(Reach::Shown);
        assert_eq!(bench.activities().len(), 1);
    }

    #[test]
    fn the_status_comes_back_when_discord_is_closed_and_opened() {
        let mut bench = Bench::paced(Pace {
            check: Duration::from_millis(30),
            ..QUICK
        });
        bench.order(on("1"));
        bench.wait_for(Reach::Shown);
        bench.discord.lock().unwrap().closed = true;
        bench.wait_for(Reach::Waiting);
        bench.discord.lock().unwrap().closed = false;
        bench.wait_for(Reach::Shown);
        assert_eq!(bench.discord.lock().unwrap().connections, 2);
    }

    #[test]
    fn an_application_discord_does_not_know_is_not_offered_again() {
        let mut bench = Bench::new();
        bench.discord.lock().unwrap().refuses = true;
        bench.order(on("1"));
        bench.wait_for(Reach::Refused);
        std::thread::sleep(QUICK.gap * 2);
        assert_eq!(bench.discord.lock().unwrap().connections, 1);
        assert!(bench.activities().is_empty());
    }
}
