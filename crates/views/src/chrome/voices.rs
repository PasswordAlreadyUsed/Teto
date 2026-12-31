//! The Voice actors panel of the right sidebar: who gives their voice to the characters of the
//! anime on show, in the language it is watched in or another one. `state::Voices` answers
//! everything, and this only draws it.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{Context, Entity, Render, SharedString, Window, div};
use i18n::t;
use state::{Casting, Hub, VoiceActor, VoiceLanguage, Voices, VoicesState, open_page};
use ui::{ActiveTheme as _, Avatar, Button, Glowing as _, Label, Spinner, TabBar, Text, snapped};

use super::Chrome;
use crate::shared::person_row::person_row;

/// A name, and so the same in every language.
const DUBS_SITE: &str = "Anime News Network";

pub(crate) struct VoicesPanel {
    voices: Entity<Voices>,
}

impl VoicesPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let voices = Hub::global(cx).voices.clone();
        cx.observe(&voices, |_, _, cx| cx.notify()).detach();
        // the player bar may cover more or less of the foot
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        Self { voices }
    }

    /// The language shown: the original one, or the one watched when it is another.
    fn languages(&self, casting: &Casting, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = *cx.theme();
        let name = |language: VoiceLanguage| {
            let name = i18n::lookup(&format!("language-{}", language.code()), None);
            match language == casting.original {
                true => t!("voices-original", language = name.as_ref()),
                false => name,
            }
        };
        let options: Vec<_> = casting
            .offered
            .iter()
            .map(|language| (*language, name(*language)))
            .collect();
        let place = casting
            .offered
            .iter()
            .position(|language| *language == casting.language);
        let voices = self.voices.clone();
        let small = || {
            div()
                .text_size(theme.text(Text::Small))
                .text_color(theme.muted_foreground)
        };
        let choice = match options.len() {
            0 | 1 => small()
                .child(Label::new(name(casting.language)).spoken("voices-language"))
                .into_any_element(),
            // The column would stretch the bar to its full width.
            _ => div()
                .flex()
                .child(
                    TabBar::segmented(
                        "voices-languages",
                        options,
                        casting.language,
                        move |language: &VoiceLanguage, _, cx| {
                            let language = *language;
                            voices.update(cx, |voices, cx| voices.pick(language, cx));
                        },
                    )
                    .name(t!("voices-language"))
                    .reveal(place)
                    .max_w_full(),
                )
                .into_any_element(),
        };
        let missing = casting.missing.map(|language| {
            let language = i18n::lookup(&format!("language-{}", language.code()), None);
            t!("voices-missing", language = language.as_ref())
        });
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_2()
            .min_w_0()
            .px_4()
            .pb_2()
            .child(choice)
            .children(missing.map(|text| small().child(Label::new(text).status("voices-missing"))))
    }

    /// One voice actor, over the characters they play. A press opens their page.
    fn row(
        &self,
        actor: &VoiceActor,
        (place, count): (usize, usize),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = *cx.theme();
        let characters = SharedString::from(actor.characters.join(", "));
        let page = actor.page.clone();
        person_row(("voice", actor.id as usize), cx)
            .role(Role::ListItem)
            .aria_label(t!(
                "voices-row",
                name = actor.name.as_str(),
                characters = characters.as_ref()
            ))
            .aria_position_in_set(place + 1)
            .aria_size_of_set(count)
            .cursor_pointer()
            .on_click(move |event, _, cx| open_page(&page, event.modifiers().secondary(cx)))
            .child(
                Avatar::new(actor.portrait.clone())
                    .size(theme.metrics.control)
                    .fallback("icons/user-round.svg"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .child(ui::ClippedText::new("name", actor.name.clone())),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground)
                            .child(ui::ClippedText::new("characters", characters)),
                    ),
            )
            .glowed(theme.secondary_hover)
    }

    /// What ends the names: the page with the whole cast, which may have more of them.
    fn more(&self, page: String) -> impl IntoElement + use<> {
        div().flex().flex_none().py_1().child(
            Button::new("voices-more")
                .ghost()
                .small()
                .trailing("icons/external-link.svg")
                .label(t!("voices-more"))
                .on_click(move |event, _, cx| open_page(&page, event.modifiers().secondary(cx))),
        )
    }

    /// Where the dubs come from, with a link to the page of the anime there.
    fn source(&self, page: String) -> impl IntoElement + use<> {
        div().flex().flex_none().px_2().py_1().child(
            Button::new("voices-source")
                .ghost()
                .small()
                .icon("icons/external-link.svg")
                .label(DUBS_SITE)
                .name(t!("voices-source", site = DUBS_SITE))
                .tooltip(t!("voices-source", site = DUBS_SITE))
                .on_click(move |event, _, cx| open_page(&page, event.modifiers().secondary(cx))),
        )
    }
}

impl Render for VoicesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        // What the player bar covers of the foot, which everything here has to end above.
        let under = Chrome::sidebar_bottom(cx);
        let voices = self.voices.read(cx);
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .h(snapped(theme.metrics.header, window))
            .pl_4()
            .pr_2()
            .child(Label::new(t!("voices-title")).eyebrow());
        let anime = voices.shown().map(|cast| {
            div()
                .flex_none()
                .px_4()
                .pb_2()
                .text_size(theme.text(Text::Small))
                .text_color(theme.muted_foreground)
                .child(
                    Label::new(SharedString::from(cast.title.clone()))
                        .spoken("voices-anime")
                        .truncate(),
                )
        });
        let casting = voices.casting();
        let languages = casting.as_ref().map(|casting| self.languages(casting, cx));
        let language = casting.map_or(VoiceLanguage::Japanese, |casting| casting.language);
        let note = |text: SharedString| {
            Label::new(text)
                .vacant()
                .status("voices-note")
                .flex_1()
                .into_any_element()
        };
        let source = match voices.state() {
            VoicesState::Ready(cast) => cast.dubs_page.clone(),
            _ => None,
        };
        let more = source.clone();
        let more = more.or_else(|| voices.shown().and_then(|cast| cast.page()));
        let source = source.map(|page| self.source(page));
        let content = match voices.state() {
            VoicesState::Ready(cast) if cast.of(language).next().is_none() => {
                note(t!("voices-none"))
            }
            VoicesState::Idle => note(t!("voices-idle")),
            VoicesState::Loading => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Spinner::new("voices-loading"))
                .into_any_element(),
            VoicesState::Ready(cast) => {
                let actors: Vec<&VoiceActor> = cast.of(language).collect();
                let rows: Vec<_> = actors
                    .iter()
                    .enumerate()
                    .map(|(place, actor)| self.row(actor, (place, actors.len()), cx))
                    .collect();
                div()
                    // Another language starts at the top of its own list.
                    .id(("voices-list", language as usize))
                    .role(Role::List)
                    .aria_label(t!("voices-title"))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2()
                    .children(rows)
                    .children(more.map(|page| self.more(page)))
                    .child(div().flex_none().h(under))
                    .into_any_element()
            }
            VoicesState::Failed => {
                let voices = self.voices.clone();
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(Label::new(t!("voices-failed")).status("voices-failed"))
                    .child(
                        Button::new("voices-retry")
                            .outline()
                            .small()
                            .label(t!("trouble-retry"))
                            .on_click(move |_, _, cx| {
                                voices.update(cx, |voices, cx| voices.retry(cx));
                            }),
                    )
                    .into_any_element()
            }
        };
        div()
            .id("voices")
            .role(Role::Complementary)
            .aria_label(t!("voices-title"))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(header)
            .children(anime)
            .children(languages)
            .children(source)
            .child(content)
    }
}
