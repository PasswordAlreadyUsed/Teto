//! Watching together as the app shows it: the dialogs that open, join and give out a session, its
//! items in the Session button's menu, and the people in it for the Members panel. All of it is
//! `state::Together`'s to answer, and this only draws it.
//!
//! The link is a secret: it stays off screen until the user asks to see it, and what people call
//! themselves is shown as text only.

use std::time::Instant;

use gpui::accesskit::{Role, Toggled};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, Focusable as _, Render, SharedString, Window, div, relative,
};
use i18n::t;
use input::ShowMembers;
use state::{
    Beyond, Doorway, GuestId, Hub, Internet, LinkError, NetworkKind, Obstacle, Opening, PEOPLE,
    Party, Person, PersonName, Place, PrivateAddr, PrivateNetwork, PublicAddr, RouterError,
    SESSION_PORTS, SharedEpisode, Shown, Standing, Together, TogetherControl, TogetherDialog,
    TogetherLink, USUAL_PEOPLE, Visit, WishKind,
};
use ui::{
    ActiveTheme as _, Button, ClippedText, Field, Form, Input, LEADING, Label, MenuItem, Modal,
    ModalFocus, Radio, Switch, TabBar, Text, clock, single_line,
};

use crate::chrome::{faces, members};
use crate::screens::settings::Stepper;
use crate::shared::copy_text;
use crate::shared::overlay::Overlay;

/// The icon and the Fluent key of a session, wherever it is offered.
pub(crate) const ICON: &str = "icons/tv.svg";
pub(crate) const TITLE: &str = "together-title";

/// How wide the dialogs stand, in covers.
const WIDTH: f32 = 3.6;

/// Opens a session: the user's name, how many people it takes, who decides about pauses, and the
/// one network of theirs it is opened on.
pub(crate) struct TogetherStart {
    together: Entity<Together>,
    name: Entity<Input>,
    /// At most, the user included.
    people: usize,
    control: TogetherControl,
    /// Chosen by the user each time: no network is taken for them.
    network: Option<PrivateAddr>,
    /// Whether friends may come across the internet, and the address they then come to. It is
    /// off each time the dialog opens.
    internet: bool,
    /// The address of the router, when it has to be typed.
    public: Entity<Input>,
    port: Entity<Input>,
    /// The port typed when the router was asked last: it is asked again about another one, after a
    /// no.
    refused: Option<u16>,
    /// Whether a session was asked for with what stands here, which is forgotten once it opened.
    sent: bool,
    focus: ModalFocus,
}

