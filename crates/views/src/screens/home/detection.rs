use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, MouseButton, Pixels, SharedString, Stateful,
    StyleRefinement, Window, div, px,
};
use i18n::t;
use state::{
    Detection, DetectionSource, Elsewhere, Pages, PlayState, Poster, Seen, Site, open_page,
};
use ui::{ActiveTheme as _, Artwork, Button, Fact, InfoCard, Label};

/// How wide a poster draws at most, and how tall for that width: the portrait shape the three
/// sites share.
const POSTER_WIDTH: Pixels = px(150.);
const POSTER_RATIO: f32 = 1.48;
/// The gap between two posters.
const POSTER_GAP: Pixels = px(14.);
/// The least room the facts take beside the posters. With less they go under them.
const DETAILS: Pixels = px(300.);

/// How much of a poster that opens a page still shows under the pointer.
const HOVERED: f32 = 0.85;

/// What the button of the card does when it is clicked.
type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One detection of the Detection section: the poster each tracking site holds for it, what was
/// detected and how it was resolved, and the button that corrects it by hand.
#[derive(IntoElement)]
pub(super) struct DetectionCard {
    base: Div,
    id: ElementId,
    detection: Detection,
    /// How wide a poster draws here.
    poster: Pixels,
    /// Where it was detected, whether it plays and whether it counts as watched, when known.
    seen: Option<(DetectionSource, PlayState, bool)>,
    on_correct: Option<Press>,
}

impl DetectionCard {
    /// A card for `detection`, unique on its page by `id`.
    pub(super) fn new(id: impl Into<ElementId>, detection: Detection) -> Self {
        Self {
            base: div(),
            id: id.into(),
            detection,
            poster: POSTER_WIDTH,
            seen: None,
            on_correct: None,
        }
    }

    /// Draws the three posters side by side in `width`, smaller when it is short of room.
    pub(super) fn within(mut self, width: Pixels) -> Self {
        self.poster = ((width - POSTER_GAP * 2.) / 3.).floor().min(POSTER_WIDTH);
        self
    }

    /// Says where the viewing was detected, and what its source knows of its state.
    pub(super) fn seen(mut self, seen: &Seen) -> Self {
        self.seen = Some((seen.source.clone(), seen.state, seen.counted));
        self
    }

    /// Runs `handler` to correct the guess by hand.
    pub(super) fn on_correct(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_correct = Some(Box::new(handler));
        self
    }
}

