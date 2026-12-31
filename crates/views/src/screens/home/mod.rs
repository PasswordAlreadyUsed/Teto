mod correction;
mod detection;
mod watched;

use crate::chrome::Chrome;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, MouseDownEvent, Pixels, Render, ScrollHandle, SharedString,
    Task, Window, div,
};
use i18n::t;
use state::{Hub, Teto, WatchlistState};
use ui::{ActiveTheme as _, Deck, Label, Scrollbar, Steady};

use crate::shared::anime::{OpenedMenu, RowLook, anime_row, opened_menu, resumable, row_height};
use crate::shared::page::Page;
use crate::shared::shelves::PagedHead;
use correction::{Correction, Fields};
use detection::DetectionCard;
use watched::OpenedEpisode;

pub(crate) struct HomeView {
    teto: Entity<Teto>,
    width: Steady,
    scrollbar: Entity<Scrollbar>,
    /// The prompt that corrects a detection, while it is open, and the fields it draws.
    correction: Option<Correction>,
    fields: Fields,
    /// The title the correction search was last asked for.
    typed: String,
    /// The search of the title field, kept so a newer one replaces it.
    search_task: Option<Task<()>>,
    /// The anime of the list whose menu is open.
    menu: OpenedMenu,
    /// The episode of the session whose menu is open.
    episode: OpenedEpisode,
}

impl HomeView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let me = cx.entity_id();

        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();

        let teto = Hub::global(cx).teto.clone();
        cx.observe(&teto, |_, _, cx| cx.notify()).detach();
        let resumes = Hub::global(cx).resumes.clone();
        cx.observe(&resumes, |_, _, cx| cx.notify()).detach();
        let catalog = Hub::global(cx).catalog.clone();
        cx.observe(&catalog, |_, _, cx| cx.notify()).detach();
        let list = Hub::global(cx).watchlist.clone();
        cx.observe(&list, |_, _, cx| cx.notify()).detach();
        let fields = Fields::new(cx);
        cx.observe(fields.search(), |this, input, cx| {
            let query = input.read(cx).text().to_owned();
            if this.correction.is_some() && query != this.typed {
                this.typed = query.clone();
                this.search_anime(query, cx);
            }
        })
        .detach();

        Self {
            teto,
            width: Steady::default(),
            scrollbar: cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(me)),
            correction: None,
            fields,
            typed: String::new(),
            search_task: None,
            menu: None,
            episode: None,
        }
    }

    /// The Detection section: the anime Teto detected last and how it linked it to the three
    /// tracking sites, with a button to correct the guess by hand. One anime shows at a time; a
    /// new detection takes its place, and the session history keeps the earlier ones. A line says so while nothing is detected.
    fn detection(&self, width: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let teto = self.teto.read(cx);
        let shown = teto.detection().zip(teto.shown().cloned());
        let card = match shown {
            Some((detection, seen)) => {
                let now = detection.now.clone();
                let view = cx.entity().downgrade();
                DetectionCard::new("home-detection-card", detection)
                    .within(width)
                    .seen(&seen)
                    .on_correct(move |_, _, cx| {
                        let now = now.clone();
                        let _ = view.update(cx, |this, cx| this.open_correction(now, cx));
                    })
                    .into_any_element()
            }
            None => Label::new(t!("home-detection-empty"))
                .vacant()
                .into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(PagedHead::new("home-detection", t!("home-detection")).pb_3())
            .child(card)
            .into_any_element()
    }

    /// Every anime of the list, the latest watched first, as a row each. It is the list as it was
    /// when the Home row was last pressed; only the rows in view are built.
    fn animes(&self, width: Pixels, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let list = Hub::global(cx).watchlist.read(cx);
        let ready = *list.state() == WatchlistState::Ready;
        let animes = Hub::global(cx).catalog.read(cx).home();
        let title = PagedHead::new("home-anime", t!("home-anime")).pb_3();
        let section = div().flex().flex_col().child(title);
        if animes.is_empty() {
            let note = match ready {
                true => t!("home-anime-empty"),
                false => t!("anime-reading"),
            };
            return section
                .child(Label::new(note).vacant().status("home-anime-empty"))
                .into_any_element();
        }
        let look = RowLook::within(width, window, cx);
        let me = cx.entity().downgrade();
        let count = animes.len();
        let rows = Deck::new("home-anime-rows")
            .hold()
            .rows(std::iter::repeat_n(row_height(look.poster, cx), count))
            .gap(theme.metrics.pad / 2.)
            .draw(move |place, _, cx| {
                let anime = &animes[place];
                let (entry, me) = (anime.entry.clone(), me.clone());
                let menu = move |event: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                    let opened = Some((entry.clone(), event.position));
                    let _ = me.update(cx, |this, cx| {
                        this.menu = opened;
                        cx.notify();
                    });
                };
                let id = SharedString::from(format!("home-anime-{}", anime.entry.id));
                let row = anime_row(id, anime, look, menu, cx)
                    .aria_position_in_set(place + 1)
                    .aria_size_of_set(count);
                resumable(anime, row, cx).into_any_element()
            });
        section.child(rows).into_any_element()
    }
}

impl Render for HomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = cx.theme().metrics.inset;
        // The side padding sits on whole pixels, so the Detection section and the rows under it
        // are laid out from one width and end on the same pixel at either side.
        let sides = Chrome::snapped_sides(inset, window, cx);
        let available =
            (Chrome::content(window, cx) - (sides.left + sides.right)).max(ui::MIN_CONTENT);
        self.width.follow(available);
        let detection = self.detection(self.width.get(), cx);
        let width = self.width.get();
        let watched = self.watched(width, cx);
        let episode = self.episode_menu(cx);
        let animes = self.animes(width, window, cx);
        let list = Hub::global(cx).watchlist.clone();
        let me = cx.entity().downgrade();
        let close = move |_: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| {
                this.menu = None;
                cx.notify();
            });
        };
        let menu = opened_menu(&self.menu, &list, close);

        Page::new("home-page", &self.scrollbar)
            .hold()
            .snapped()
            .side(inset)
            .py(inset)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_8()
                    .child(detection)
                    .children(watched)
                    .child(animes),
            )
            .children(self.correction_modal(cx))
            .children(menu)
            .children(episode)
            .into_any_element()
    }
}