impl TogetherStart {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let together = Hub::global(cx).together.clone();
        cx.observe(&together, |this: &mut Self, together, cx| {
            if this.sent && !together.read(cx).opening() {
                this.sent = false;
                let shut = Doorway::Shut;
                let refusals = [shut(RouterError::Refused), shut(RouterError::Taken)];
                if together.read(cx).party().is_some() {
                    this.forget();
                } else if refusals.contains(&together.read(cx).doorway()) {
                    this.refused = this.port(cx);
                }
            }
            cx.notify();
        })
        .detach();
        let name = name_input(cx);
        let port = cx.new(|cx| Input::new("together-port-hint", cx).name("together-port"));
        let kept = Hub::global(cx).settings.read(cx).session_port().to_string();
        port.update(cx, |input, cx| input.set_text(kept, cx));
        let public = cx.new(|cx| Input::new("together-public", cx));
        cx.observe(&port, |this: &mut Self, _, cx| {
            let port = this.port(cx);
            if this.refused.is_some() && port.is_some() && port != this.refused {
                this.ask_router(cx);
            }
            cx.notify();
        })
        .detach();
        for input in [&name, &public] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        Self {
            together,
            name,
            internet: false,
            public,
            port,
            refused: None,
            sent: false,
            people: USUAL_PEOPLE,
            control: TogetherControl::default(),
            network: None,
            focus: ModalFocus::new(cx),
        }
    }

    /// The port typed, when a session can have it.
    fn port(&self, cx: &App) -> Option<u16> {
        let port = self.port.read(cx).text().trim().parse().ok()?;
        SESSION_PORTS.contains(&port).then_some(port)
    }

    /// Whether the address of the router has to be typed, since the router cannot be asked.
    fn by_hand(&self, cx: &App) -> bool {
        match self.together.read(cx).doorway() {
            Doorway::Unasked | Doorway::Asking => false,
            Doorway::To(Beyond::Internet(_) | Beyond::Provider) => false,
            Doorway::To(Beyond::Router | Beyond::Nothing) => true,
            // A VPN can send a port on as well as a router, but nothing reaches this computer alone.
            Doorway::Shut(RouterError::NoRouter) => self
                .network
                .is_some_and(|network| !network.ip().is_loopback()),
            Doorway::Shut(_) => true,
        }
    }

    /// What a session is opened with, once all of it is there and the network still is.
    fn ready(&self, cx: &App) -> Option<Opening> {
        let together = self.together.read(cx);
        let address = self.network?;
        let mut networks = together.networks().iter();
        networks.find(|known| known.address == address)?;
        let internet = match (self.internet, together.doorway()) {
            (false, _) => None,
            (true, Doorway::To(Beyond::Internet(_))) => Some(Internet::ByRouter),
            (true, _) if self.by_hand(cx) => {
                let public = PublicAddr::parse(self.public.read(cx).text())?;
                Some(Internet::ByHand(public))
            }
            (true, _) => return None,
        };
        let opening = Opening {
            address,
            port: self.port(cx)?,
            internet,
            name: PersonName::new(self.name.read(cx).text())?,
            people: self.people,
            control: self.control,
        };
        (together.obstacle(cx).is_none() && !together.opening()).then_some(opening)
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(opening) = self.ready(cx) else {
            return;
        };
        self.focus.release(window, cx);
        self.sent = true;
        let settings = Hub::global(cx).settings.clone();
        settings.update(cx, |settings, cx| {
            settings.set_session_port(opening.port, cx)
        });
        self.together.update(cx, |together, cx| {
            together.show(None, cx);
            together.open(opening, cx);
        });
        window.dispatch_action(Box::new(ShowMembers), cx);
    }

    /// Forgets what is chosen anew for each session.
    fn forget(&mut self) {
        self.network = None;
        self.internet = false;
    }

    /// Asks the router of the network chosen, when friends come across the internet.
    fn ask_router(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        let network = self.network.filter(|_| self.internet);
        self.together
            .update(cx, |together, cx| together.ask_router(network, cx));
    }

    /// How many people the session takes, stepped one at a time within its bounds.
    fn people_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let step = |wanted: Option<usize>| wanted.filter(|wanted| PEOPLE.contains(wanted));
        let count = |people: &usize| SharedString::from(people.to_string());
        let stepper = Stepper::new(
            Label::new(count(&self.people))
                .steady([count(PEOPLE.start()), count(PEOPLE.end())])
                .spoken("together-people-count"),
            [
                (
                    "together-people-fewer",
                    t!("together-people-fewer"),
                    step(self.people.checked_sub(1)),
                ),
                (
                    "together-people-more",
                    t!("together-people-more"),
                    step(self.people.checked_add(1)),
                ),
            ],
        )
        .group("together-people-most", t!("together-people-most"))
        .on_step(cx.listener(|this, people: &usize, _, cx| {
            this.people = *people;
            cx.notify();
        }));
        choice(t!("together-people-most"), stepper)
    }

    fn control_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        choice(
            t!("together-control"),
            control_bar(
                "together-start-control",
                self.control,
                cx.listener(|this, control: &TogetherControl, _, cx| {
                    this.control = *control;
                    cx.notify();
                }),
            ),
        )
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.release(window, cx);
        self.forget();
        self.ask_router(cx);
        self.together
            .update(cx, |together, cx| together.show(None, cx));
    }

    /// Whether friends may come across the internet, what their way here is, and what it shows.
    fn internet_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let internet = self.internet;
        let switch = Switch::new("together-internet", internet)
            .name(t!("together-internet"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.internet = !internet;
                this.ask_router(cx);
                cx.notify();
            }));
        let mut rows = vec![choice(t!("together-internet"), switch).into_any_element()];
        if !internet {
            rows.push(
                quiet("together-internet-off", t!("together-internet-off"), cx).into_any_element(),
            );
            return rows;
        }
        rows.push(
            quiet("together-internet-risk", t!("together-internet-risk"), cx).into_any_element(),
        );
        // As text: a number would be written with a thousands separator.
        let port = self.port.read(cx).text().trim().to_owned();
        let (said, bad) = match self.together.read(cx).doorway() {
            Doorway::Unasked => (t!("together-internet-network"), false),
            Doorway::Asking => (t!("together-router-asking"), false),
            Doorway::To(beyond) => match beyond {
                Beyond::Internet(_) => (t!("together-router-ready", port = port.as_str()), false),
                Beyond::Provider => (t!("together-router-provider"), true),
                Beyond::Router => (t!("together-router-behind"), true),
                Beyond::Nothing => (t!("together-router-offline"), true),
            },
            Doorway::Shut(error) => match error {
                RouterError::NoRouter => (t!("together-router-none"), true),
                RouterError::Silent => (t!("together-router-silent"), true),
                RouterError::Refused => (t!("together-router-refused", port = port.as_str()), true),
                RouterError::Taken => (t!("together-router-taken", port = port.as_str()), true),
            },
        };
        let theme = *cx.theme();
        rows.push(
            Label::new(said)
                .status("together-router")
                .text_color(match bad {
                    true => theme.foreground,
                    false => theme.muted_foreground,
                })
                .into_any_element(),
        );
        let Some(network) = self.network.filter(|_| self.by_hand(cx)) else {
            return rows;
        };
        let address = network.ip().to_string();
        let steps = t!("together-internet-steps", port = port, address = address);
        let typed = self.public.read(cx).text();
        let wrong = !typed.trim().is_empty() && PublicAddr::parse(typed).is_none();
        rows.extend([
            quiet("together-internet-steps", steps, cx).into_any_element(),
            Field::new(&self.public, cx)
                .label(t!("together-public"))
                .note(t!("together-public-note"))
                .error(wrong.then(|| t!("together-public-invalid")))
                .into_any_element(),
        ]);
        rows
    }

    /// One network of this computer. The whole row is the choice, so its mark stays silent.
    fn network(
        &self,
        place: usize,
        count: usize,
        network: &PrivateNetwork,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let address = network.address;
        let selected = self.network == Some(address);
        let name = match network.kind {
            NetworkKind::Loopback => t!("together-this-computer"),
            _ => SharedString::from(network.name.clone()),
        };
        let ip = address.ip().to_string();
        let detail = match network.kind {
            NetworkKind::Local => t!("together-network-local", address = ip),
            NetworkKind::Shared => t!("together-network-shared", address = ip),
            NetworkKind::Unique => t!("together-network-unique", address = ip),
            NetworkKind::Loopback => t!("together-network-loopback", address = ip),
        };
        div()
            .id(("together-network", place))
            .role(Role::RadioButton)
            .aria_label(name.clone())
            .aria_description(detail.clone())
            .aria_toggled(Toggled::from(selected))
            .aria_position_in_set(place + 1)
            .aria_size_of_set(count)
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .min_h(theme.metrics.control)
            .px_2()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(|this| this.bg(theme.secondary_hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.network = Some(address);
                this.ask_router(cx);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .line_height(relative(LEADING))
                            .child(ClippedText::new("name", name)),
                    )
                    .child(
                        div()
                            .truncate()
                            .line_height(relative(LEADING))
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground)
                            .child(ClippedText::new("detail", detail)),
                    ),
            )
            .child(Radio::new(("together-network-mark", place), selected).silent())
            .into_any_element()
    }
}