impl Styled for DetectionCard {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for DetectionCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            mut base,
            id,
            detection,
            poster,
            seen,
            on_correct,
        } = self;
        let theme = *cx.theme();
        let overrides = std::mem::take(base.style());
        let addresses = Addresses::of(&detection);
        let Detection {
            now,
            current,
            links,
            elsewhere,
            ..
        } = detection;

        let title = match now.is_movie {
            true => t!("home-detection-heading-movie", series = now.series.as_str()),
            false => t!(
                "home-detection-heading",
                series = now.series.as_str(),
                season = now.season,
                episode = now.episode,
            ),
        };
        let none = t!("home-detection-none");
        let or_none = |text: Option<String>| -> SharedString {
            text.map_or_else(|| none.clone(), SharedString::from)
        };
        let (source, play, counted) = match seen {
            Some((source, play, counted)) => (Some(source), Some(play), Some(counted)),
            None => (None, None, None),
        };
        let counted = counted.map(|counted| {
            match counted {
                true => t!("home-detection-counted-yes"),
                false => t!("home-detection-counted-no"),
            }
            .to_string()
        });
        let state = match (current, now.paused) {
            (true, _) if play == Some(PlayState::Unknown) => t!("home-detection-state-unknown"),
            (true, _) if play == Some(PlayState::Silent) => t!("home-detection-state-silent"),
            (true, false) => t!("home-detection-state-playing"),
            (true, true) => t!("home-detection-state-paused"),
            (false, _) => t!("home-detection-state-stopped"),
        };
        let kind = match now.is_movie {
            true => t!("home-detection-kind-movie"),
            false => t!("home-detection-kind-episode"),
        };
        let progress = now.progress.map(|share| {
            t!(
                "home-detection-percent",
                percent = (share * 100.).round().clamp(0., 100.) as u32
            )
            .to_string()
        });
        let year = now.year.map(|year| year.to_string());
        let jellyfin = ids([
            ("AniList", now.jellyfin_anilist_id),
            ("AniDB", now.jellyfin_anidb_id),
        ]);
        let retained = [
            ("mal", "MAL", now.mal_id, addresses.mal.clone()),
            (
                "anilist",
                "AniList",
                now.anilist_id,
                addresses.anilist.clone(),
            ),
            ("anidb", "AniDB", now.anidb_id, addresses.anidb.clone()),
            (
                "nautiljon",
                "Nautiljon",
                links.nautiljon.id,
                addresses.nautiljon.clone(),
            ),
        ];

        // Only Jellyfin holds ids of its own; a page has none to show.
        let asks_jellyfin = matches!(source, None | Some(DetectionSource::Jellyfin));
        let source = source.map(|source| source.name().to_owned());
        let mut facts = vec![
            ("source", t!("home-detection-source"), or_none(source)),
            ("state", t!("home-detection-state"), state),
            ("kind", t!("home-detection-kind"), kind),
            ("progress", t!("home-detection-progress"), or_none(progress)),
            ("counted", t!("home-detection-counted"), or_none(counted)),
            ("year", t!("home-detection-year"), or_none(year)),
            (
                "jellyfin",
                t!("home-detection-jellyfin-ids"),
                or_none(jellyfin),
            ),
            (
                "resolved",
                t!("home-detection-resolved"),
                or_none(now.resolved_title.clone()),
            ),
        ];
        facts.retain(|(key, ..)| asks_jellyfin || *key != "jellyfin");
        let retained = retained_ids(
            &id,
            &now.series,
            retained,
            elsewhere,
            facts.len(),
            none.clone(),
        );

        let posters = posters(&id, &now.series, &links, &addresses, poster);
        let details =
            InfoCard::new(title.clone())
                .plain()
                .untitled()
                .spoken(ElementId::from((id.clone(), "details")))
                .gap_2()
                .child(
                    Label::new(title)
                        .title()
                        .heading(ElementId::from((id.clone(), "title")), 2),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .children(facts.into_iter().enumerate().map(
                            |(row, (key, label, value))| {
                                Fact::new(label, value)
                                    .striped(row.is_multiple_of(2))
                                    .spoken(ElementId::from((id.clone(), key)))
                            },
                        ))
                        .child(retained),
                )
                .child(
                    div().flex().px(theme.metrics.pad).child(
                        Button::new(ElementId::from((id, "correct")))
                            .label(t!("home-detection-correct"))
                            .icon("icons/pencil.svg")
                            .small()
                            .outline()
                            .when_some(on_correct, |this, press| this.on_click(press)),
                    ),
                );

        let mut card = base
            .flex()
            .flex_wrap()
            .items_start()
            .gap_6()
            .min_w_0()
            .child(posters)
            .child(div().flex_1().min_w(DETAILS).child(details));
        card.style().refine(&overrides);
        card
    }
}

/// The three posters side by side, each under the name of the site that holds it.
fn posters(
    id: &ElementId,
    series: &str,
    links: &Pages,
    addresses: &Addresses,
    width: Pixels,
) -> AnyElement {
    let sites = [
        (
            "mal",
            t!("home-detection-site-mal"),
            "icons/mal.svg",
            &links.mal,
            &addresses.mal,
        ),
        (
            "anilist",
            t!("home-detection-site-anilist"),
            "icons/anilist.svg",
            &links.anilist,
            &addresses.anilist,
        ),
        (
            "nautiljon",
            t!("home-detection-site-nautiljon"),
            "icons/nautiljon.svg",
            &links.nautiljon.poster,
            &addresses.nautiljon,
        ),
    ];
    div()
        .flex()
        .flex_none()
        .gap(POSTER_GAP)
        .children(sites.into_iter().map(|(key, site, icon, poster, address)| {
            poster_with_name(
                ElementId::from((id.clone(), key)),
                site,
                icon,
                poster,
                address.clone(),
                series,
                width,
            )
        }))
        .into_any_element()
}

