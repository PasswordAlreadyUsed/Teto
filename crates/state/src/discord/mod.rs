//! Discord rich presence: the anime being watched, on the user's own Discord profile, under Teto's
//! application or one of their own. Off until they turn it on. See `docs/discord.md`.

mod presence;
#[cfg(unix)]
mod socket;
mod worker;

use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(not(unix))]
use discord_rich_presence::DiscordIpcClient as Client;
use gpui::{App, Context, Entity, Task};
#[cfg(unix)]
use socket::Socket as Client;
use tokio::sync::watch;

pub use presence::{ApplicationId, IdProblem, Presence, PresenceButton};
use presence::{Buttons, Clock, Pause};
pub use worker::Reach;
use worker::{Pace, Shown};

use crate::{AppSettings, Catalog, Io, Teto};

/// Follows what is watched and the settings, and orders the status they ask for. It belongs to
/// the app rather than to a window, so it goes on while the app sits in the tray.
pub struct Discord {
    teto: Entity<Teto>,
    catalog: Entity<Catalog>,
    settings: Entity<AppSettings>,
    orders: watch::Sender<Shown>,
    reach: Reach,
    clock: Clock,
    /// The status of what is watched now, whether or not it is sent.
    presence: Option<Presence>,
    /// Whether it is left out because the episode has been paused for a while.
    held: bool,
    pause: Pause,
    /// Takes the status away once the pause was long enough.
    leaving: Option<Task<()>>,
    _reached: Task<()>,
}

impl Discord {
    pub fn new(
        teto: Entity<Teto>,
        catalog: Entity<Catalog>,
        settings: Entity<AppSettings>,
        io: &Io,
        cx: &mut Context<Self>,
    ) -> Self {
        let (orders, given) = watch::channel(Shown::Off);
        let (told, mut reached) = watch::channel(Reach::Off);
        io.spawn(worker::run(
            given,
            told,
            |id| Client::new(id),
            Pace::default(),
        ));

        cx.observe(&teto, |this, _, cx| this.follow(cx)).detach();
        cx.observe(&catalog, |this, _, cx| this.follow(cx)).detach();
        cx.observe(&settings, |this, _, cx| this.follow(cx))
            .detach();

        let mut leaving = reached.clone();
        cx.on_app_quit(move |this, _| {
            this.orders.send_replace(Shown::Off);
            let mut leaving = std::mem::replace(&mut leaving, watch::channel(Reach::Off).1);
            // gpui waits a moment for this, and Discord drops the status of an app that is gone
            async move {
                leaving
                    .wait_for(|reach| *reach != Reach::Shown)
                    .await
                    .map(drop)
                    .ok();
            }
        })
        .detach();

        let _reached = cx.spawn(async move |this, cx| {
            while reached.changed().await.is_ok() {
                let reach = *reached.borrow_and_update();
                let told = this.update(cx, |this, cx| {
                    this.reach = reach;
                    cx.notify();
                });
                if told.is_err() {
                    return;
                }
            }
        });

        let mut discord = Self {
            teto,
            catalog,
            settings,
            orders,
            reach: Reach::Off,
            clock: Clock::default(),
            presence: None,
            held: false,
            pause: Pause::default(),
            leaving: None,
            _reached,
        };
        discord.follow(cx);
        discord
    }

    /// How far the status ordered last got.
    pub fn reach(&self) -> Reach {
        self.reach
    }

    /// The status of what is watched now, whether or not it is sent.
    pub fn presence(&self) -> Option<&Presence> {
        self.presence.as_ref()
    }

    /// Whether the status is left out because the episode has been paused for a while.
    pub fn held(&self) -> bool {
        self.held
    }

    /// The status of no anime in particular, with the buttons the user chose, to draw while
    /// nothing is watched. It is a third of the way through at `at`, in seconds since 1970.
    pub fn sample(&self, at: i64, cx: &App) -> Presence {
        Presence::sample(buttons(self.settings.read(cx)), at)
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let teto = self.teto.read(cx);
        let settings = self.settings.read(cx);
        let watched = teto.now_watching();
        let presence = watched.and_then(|seen| {
            Presence::of(
                seen,
                self.catalog.read(cx).poster_of(&seen.now.ids()),
                &teto.jellyfin_settings().server_url,
                buttons(settings),
                &mut self.clock,
                unix_time(),
            )
        });
        let left = self
            .pause
            .left(watched, Instant::now())
            .filter(|_| !settings.discord_show_paused());
        let held = left.is_some_and(|left| left.is_zero());
        let shown = order(settings, presence.as_ref().filter(|_| !held));
        self.orders.send_if_modified(|ordered| {
            let changed = *ordered != shown;
            *ordered = shown;
            changed
        });
        self.leaving = left.filter(|left| !left.is_zero()).map(|left| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(left).await;
                this.update(cx, |this, cx| this.follow(cx)).ok();
            })
        });
        if self.presence != presence || self.held != held {
            self.presence = presence;
            self.held = held;
            cx.notify();
        }
    }
}

/// What the settings make of a status: nothing while it is off.
fn order(settings: &AppSettings, presence: Option<&Presence>) -> Shown {
    match presence.filter(|_| settings.discord_presence()) {
        Some(presence) => Shown::On(
            settings
                .discord_application()
                .unwrap_or_else(ApplicationId::teto),
            presence.clone(),
        ),
        None => Shown::Off,
    }
}

fn buttons(settings: &AppSettings) -> Buttons {
    Buttons {
        mal: settings.discord_mal_button(),
        anilist: settings.discord_anilist_button(),
        teto: settings.discord_teto_link(),
    }
}

fn unix_time() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