impl Overlay for TogetherStart {
    fn open(&self, _: &Window, cx: &App) -> bool {
        self.together.read(cx).dialog() == Some(TogetherDialog::Start)
    }
}

impl Render for TogetherStart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let together = self.together.read(cx);
        if together.dialog() != Some(TogetherDialog::Start) {
            self.focus.leave(window, cx);
            return div().into_any_element();
        }
        let obstacle = together.obstacle(cx);
        let networks = together.networks().to_vec();
        let target = self.name.read(cx).focus_handle(cx);
        self.focus.enter_with(&target, window, cx);

        let theme = *cx.theme();
        let ready = self.ready(cx).is_some();
        let count = networks.len();
        let rows: Vec<_> = networks
            .iter()
            .enumerate()
            .map(|(place, network)| self.network(place, count, network, cx))
            .collect();
        let networks = div()
            .id("together-networks")
            .role(Role::RadioGroup)
            .aria_label(t!("together-network"))
            .flex()
            .flex_col()
            .gap_1()
            .child(Label::new(t!("together-network")).eyebrow())
            .child(quiet(
                "together-network-note",
                t!("together-network-note"),
                cx,
            ))
            .children(rows)
            .when(count == 0, |this| {
                this.child(
                    Label::new(t!("together-network-none"))
                        .spoken("together-network-none")
                        .text_color(theme.muted_foreground),
                )
            });
        let form = Form::new("together-start-form")
            .field(
                Field::new(&self.name, cx)
                    .label(t!("together-name"))
                    .note(t!("together-name-note")),
            )
            .child(self.people_row(cx))
            .child(self.control_row(cx))
            .child(networks)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(self.internet_rows(cx)),
            )
            .field(
                Field::new(&self.port, cx)
                    .label(t!("together-port"))
                    .note(match cfg!(target_os = "windows") {
                        true => t!("together-port-note-windows"),
                        false => t!("together-port-note"),
                    })
                    .error(self.port(cx).is_none().then(|| t!("together-port-invalid"))),
            )
            .child(quiet("together-sites-note", t!("together-sites-note"), cx))
            .on_submit(cx.listener(|this, _, window, cx| this.start(window, cx)))
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)));

        Modal::new("together-start", t!("together-start-title"))
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .detail(t!("together-start-detail"))
            .children(obstacle.map(|obstacle| warning(obstacle, cx)))
            .child(form)
            .action(
                Button::new("cancel-together-start")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .action(
                Button::new("confirm-together-start")
                    .primary()
                    .disabled(!ready)
                    .label(t!("together-start-confirm"))
                    .on_click(cx.listener(|this, _, window, cx| this.start(window, cx))),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.start(window, cx)))
            .into_any_element()
    }
}

