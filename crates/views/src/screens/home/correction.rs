use std::time::Duration;

use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, SharedString, div, px};
use i18n::t;
use state::{AnimeChoice, TetoNow};
use teto_core::data::detection_cases::{ExpectedIds, parse_nautiljon_input, parse_optional_id};
use ui::{ActiveTheme as _, Button, Field, Form, Input, Label, Modal};

use super::HomeView;

/// How long the title field rests before the database is searched, so a title typed in one go is
/// searched once.
const SEARCH_PAUSE: Duration = Duration::from_millis(250);

/// The fields of the correction prompt, which live as long as the page so a prompt opens at once.
pub(super) struct Fields {
    search: Entity<Input>,
    mal: Entity<Input>,
    anilist: Entity<Input>,
    anidb: Entity<Input>,
    nautiljon: Entity<Input>,
}

impl Fields {
    pub(super) fn new(cx: &mut Context<HomeView>) -> Self {
        Self {
            search: cx.new(|cx| Input::new("home-detection-fix-search-hint", cx)),
            mal: cx.new(|cx| Input::new("home-detection-fix-mal-hint", cx)),
            anilist: cx.new(|cx| Input::new("home-detection-fix-anilist-hint", cx)),
            anidb: cx.new(|cx| Input::new("home-detection-fix-anidb-hint", cx)),
            nautiljon: cx.new(|cx| Input::new("home-detection-fix-nautiljon-hint", cx)),
        }
    }

    pub(super) fn search(&self) -> &Entity<Input> {
        &self.search
    }
}

/// The correction prompt while it is open: the detection it corrects, what the search found for
/// the title typed, and what is wrong with the last save attempt.
pub(super) struct Correction {
    now: TetoNow,
    results: Vec<AnimeChoice>,
    /// Whether a search has answered since the title last changed, so "no result" is only said
    /// once it is true.
    searched: bool,
    /// The Fluent key of what is wrong with the fields.
    error: Option<&'static str>,
}

impl HomeView {
    /// Opens the prompt for `now`, its fields holding what was retained and its search already
    /// run on the title the detection resolved to.
    pub(super) fn open_correction(&mut self, now: TetoNow, cx: &mut Context<Self>) {
        let fill = |field: &Entity<Input>, text: String, cx: &mut Context<Self>| {
            field.update(cx, |input, cx| input.set_text(text, cx));
        };
        let number = |id: Option<u32>| id.map(|id| id.to_string()).unwrap_or_default();
        let title = now
            .resolved_title
            .clone()
            .unwrap_or_else(|| now.series.clone());
        fill(&self.fields.mal, number(now.mal_id), cx);
        fill(&self.fields.anilist, number(now.anilist_id), cx);
        fill(&self.fields.anidb, number(now.anidb_id), cx);
        fill(&self.fields.nautiljon, String::new(), cx);
        fill(&self.fields.search.clone(), title.clone(), cx);
        self.typed = title.clone();
        self.correction = Some(Correction {
            now,
            results: Vec::new(),
            searched: false,
            error: None,
        });
        self.search_anime(title, cx);
        cx.notify();
    }

    /// Closes the prompt without saving.
    pub(super) fn close_correction(&mut self, cx: &mut Context<Self>) {
        self.correction = None;
        self.search_task = None;
        cx.notify();
    }