/// One poster over the name of its site. A site with no poster, or still looking for it, draws
/// its own mark in the poster's place. With the anime's page on that site known, the poster opens
/// it.
fn poster_with_name(
    id: ElementId,
    site: SharedString,
    icon: &'static str,
    poster: &Poster,
    address: Option<SharedString>,
    series: &str,
    width: Pixels,
) -> AnyElement {
    let artwork = div().id(id.clone()).child(
        Artwork::new(poster.url.clone())
            .size(width)
            .wide(width * POSTER_RATIO)
            .fallback(icon),
    );
    let artwork = match address {
        Some(address) => opens(
            artwork.aria_label(t!(
                "home-detection-open",
                site = site.as_ref(),
                title = series
            )),
            address,
        )
        .hover(|style| style.opacity(HOVERED)),
        None => artwork.role(Role::Image).aria_label(t!(
            "home-detection-poster",
            site = site.as_ref(),
            title = series
        )),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_2()
        .w(width)
        .child(artwork)
        .child(
            Label::new(site)
                .eyebrow()
                .spoken(ElementId::from((id, "name"))),
        )
        .into_any_element()
}

/// The "Retained IDs" row: each id that is known under its site's name, a link to the anime's page
/// there when that page is known, plain text otherwise. The other sites the user turned on come
/// after, by their name alone where no id is known.
fn retained_ids(
    id: &ElementId,
    series: &str,
    retained: [(
        &'static str,
        &'static str,
        Option<u32>,
        Option<SharedString>,
    ); 4],
    elsewhere: Vec<Elsewhere>,
    row: usize,
    none: SharedString,
) -> Fact {
    let elsewhere = elsewhere.into_iter().map(|page| {
        let text = match page.id {
            Some(number) => format!("{} {number}", page.site),
            None => page.site.to_owned(),
        };
        let label = t!("home-detection-open", site = page.site, title = series);
        let chip = div().id(ElementId::from((id.clone(), page.key)));
        opens(chip.aria_label(label).child(text), page.url.into())
            .hover(|style| style.underline())
            .into_any_element()
    });
    let known: Vec<AnyElement> = retained
        .into_iter()
        .filter_map(|(key, site, number, address)| {
            let text = SharedString::from(format!("{site} {}", number?));
            let chip = div().id(ElementId::from((id.clone(), key)));
            Some(match address {
                Some(address) => opens(
                    chip.aria_label(t!("home-detection-open", site = site, title = series))
                        .child(text),
                    address,
                )
                .hover(|style| style.underline())
                .into_any_element(),
                None => chip.child(text).into_any_element(),
            })
        })
        .chain(elsewhere)
        .collect();
    let label = t!("home-detection-retained-ids");
    let fact = Fact::new(label, none)
        .striped(row.is_multiple_of(2))
        .spoken(ElementId::from((id.clone(), "retained")));
    match known.is_empty() {
        true => fact,
        false => fact.content(
            div()
                .flex()
                .flex_wrap()
                .justify_end()
                .gap_x_3()
                .children(known),
        ),
    }
}

/// `element` as a link that opens `url` in the browser. A click opens it in front; a ctrl+click
/// (cmd+click on macOS) or a click of the wheel opens it in the background, as a browser does,
/// so the focus stays on the app. It needs an `.aria_label`, which the caller owns.
fn opens(element: Stateful<Div>, url: SharedString) -> Stateful<Div> {
    let wheel = url.clone();
    element
        .role(Role::Link)
        .cursor_pointer()
        .on_click(move |event, _, cx| {
            open_page(&url, event.modifiers().secondary(cx));
        })
        // The wheel's press would start the page's middle-click scroll, so it stops here.
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(MouseButton::Middle, move |_, _, cx| {
            cx.stop_propagation();
            open_page(&wheel, true);
        })
}

/// The address of the anime's page on each site, for the sites whose id is known.
struct Addresses {
    mal: Option<SharedString>,
    anilist: Option<SharedString>,
    anidb: Option<SharedString>,
    nautiljon: Option<SharedString>,
}

impl Addresses {
    fn of(detection: &Detection) -> Self {
        let page = |site| detection.page(site).map(SharedString::from);
        Self {
            mal: page(Site::Mal),
            anilist: page(Site::AniList),
            anidb: page(Site::AniDb),
            nautiljon: page(Site::Nautiljon),
        }
    }
}

/// The ids that are known, each under its site's name, or `None` when none is.
fn ids<const N: usize>(known: [(&str, Option<u32>); N]) -> Option<String> {
    let known: Vec<String> = known
        .into_iter()
        .filter_map(|(site, id)| id.map(|id| format!("{site} {id}")))
        .collect();
    (!known.is_empty()).then(|| known.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_lists_only_the_known_ones() {
        assert_eq!(ids([("MAL", None), ("AniDB", None)]), None);
        assert_eq!(
            ids([("MAL", Some(1)), ("AniList", None), ("AniDB", Some(3))]),
            Some("MAL 1 · AniDB 3".to_owned())
        );
    }
}