/// Takes the link of a session to join, pasted or typed. The field hides it like a password,
/// which it is.
pub(crate) struct TogetherJoin {
    together: Entity<Together>,
    name: Entity<Input>,
    link: Entity<Input>,
    focus: ModalFocus,
}

impl TogetherJoin {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let together = Hub::global(cx).together.clone();
        cx.observe(&together, |_, _, cx| cx.notify()).detach();
        let name = name_input(cx);
        let link = cx.new(|cx| Input::new("together-link", cx).masked());
        for input in [&name, &link] {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        Self {
            together,
            name,
            link,
            focus: ModalFocus::new(cx),
        }
    }

    /// What the field holds, read as a link, or `None` while it is empty.
    fn wanted(&self, cx: &App) -> Option<Result<TogetherLink, LinkError>> {
        let text = self.link.read(cx).text().trim();
        (!text.is_empty()).then(|| TogetherLink::parse(text))
    }

    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = PersonName::new(self.name.read(cx).text());
        let (Some(Ok(link)), Some(name)) = (self.wanted(cx), name) else {
            return;
        };
        if self.together.read(cx).obstacle(cx).is_some() {
            return;
        }
        self.close(window, cx);
        self.together
            .update(cx, |together, cx| together.join(link, name, cx));
        window.dispatch_action(Box::new(ShowMembers), cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.release(window, cx);
        self.link.update(cx, |input, cx| input.set_text("", cx));
        self.together
            .update(cx, |together, cx| together.show(None, cx));
    }
}

impl Overlay for TogetherJoin {
    fn open(&self, _: &Window, cx: &App) -> bool {
        self.together.read(cx).dialog() == Some(TogetherDialog::Join)
    }
}

impl Render for TogetherJoin {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let together = self.together.read(cx);
        if together.dialog() != Some(TogetherDialog::Join) {
            if self.focus.leave(window, cx) {
                let link = self.link.clone();
                window.defer(cx, move |_, cx| {
                    link.update(cx, |input, cx| input.set_text("", cx))
                });
            }
            return div().into_any_element();
        }
        let obstacle = together.obstacle(cx);
        let target = self.name.read(cx).focus_handle(cx);
        self.focus.enter_with(&target, window, cx);

        let theme = *cx.theme();
        let wanted = self.wanted(cx);
        let public = matches!(&wanted, Some(Ok(link)) if link.is_public());
        let named = PersonName::new(self.name.read(cx).text()).is_some();
        let ready = matches!(wanted, Some(Ok(_))) && named && obstacle.is_none();
        let error = wanted.and_then(Result::err).map(|error| match error {
            LinkError::NotALink => t!("together-link-foreign"),
            LinkError::Broken => t!("together-link-broken"),
            LinkError::OtherVersion => t!("together-link-version"),
            LinkError::PublicAddress => t!("together-link-public"),
        });
        let link = self.link.clone();
        let paste = Button::new("together-paste")
            .secondary()
            .h(theme.metrics.field)
            .icon("icons/clipboard-paste.svg")
            .label(t!("common-paste"))
            .on_click(move |_, window, cx| {
                let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
                    return;
                };
                link.update(cx, |input, cx| {
                    input.set_text(single_line(text.trim()), cx);
                    input.focus(window, cx);
                });
            });
        let form = Form::new("together-join-form")
            .field(
                Field::new(&self.name, cx)
                    .label(t!("together-name"))
                    .note(t!("together-name-note")),
            )
            .field(
                Field::new(&self.link, cx)
                    .label(t!("together-link"))
                    .end(paste)
                    .error(error),
            )
            .when(public, |this| {
                this.child(quiet(
                    "together-join-internet",
                    t!("together-join-internet"),
                    cx,
                ))
            })
            .child(quiet("together-join-note", t!("together-join-note"), cx))
            .child(quiet("together-sites-note", t!("together-sites-note"), cx))
            .on_submit(cx.listener(|this, _, window, cx| this.join(window, cx)))
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)));

        Modal::new("together-join", t!("together-join-title"))
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .detail(t!("together-join-detail"))
            .children(obstacle.map(|obstacle| warning(obstacle, cx)))
            .child(form)
            .action(
                Button::new("cancel-together-join")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .action(
                Button::new("confirm-together-join")
                    .primary()
                    .disabled(!ready)
                    .label(t!("together-join-confirm"))
                    .on_click(cx.listener(|this, _, window, cx| this.join(window, cx))),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.join(window, cx)))
            .into_any_element()
    }
}