    /// Searches the offline database for `query` once the title field has rested.
    pub(super) fn search_anime(&mut self, query: String, cx: &mut Context<Self>) {
        if query.trim().is_empty() {
            self.search_task = None;
            if let Some(correction) = &mut self.correction {
                correction.results.clear();
                correction.searched = false;
            }
            return;
        }
        let search = self.teto.read(cx).anime_search(&query);
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_PAUSE).await;
            let results = cx
                .background_executor()
                .spawn(async move { search() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(correction) = &mut this.correction {
                    correction.results = results;
                    correction.searched = true;
                }
                cx.notify();
            });
        }));
    }

    /// Takes the ids of a search result into the fields. The Nautiljon page is left for the
    /// anime's titles to find, since the one typed belonged to the previous guess.
    fn choose_anime(&mut self, choice: &AnimeChoice, cx: &mut Context<Self>) {
        let number = |id: Option<u32>| id.map(|id| id.to_string()).unwrap_or_default();
        for (field, text) in [
            (&self.fields.mal, number(choice.mal_id)),
            (&self.fields.anilist, number(choice.anilist_id)),
            (&self.fields.anidb, number(choice.anidb_id)),
            (&self.fields.nautiljon, String::new()),
        ] {
            field.update(cx, |input, cx| input.set_text(text, cx));
        }
        if let Some(correction) = &mut self.correction {
            correction.error = None;
        }
        cx.notify();
    }

    /// Saves what the fields say as the correction of the detection, if they say something.
    fn save_correction(&mut self, cx: &mut Context<Self>) {
        let read = |field: &Entity<Input>, cx: &Context<Self>| field.read(cx).text().to_owned();
        let ids = [
            parse_optional_id(&read(&self.fields.mal, cx)),
            parse_optional_id(&read(&self.fields.anilist, cx)),
            parse_optional_id(&read(&self.fields.anidb, cx)),
        ];
        let nautiljon = parse_nautiljon_input(&read(&self.fields.nautiljon, cx));
        let Some(correction) = &mut self.correction else {
            return;
        };
        let [Ok(mal_id), Ok(anilist_id), Ok(anidb_id)] = ids else {
            correction.error = Some("home-detection-fix-invalid");
            cx.notify();
            return;
        };
        let expected = ExpectedIds {
            mal_id,
            anilist_id,
            anidb_id,
            nautiljon_id: nautiljon.0,
            nautiljon_slug: nautiljon.1,
        };
        if expected == ExpectedIds::default() {
            correction.error = Some("home-detection-fix-empty");
            cx.notify();
            return;
        }
        let now = correction.now.clone();
        self.teto
            .update(cx, |teto, cx| teto.correct(&now, expected, cx));
        self.close_correction(cx);
    }

    /// The prompt that corrects a detection: a title search that offers the anime of the offline
    /// database, the ids it takes (typed or filled from a result), and Nautiljon's page.
    pub(super) fn correction_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let correction = self.correction.as_ref()?;
        let theme = *cx.theme();

        let results = match (correction.results.is_empty(), correction.searched) {
            (false, _) => div()
                .flex()
                .flex_col()
                .children(correction.results.iter().map(|choice| {
                    let picked = choice.clone();
                    Button::new(SharedString::from(format!(
                        "home-detection-choice-{}-{}-{}",
                        choice.mal_id.unwrap_or_default(),
                        choice.anilist_id.unwrap_or_default(),
                        choice.anidb_id.unwrap_or_default(),
                    )))
                    .ghost()
                    .small()
                    .justify_start()
                    .label(describe(choice))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_anime(&picked, cx)))
                }))
                .into_any_element(),
            (true, true) => Label::new(t!("home-detection-fix-no-results"))
                .vacant()
                .status("home-detection-fix-none")
                .into_any_element(),
            (true, false) => div().into_any_element(),
        };

        let form = Form::new("home-detection-fix-form")
            .row([
                Field::new(&self.fields.mal, cx).label(t!("home-detection-fix-mal")),
                Field::new(&self.fields.anilist, cx).label(t!("home-detection-fix-anilist")),
                Field::new(&self.fields.anidb, cx).label(t!("home-detection-fix-anidb")),
            ])
            .field(
                Field::new(&self.fields.nautiljon, cx)
                    .label(t!("home-detection-fix-nautiljon"))
                    .note(t!("home-detection-fix-nautiljon-note")),
            )
            .on_submit(cx.listener(|this, _, _, cx| this.save_correction(cx)))
            .on_dismiss(cx.listener(|this, _, _, cx| this.close_correction(cx)));

        Some(
            Modal::new("home-detection-fix", t!("home-detection-fix-title"))
                .w(px(560.))
                .close_button()
                .detail(t!("home-detection-fix-detail"))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            Field::new(&self.fields.search, cx)
                                .label(t!("home-detection-fix-search")),
                        )
                        .child(results)
                        .child(form)
                        .when_some(correction.error, |this, error| {
                            this.child(
                                Label::new(i18n::lookup(error, None))
                                    .status("home-detection-fix-error")
                                    .text_color(theme.danger),
                            )
                        }),
                )
                .action(
                    Button::new("home-detection-fix-cancel")
                        .label(t!("common-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_correction(cx))),
                )
                .action(
                    Button::new("home-detection-fix-save")
                        .primary()
                        .label(t!("home-detection-fix-save"))
                        .on_click(cx.listener(|this, _, _, cx| this.save_correction(cx))),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| this.close_correction(cx)))
                .into_any_element(),
        )
    }
}

/// A result as one line: its title, then its kind, year and episode count when known.
fn describe(choice: &AnimeChoice) -> SharedString {
    let mut details = vec![choice.kind.clone()];
    details.extend(choice.year.map(|year| year.to_string()));
    details.extend(
        choice
            .episodes
            .map(|count| t!("home-detection-fix-episodes", count = count).to_string()),
    );
    t!(
        "home-detection-fix-choice",
        title = choice.title.as_str(),
        details = details.join(", ")
    )
}