/// The link of the session the user hosts, to copy, to replace, and to see when they ask.
pub(crate) struct TogetherInvite {
    together: Entity<Together>,
    /// Whether the user asked to see the link. Forgotten each time the dialog closes.
    revealed: bool,
    focus: ModalFocus,
}

impl TogetherInvite {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let together = Hub::global(cx).together.clone();
        cx.observe(&together, |_, _, cx| cx.notify()).detach();
        Self {
            together,
            revealed: false,
            focus: ModalFocus::new(cx),
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.release(window, cx);
        self.revealed = false;
        self.together
            .update(cx, |together, cx| together.show(None, cx));
    }
}

impl Overlay for TogetherInvite {
    fn open(&self, _: &Window, cx: &App) -> bool {
        self.together.read(cx).dialog() == Some(TogetherDialog::Link)
    }
}

impl Render for TogetherInvite {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let together = self.together.read(cx);
        if together.dialog() != Some(TogetherDialog::Link) {
            self.focus.leave(window, cx);
            self.revealed = false;
            return div().into_any_element();
        }
        let open = together.link_open();
        let shut_out = together.shut_out();
        let link = together
            .link()
            .filter(|_| self.revealed)
            .map(|link| SharedString::from(link.to_string()));
        self.focus.enter(window, cx);

        let theme = *cx.theme();
        let state = match open {
            true => t!("together-link-open"),
            false => t!("together-link-expired"),
        };
        let (renewing, copying) = (self.together.clone(), self.together.clone());
        let opening = self.together.clone();
        Modal::new("together-link", t!("together-link-title"))
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .detail(t!("together-link-detail"))
            .child(Label::new(state).status("together-link-state"))
            .children(link.map(|link| {
                div()
                    .id("together-link-text")
                    .role(Role::Label)
                    .aria_label(t!("together-link"))
                    .aria_value(link.clone())
                    .p_2()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .text_size(theme.text(Text::Small))
                    .child(link)
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("together-link-show")
                            .outline()
                            .small()
                            .label(match self.revealed {
                                true => t!("together-link-hide"),
                                false => t!("together-link-show"),
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.revealed = !this.revealed;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("together-link-renew")
                            .outline()
                            .small()
                            .icon("icons/refresh-cw.svg")
                            .label(t!("together-link-renew"))
                            .on_click(move |_, _, cx| {
                                renewing.update(cx, |together, cx| together.renew_link(cx))
                            }),
                    ),
            )
            .child(quiet("together-link-note", t!("together-link-note"), cx))
            .children(shut_out.then(|| {
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .child(
                        Label::new(t!("together-firewall-closed"))
                            .status("together-firewall")
                            .text_color(theme.danger),
                    )
                    .child(
                        Button::new("together-firewall-open")
                            .outline()
                            .small()
                            .label(t!("together-firewall-open"))
                            .on_click(move |_, _, cx| {
                                opening.update(cx, |together, cx| together.open_firewall(cx))
                            }),
                    )
            }))
            .action(
                Button::new("copy-together-link")
                    .ghost()
                    .icon("icons/copy.svg")
                    .label(t!("together-link-copy"))
                    .disabled(!open)
                    .on_click(move |_, _, cx| copy_link(&copying, cx)),
            )
            .action(
                Button::new("close-together-link")
                    .primary()
                    .label(t!("together-invite-close"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element()
    }
}

/// The items of the player bar's Session button: opening or joining a session, or what to do with
/// the one that is on.
pub(crate) fn menu_items(together: &Entity<Together>, cx: &App) -> Vec<MenuItem> {
    let state = together.read(cx);
    let show = |id: &'static str, label, icon: &'static str, dialog| {
        let together = together.clone();
        MenuItem::new(id, label)
            .icon(icon)
            .on_click(move |_, _, cx| {
                together.update(cx, |together, cx| together.show(Some(dialog), cx))
            })
    };
    let leave = |label| {
        let together = together.clone();
        MenuItem::new("together-leave", label)
            .icon("icons/log-out.svg")
            .on_click(move |_, _, cx| together.update(cx, |together, cx| together.leave(cx)))
    };
    let panel = MenuItem::new("together-people", t!("together-people"))
        .icon("icons/user.svg")
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowMembers), cx));
    match state.party() {
        None => vec![
            show(
                "together-start",
                t!("together-start"),
                ICON,
                TogetherDialog::Start,
            )
            .when(state.opening(), MenuItem::disabled),
            show(
                "together-join",
                t!("together-join"),
                "icons/link.svg",
                TogetherDialog::Join,
            )
            .when(state.opening(), MenuItem::disabled),
        ],
        Some(Party::Hosting { .. }) => vec![
            panel,
            show(
                "together-link",
                t!("together-link-menu"),
                "icons/link.svg",
                TogetherDialog::Link,
            ),
            leave(t!("together-end")),
        ],
        Some(Party::Visiting { .. }) => vec![panel, leave(t!("together-leave"))],
    }
}

/// The session that is on, for the Members panel: what it follows, who decides about pauses and
/// who is in it. `None` while there is none.
pub(crate) fn panel(
    together: &Entity<Together>,
    window: &Window,
    cx: &App,
) -> Option<[AnyElement; 3]> {
    let state = together.read(cx);
    let action = |id, icon, label| Button::new(id).ghost().small().icon(icon).label(label);
    let leave = |label| {
        let together = together.clone();
        action("together-panel-leave", "icons/log-out.svg", label)
            .on_click(move |_, _, cx| together.update(cx, |together, cx| together.leave(cx)))
    };
    let (faces, status, actions, rules, rows) = match state.party()? {
        Party::Hosting {
            name,
            people,
            shown,
            control,
        } => {
            let linked = together.clone();
            let actions = vec![
                action(
                    "together-panel-link",
                    "icons/link.svg",
                    t!("together-link-menu"),
                )
                .on_click(move |_, _, cx| {
                    linked.update(cx, |together, cx| {
                        together.show(Some(TogetherDialog::Link), cx)
                    })
                }),
                leave(t!("together-end")),
            ];
            let count = people.len() + 1;
            let host = Row::new("together-host", name.as_str(), (0, count))
                .you()
                .host();
            let guests = people
                .iter()
                .enumerate()
                .map(|(place, person)| guest_row(person, shown, (place + 1, count), together));
            let mut faces: Vec<SharedString> = vec![name.as_str().to_owned().into()];
            let inside = people.iter().filter(|person| person.place != Place::Asking);
            faces.extend(inside.map(|person| person.name.as_str().to_owned().into()));
            let rows: Vec<Row> = std::iter::once(host).chain(guests).collect();
            let ruled = together.clone();
            let rules = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(quiet("together-control-label", t!("together-control"), cx))
                .child(
                    control_bar("together-panel-control", control, move |control, _, cx| {
                        ruled.update(cx, |together, cx| together.set_control(*control, cx))
                    })
                    .name(t!("together-control")),
                );
            (
                faces,
                shown_text(shown),
                actions,
                rules.into_any_element(),
                rows,
            )
        }
        Party::Visiting {
            name,
            visit,
            standing,
            asking,
        } => {
            let mut actions = Vec::new();
            let followed = matches!(visit, Visit::In { now: Some(_), .. });
            if followed && matches!(standing, Standing::OnTheirOwn | Standing::Adjusting) && !asking
            {
                let together = together.clone();
                actions.push(
                    action(
                        "together-panel-bring",
                        "icons/users-round-collaboration.svg",
                        t!("together-bring"),
                    )
                    .on_click(move |_, _, cx| {
                        together.update(cx, |together, cx| together.bring_everyone(cx))
                    }),
                );
            }
            if followed && matches!(standing, Standing::OnTheirOwn | Standing::NoControl) {
                let together = together.clone();
                actions.push(
                    action(
                        "together-panel-catch-up",
                        "icons/skip-forward.svg",
                        t!("together-catch-up"),
                    )
                    .on_click(move |_, _, cx| {
                        together.update(cx, |together, cx| together.catch_up(cx))
                    }),
                );
            }
            actions.push(leave(t!("together-leave")));
            let you = |place| Row::new("together-you", name.as_str(), place).you();
            let (faces, rows) = match visit {
                Visit::In { host, .. } => (
                    vec![
                        host.as_str().to_owned().into(),
                        name.as_str().to_owned().into(),
                    ],
                    vec![
                        Row::new("together-host", host.as_str(), (0, 2)).host(),
                        you((1, 2)),
                    ],
                ),
                _ => (vec![name.as_str().to_owned().into()], vec![you((0, 1))]),
            };
            let rules = match visit {
                Visit::In { control, .. } => {
                    let text = match control {
                        TogetherControl::Ask => t!("together-guest-asks"),
                        TogetherControl::Anyone => t!("together-guest-may"),
                    };
                    quiet("together-guest-rule", text, cx).into_any_element()
                }
                _ => div().into_any_element(),
            };
            let status = match (visit, asking) {
                (
                    Visit::In {
                        control: TogetherControl::Ask,
                        ..
                    },
                    true,
                ) => t!("together-wish-sent"),
                (Visit::In { .. }, true) => t!("together-wish-granted"),
                _ => visit_text(visit, standing),
            };
            (faces, status, actions, rules, rows)
        }
    };
    let rows: Vec<_> = rows.into_iter().map(|row| row.draw(cx)).collect();
    Some([
        members::summary(&faces, status, actions, window, cx).into_any_element(),
        div()
            .flex_none()
            .p_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(rules)
            .into_any_element(),
        members::roster(rows, cx).into_any_element(),
    ])
}

/// The two answers to who decides when a guest pauses or moves.
fn control_bar(
    id: &'static str,
    chosen: TogetherControl,
    pick: impl Fn(&TogetherControl, &mut Window, &mut App) + 'static,
) -> TabBar {
    let options = [
        (TogetherControl::Ask, t!("together-control-ask")),
        (TogetherControl::Anyone, t!("together-control-anyone")),
    ];
    TabBar::segmented(id, options, chosen, pick)
}

/// A line of the start dialog: what is chosen, and its control at the end.
fn choice(label: SharedString, control: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(Label::new(label))
        .child(control)
}

/// What someone wishes for everyone, with its time.
fn wish_text(wish: WishKind, time: SharedString) -> SharedString {
    match wish {
        WishKind::Pause => t!("together-wants-pause", time = time.as_ref()),
        WishKind::Resume => t!("together-wants-resume", time = time.as_ref()),
        WishKind::Move => t!("together-wants-move", time = time.as_ref()),
        WishKind::MoveAndPause => t!("together-wants-move-and-pause", time = time.as_ref()),
    }
}

/// Someone who asks to join or wishes something for everyone, with the two answers, or who is in,
/// with how they follow and the way to send them out.
fn guest_row(
    person: &Person,
    shown: &Shown,
    place: (usize, usize),
    together: &Entity<Together>,
) -> Row {
    type Act = fn(&mut Together, GuestId, &mut Context<Together>);
    let id = person.id;
    let name = person.name.as_str();
    let button = |kind: &'static str, label, spoken: SharedString, act: Act| {
        let together = together.clone();
        Button::new((kind, id.get()))
            .small()
            .label(label)
            .name(spoken)
            .on_click(move |_, _, cx| together.update(cx, |together, cx| act(together, id, cx)))
    };
    let row = Row::new(("together-guest", id.get()), name, place);
    match person.place {
        Place::Asking => row.detail(t!("together-asking")).actions(vec![
            button(
                "together-refuse",
                t!("together-refuse"),
                t!("together-refuse-person", name = name),
                |together, id, _| together.refuse(id),
            )
            .ghost(),
            button(
                "together-accept",
                t!("together-accept"),
                t!("together-accept-person", name = name),
                Together::accept,
            )
            .primary(),
        ]),
        Place::In(standing) => {
            let remove = button(
                "together-remove",
                t!("together-remove"),
                t!("together-remove-person", name = name),
                Together::remove,
            );
            let Some(wish) = &person.wish else {
                return row.detail(standing_text(standing)).actions(vec![remove]);
            };
            let (wish, moment) = (wish.id, &wish.moment);
            // Someone who plays on goes on being further.
            let time = clock(moment.position_at(Instant::now()));
            let answer = |kind: &'static str, label, spoken: SharedString, yes: bool| {
                let together = together.clone();
                Button::new((kind, id.get()))
                    .small()
                    .label(label)
                    .name(spoken)
                    .on_click(move |_, _, cx| {
                        together.update(cx, |together, cx| together.answer(id, wish, yes, cx))
                    })
            };
            row.detail(wish_text(WishKind::of(moment, shown), time))
                .actions(vec![
                    remove.ghost(),
                    answer(
                        "together-wish-refuse",
                        t!("together-refuse"),
                        t!("together-refuse-person", name = name),
                        false,
                    )
                    .ghost(),
                    answer(
                        "together-wish-accept",
                        t!("together-wish-accept"),
                        t!("together-wish-accept-person", name = name),
                        true,
                    )
                    .primary(),
                ])
        }
    }
}

/// One person of the session in the Members panel.
struct Row {
    id: gpui::ElementId,
    name: SharedString,
    place: (usize, usize),
    you: bool,
    host: bool,
    detail: Option<SharedString>,
    actions: Vec<Button>,
}

impl Row {
    fn new(id: impl Into<gpui::ElementId>, name: &str, place: (usize, usize)) -> Self {
        Self {
            id: id.into(),
            name: SharedString::from(name.to_owned()),
            place,
            you: false,
            host: false,
            detail: None,
            actions: Vec::new(),
        }
    }

    fn you(mut self) -> Self {
        self.you = true;
        self
    }

    fn host(mut self) -> Self {
        self.host = true;
        self
    }

    fn detail(mut self, detail: SharedString) -> Self {
        self.detail = Some(detail);
        self
    }

    fn actions(mut self, actions: Vec<Button>) -> Self {
        self.actions = actions;
        self
    }

    fn draw(self, cx: &App) -> AnyElement {
        let theme = *cx.theme();
        let (position, count) = self.place;
        let shown = match self.you {
            true => t!("together-you", name = self.name.as_ref()),
            false => self.name.clone(),
        };
        let face = faces::face(self.name.as_ref(), theme.metrics.control_small);
        // Two answers take a line of their own: a name has to be read whole before one is given.
        let (under, beside) = match self.actions.len() > 1 {
            true => (self.actions, Vec::new()),
            false => (Vec::new(), self.actions),
        };
        div()
            .id(self.id)
            .role(Role::ListItem)
            .aria_label(shown.clone())
            .when_some(self.detail.clone(), |this, detail| {
                this.aria_description(detail)
            })
            .aria_position_in_set(position + 1)
            .aria_size_of_set(count)
            .flex()
            .items_center()
            .gap_2()
            .min_h(theme.metrics.row)
            .px_2()
            .rounded(theme.radius)
            .child(face)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(ClippedText::new("name", shown)))
                    .children(self.detail.map(|detail| {
                        let line = div()
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground);
                        // A question is read whole too, its time included.
                        match under.is_empty() {
                            true => line.truncate().child(ClippedText::new("detail", detail)),
                            false => line.child(detail),
                        }
                    }))
                    .when(!under.is_empty(), |this| {
                        this.child(div().flex().flex_wrap().gap_1().pt_1().children(under))
                    }),
            )
            .when(self.host, |this| {
                this.child(faces::badge(
                    ("together-host-badge", position),
                    t!("together-host"),
                    &theme,
                ))
            })
            .children(beside)
            .into_any_element()
    }
}

fn copy_link(together: &Entity<Together>, cx: &mut App) {
    if let Some(link) = together.read(cx).link() {
        copy_text(link.as_str(), "toast-link-copied", cx);
    }
}

/// The field for what the user wants to be called. It keeps what was typed until the app closes
/// and proposes nothing: a Jellyfin or system name would say more than they chose to.
fn name_input<V: 'static>(cx: &mut Context<V>) -> Entity<Input> {
    cx.new(|cx| Input::new("together-name-hint", cx).name("together-name"))
}

/// A muted line of explanation in a dialog.
fn quiet(id: &'static str, text: SharedString, cx: &App) -> impl IntoElement {
    Label::new(text)
        .spoken(id)
        .text_color(cx.theme().muted_foreground)
}

/// What has to be set up first, at the top of a dialog.
fn warning(obstacle: Obstacle, cx: &App) -> impl IntoElement {
    let text = match obstacle {
        Obstacle::NoJellyfin => t!("together-needs-jellyfin"),
        Obstacle::NoUser => t!("together-needs-user"),
    };
    Label::new(text)
        .status("together-obstacle")
        .text_color(cx.theme().danger)
}

/// What the host shares now, in words.
fn shown_text(shown: &Shown) -> SharedString {
    match shown {
        Shown::Nothing => t!("together-shares-nothing"),
        Shown::Unrecognized => t!("together-shares-unrecognized"),
        Shown::Unreadable => t!("together-jellyfin-silent"),
        Shown::Playing(moment) => t!(
            "together-shares",
            episode = episode_text(&moment.episode).to_string()
        ),
    }
}

/// Where the user is with the session of someone else, in words.
fn visit_text(visit: &Visit, standing: Standing) -> SharedString {
    match visit {
        Visit::Connecting | Visit::Over(_) => t!("together-connecting"),
        Visit::Waiting => t!("together-waiting"),
        Visit::ComingBack => t!("together-reconnecting"),
        Visit::In { now: None, .. } => t!("together-host-nothing"),
        Visit::In {
            now: Some(moment), ..
        } => {
            let episode = episode_text(&moment.episode).to_string();
            match standing {
                Standing::InStep => t!("together-in-step", episode = episode),
                Standing::Adjusting => t!("together-adjusting", episode = episode),
                Standing::OnTheirOwn => t!("together-on-your-own", episode = episode),
                Standing::OtherEpisode => t!("together-other-episode", episode = episode),
                Standing::NothingPlaying => t!("together-open-episode", episode = episode),
                Standing::NoControl => t!("together-no-control", episode = episode),
            }
        }
    }
}

/// How a guest follows, in words for the host.
fn standing_text(standing: Standing) -> SharedString {
    match standing {
        Standing::InStep => t!("together-guest-in-step"),
        Standing::Adjusting => t!("together-guest-adjusting"),
        Standing::OnTheirOwn => t!("together-guest-on-their-own"),
        Standing::OtherEpisode => t!("together-guest-other-episode"),
        Standing::NothingPlaying => t!("together-guest-nothing"),
        Standing::NoControl => t!("together-guest-no-control"),
    }
}

/// An episode by its title and numbers.
fn episode_text(episode: &SharedEpisode) -> SharedString {
    let title = episode
        .title()
        .map_or_else(|| t!("together-untitled"), |title| title.to_owned().into());
    match episode.is_movie() {
        true => title,
        false => t!(
            "together-episode",
            title = title.as_ref(),
            season = episode.season().to_string(),
            episode = episode.number().to_string(),
        ),
    }
}
