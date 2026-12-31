//! No test here asks anything of the real site. The pages have the structure of the real ones;
//! the names, titles, numbers and tokens in them are invented.

use std::fmt::Write as _;

use super::super::ANON_MARKER;
use super::*;
use crate::domain::upload::ByHand;
use crate::services::upload::{Outcome, Removed, remove, send};

const USER: &str = "Some_One";

/// An anime of the fake site: its page, and its line when it is in the list.
#[derive(Debug, Clone)]
struct Anime {
    id: u32,
    slug: &'static str,
    title: &'static str,
    other: &'static str,
    format: &'static str,
    year: &'static str,
    total: u32,
    airing: bool,
    /// Out already: before that, the site only offers to plan it.
    out: bool,
    line: Option<Line>,
    /// In the other list, of what is to be seen.
    to_see: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    status: &'static str,
    seen: u32,
    start: String,
    end: String,
    priority: &'static str,
    comment: String,
    private: bool,
    tags: String,
    /// How many times it was seen, the first one included.
    viewings: u32,
}

impl Line {
    fn new(status: &'static str, seen: u32) -> Self {
        Self {
            status,
            seen,
            start: String::new(),
            end: String::new(),
            priority: "",
            comment: String::new(),
            private: false,
            tags: String::new(),
            viewings: 1,
        }
    }
}

fn anime(id: u32, slug: &'static str, title: &'static str, line: Option<Line>) -> Anime {
    Anime {
        id,
        slug,
        title,
        other: "",
        format: "Série",
        year: "2021",
        total: 12,
        airing: false,
        out: true,
        line,
        to_see: false,
    }
}

/// Changes a page before it is served, given its address.
type Edit = fn(&str, String) -> String;

/// What the fake site knows, and what it was asked.
struct World {
    animes: Vec<Anime>,
    asked: Vec<String>,
    /// Answered instead of the page of this number, counted from 0.
    instead: Option<(usize, Page)>,
    /// The connection goes away after this many requests, once the last one was carried out.
    cut: Option<usize>,
    signed_out: bool,
    signs_in: usize,
    rests: Vec<Duration>,
    edit: Edit,
}

#[derive(Clone)]
struct Fake(Arc<Mutex<World>>);

fn key(id: u32, purpose: u32) -> String {
    format!("{:064x}", u64::from(id) * 1000 + u64::from(purpose))
}

fn page(status: u16, body: &str) -> Page {
    Page {
        status,
        location: None,
        message: false,
        mitigated: false,
        body: body.to_owned(),
    }
}

/// The number of a line, which is not the one of its anime.
fn line_of(id: u32) -> u32 {
    id + 7_000_000
}

impl Fake {
    fn new(animes: Vec<Anime>) -> Self {
        Self(Arc::new(Mutex::new(World {
            animes,
            asked: Vec::new(),
            instead: None,
            cut: None,
            signed_out: false,
            signs_in: 0,
            rests: Vec::new(),
            edit: |_, body| body,
        })))
    }

    fn with<T>(&self, act: impl FnOnce(&mut World) -> T) -> T {
        act(&mut self.0.lock().expect("world"))
    }

    fn visit(&self) -> Visit {
        let (least, most) = (Duration::from_secs(4), Duration::from_secs(9));
        Visit::new(self.clone(), Gap(least..=most))
    }

    fn send(&self, entry: &Entry, clue: Clue) -> Result<Outcome, Failure> {
        let job = Job {
            service: Service::Nautiljon,
            entry: entry.clone(),
            hand: ByHand::default(),
            known: Known::default(),
        };
        send(&job, &Writer::on(self.visit(), clue), &|| true)
    }

    fn line(&self, id: u32) -> Option<Line> {
        self.with(|world| world.find(id)?.line.clone())
    }

    /// What was asked since the last call.
    fn asked(&self) -> Vec<String> {
        self.with(|world| std::mem::take(&mut world.asked))
    }

    /// Whether anything asked since the last call changes the list.
    fn wrote(&self) -> bool {
        self.asked().iter().any(|asked| writes(asked))
    }
}

fn writes(asked: &str) -> bool {
    asked.contains("collection_add.php") || asked.contains("a=nb_ep") || asked.starts_with("POST")
}

impl Site for Fake {
    fn user(&self) -> &str {
        USER
    }

    fn ask(&mut self, ask: &Ask) -> Result<Page, NautiljonError> {
        self.with(|world| {
            let at = world.asked.len();
            let (method, form) = match &ask.form {
                Some(form) => ("POST", form.as_str()),
                None => ("GET", ""),
            };
            world.asked.push(format!("{method} {} {form}", ask.path));
            if let Some((_, answer)) = world.instead.take_if(|(when, _)| *when == at) {
                return Ok(answer);
            }
            if world.cut.is_some_and(|cut| at >= cut) {
                return Err(NautiljonError::Unreachable { timed_out: false });
            }
            // A page that is opened and a script do not have the same headers.
            assert_eq!(ask.script, ask.path.starts_with("/inc/ajax/"));
            if world.signed_out {
                return Ok(page(200, &format!("<a {ANON_MARKER}>Connexion</a>")));
            }
            Ok(match world.serve(ask) {
                Some(body) => page(200, &(world.edit)(&ask.path, body)),
                None => page(404, "Page introuvable"),
            })
        })
    }

    fn sign_in_again(&mut self) -> Result<bool, NautiljonError> {
        self.with(|world| {
            world.signs_in += 1;
            world.signed_out &= world.signs_in > 1;
            Ok(world.signs_in == 1)
        })
    }

    fn rest(&mut self, time: Duration) {
        self.with(|world| world.rests.push(time));
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}

/// One field of an address or of a form.
fn field(query: &str, name: &str) -> Option<String> {
    let value = query
        .split('&')
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))?;
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'%' => {
                out.push(u8::from_str_radix(&value[at + 1..at + 3], 16).ok()?);
                at += 2;
            }
            b'+' => out.push(b' '),
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8(out).ok()
}

/// The one of `known` that the site was sent.
fn one_of(known: &[&'static str], sent: Option<String>) -> Option<&'static str> {
    known
        .iter()
        .copied()
        .find(|known| sent.as_deref() == Some(known))
}

impl World {
    fn serve(&mut self, ask: &Ask) -> Option<String> {
        let (path, query) = ask.path.split_once('?').unwrap_or((&ask.path, ""));
        let id = |name: &str| field(query, name).and_then(|id| id.parse::<u32>().ok());
        match path {
            "/membre/vu,Some_One,anime.html" if query == "export=1" => Some(self.export()),
            "/membre/vu,Some_One,anime.html" => Some(self.list()),
            "/inc/ajax/collection_ajout_rapide.php" => match field(query, "kw") {
                Some(text) => Some(self.search(&text)),
                None => self.find(id("ligne")?).map(|anime| quick(anime)),
            },
            "/inc/ajax/collection_add.php" if query.starts_with("del=") => {
                let anime = self.find(id("del")? - line_of(0))?;
                assert_eq!(field(query, "h"), Some(key(anime.id, 4)));
                anime.line = None;
                Some(String::new())
            }
            "/inc/ajax/collection_add.php" => {
                let anime = self.find(id("e")?)?;
                assert_eq!(field(query, "h"), Some(key(anime.id, 1)));
                assert!(query.ends_with("&t=vu&a=1&statut=1"), "{query}");
                assert_eq!(anime.line, None);
                anime.line = Some(Line::new("1", 1));
                Some("<div class=\"panneau\">Ajouté</div>".into())
            }
            "/inc/ajax/collection_statut.php" => match &ask.form {
                Some(form) => self.save(form),
                None if query.starts_with("show&") => {
                    let anime = self.find(id("id")? - line_of(0))?;
                    assert_eq!(field(query, "h"), Some(key(anime.id, 3)));
                    params(anime)
                }
                None => self.advance(query),
            },
            path => {
                let slug = path.strip_prefix("/animes/")?.strip_suffix(".html")?;
                let anime = self.animes.iter().find(|anime| anime.slug == slug)?;
                Some(format!(
                    "<title>{} - Anime</title><a href=\"/x.php?s=anime&id={}\">",
                    anime.title, anime.id
                ))
            }
        }
    }

    fn find(&mut self, id: u32) -> Option<&mut Anime> {
        self.animes.iter_mut().find(|anime| anime.id == id)
    }

    /// Takes the episodes and the status, within the limits of the real page.
    fn advance(&mut self, query: &str) -> Option<String> {
        let anime = self.find(field(query, "e")?.parse().ok()?)?;
        assert_eq!(field(query, "h"), Some(key(anime.id, 2)));
        assert_eq!(field(query, "a").as_deref(), Some("nb_ep"));
        assert!(field(query, "q")?.parse::<i64>().ok()? > 1_700_000_000_000);
        let seen: u32 = field(query, "nb")?.parse().ok()?;
        assert!((1..=anime.total).contains(&seen));
        let status = one_of(&["1", "2", "3", "4"], field(query, "t"))?;
        assert!(status != "2" || !anime.airing);
        let line = anime.line.as_mut()?;
        (line.seen, line.status) = (seen, status);
        Some(seen.to_string())
    }

    /// Replaces every field of the line, as the site does.
    fn save(&mut self, form: &str) -> Option<String> {
        let get = |name: &str| field(form, name);
        let anime = self.find(get("e")?.parse().ok()?)?;
        assert_eq!(get("h"), Some(key(anime.id, 3)));
        assert_eq!((get("colParams")?, get("t")?), ("1".into(), "vu".into()));
        let line = anime.line.as_mut()?;
        line.viewings = get("nb_vu")?.parse().ok()?;
        line.start = get("d")?;
        line.end = get("d2")?;
        line.priority = one_of(&["", "1", "2", "3"], get("prio"))?;
        line.comment = get("commentaire")?;
        line.private = get("commentaire_prive").is_some();
        line.tags = get("tags")?;
        Some("<span data-icon=\"&#xe063;\"></span> Mise à jour effectuée".into())
    }

    fn list(&self) -> String {
        let listed: Vec<_> = self
            .animes
            .iter()
            .filter_map(|anime| Some((anime, anime.line.as_ref()?)))
            .collect();
        let mut out = format!(
            "<nav class=\"collection_watch_statuts\" data-sur-place=\"1\"><a href=\"#\" \
             data-statut=\"0\" class=\"on\">Tout <span>{}</span></a></nav>\
             <div id=\"listingListe\"><div data-statut=\"1\" class=\"listing\" role=\"list\">",
            listed.len()
        );
        for (anime, line) in listed {
            let Anime {
                id, slug, total, ..
            } = anime;
            let (number, unknown) = (line_of(*id), u8::from(*total == 0));
            let (ep, gear, bin) = (key(*id, 2), key(*id, 3), key(*id, 4));
            let airing = if anime.airing { 1 } else { 2 };
            let _ = write!(
                out,
                "<div id=\"elt_col_{number}\" class=\"elt\" role=\"listitem\" data-st=\"{}\">\
                 <a href=\"/animes/{slug}.html\" data-carte=\"anime:{id}\" tabindex=\"-1\"></a>\
                 <a href=\"/animes/{slug}.html\" data-carte=\"anime:{id}\">{}</a>\
                 <a onclick=\"animeEp('less','ep_{id}','vu',{id},'{ep}',{airing},{total},{unknown});\"></a>\
                 <span id=\"ep_{id}\" class=\"ep_nb\">{}</span>\
                 <a onclick=\"animeEp('more','ep_{id}','vu',{id},'{ep}',{airing},{total},{unknown});\"></a>\
                 <a onclick=\"xmlGet(aa('params_{id}'),\
                 '/inc/ajax/collection_statut.php?show&id={number}&h={gear}',f);\"></a>\
                 <a href=\"javascript:;\" class=\"font-params tdn t_option_delete\" \
                 onclick=\"colSupprime({number},'{bin}',1);\" title=\"Supprimer\"></a></div>",
                line.status,
                escaped(anime.title),
                line.seen,
            );
        }
        out + "</div></div>"
    }

    fn export(&self) -> String {
        let mut out = "\u{feff}Titre;Titre alternatif;Titre original;Type / Format;Pays;Année;\
            Ma note;Favori;Tags;Commentaire;Date d'ajout;Statut;Épisodes vus;Épisodes au total;\
            Début du visionnage;Fin du visionnage;Visionnages;Studio;Priorité;Lien de la fiche\r\n"
            .to_owned();
        for anime in &self.animes {
            let Some(line) = &anime.line else { continue };
            let status = match line.status {
                "1" => "En cours",
                "2" => "Terminé",
                "3" => "En pause",
                _ => "Abandonné",
            };
            let _ = write!(
                out,
                "\"{}\";\"{}\";;{};Japon;{};;Non;;\"{}\";01/01/2026;{status};{};{};{};{};1;;;\
                 https://www.nautiljon.com/animes/{}.html\r\n",
                anime.title,
                anime.other,
                anime.format,
                anime.year,
                line.comment,
                line.seen,
                anime.total,
                line.start,
                line.end,
                anime.slug
            );
        }
        out
    }

    fn search(&self, text: &str) -> String {
        let text = text.to_lowercase();
        let found: Vec<_> = self
            .animes
            .iter()
            .filter(|anime| anime.title.to_lowercase().contains(&text))
            .collect();
        let mut out = match found.len() {
            0 => "<li class=\"ajout_rapide_titre\">Aucun résultat</li>".to_owned(),
            count => format!("<li class=\"ajout_rapide_titre\">{count} résultats</li>"),
        };
        for anime in found {
            let _ = write!(
                out,
                "<li class=\"ajout_rapide_ligne ajout_rapide_ligne--fiche\" data-id=\"{}\">{}</li>",
                anime.id,
                quick(anime)
            );
        }
        out
    }
}

/// One row of the quick add.
fn quick(anime: &Anime) -> String {
    let Anime { id, slug, .. } = anime;
    let other = match anime.other {
        "" => String::new(),
        other => format!(" · {}", escaped(other)),
    };
    let year = match anime.year {
        "" => String::new(),
        year => format!(" - {year}"),
    };
    let head = format!(
        "<a class=\"ajout_rapide_img\" href=\"/animes/{slug}.html\"></a>\
         <a class=\"ajout_rapide_nom\" href=\"/animes/{slug}.html\" target=\"_blank\">{}</a>\
         <span class=\"ajout_rapide_meta\">{}{year}{other}</span>",
        escaped(anime.title),
        anime.format
    );
    if anime.line.is_some() || anime.to_see {
        return head + "<span class=\"ajout_rapide_deja\">Dans votre animethèque</span>";
    }
    let add = |list: &str| {
        let h = key(*id, 1);
        format!(
            "data-ajout-url=\"/inc/ajax/collection_add.php?s=anime&amp;e={id}&amp;h={h}&amp;t={list}\""
        )
    };
    let whole = format!(
        "data-ajout-suite=\"/inc/ajax/collection_statut.php?a=nb_ep&amp;s=anime&amp;e={id}\
         &amp;c=vu&amp;t=2&amp;h={}&amp;nb={}\"",
        key(*id, 2),
        anime.total
    );
    let seen = match anime.out {
        true => format!(
            "<button {} {whole}>Vu en entier</button><button {}>En cours</button>",
            add("vu&amp;a=1"),
            add("vu&amp;a=1&amp;statut=1")
        ),
        false => String::new(),
    };
    format!(
        "{head}{seen}<button {}>À voir</button>",
        add("a-voir&amp;a=1")
    )
}

/// The form behind the gear.
fn params(anime: &Anime) -> Option<String> {
    let line = anime.line.as_ref()?;
    let options: String = ["", "1", "2", "3"]
        .iter()
        .map(|value| match *value == line.priority && !value.is_empty() {
            true => format!("<option value=\"{value}\" selected=\"selected\">x</option>"),
            false => format!("<option value=\"{value}\">x</option>"),
        })
        .collect();
    let private = match line.private {
        true => " checked=\"checked\"",
        false => "",
    };
    Some(format!(
        "<h2 id=\"colInfosTitre\">{}</h2>\
         <form class=\"colInfos\" data-ligne=\"{}\" onsubmit=\"return colInfosEnregistrer(this);\">\
         <input type=\"hidden\" name=\"colParams\" value=\"1\" />\
         <input type=\"hidden\" name=\"s\" value=\"anime\" />\
         <input type=\"hidden\" name=\"t\" value=\"vu\" />\
         <input type=\"hidden\" name=\"e\" value=\"{}\" />\
         <input type=\"hidden\" name=\"h\" value=\"{}\" />\
         <input type=\"text\" id=\"colInfosDu\" name=\"d\" value=\"{}\" placeholder=\"jj/mm/aaaa\">\
         <input type=\"text\" id=\"colInfosAu\" name=\"d2\" value=\"{}\" placeholder=\"jj/mm/aaaa\">\
         <input type=\"number\" name=\"nb_vu\" value=\"{}\" min=\"0\" max=\"50\">\
         <select id=\"colInfosPrio\" name=\"prio\" class=\"\">{options}</select>\
         <textarea id=\"colInfosCom\" name=\"commentaire\" rows=\"2\">{}</textarea>\
         <input type=\"checkbox\" name=\"commentaire_prive\" value=\"1\"{private} />\
         <input type=\"text\" name=\"tags\" maxlength=\"255\" value=\"{}\" placeholder=\"Vos tags\">\
         <button type=\"submit\">Enregistrer</button></form>",
        escaped(anime.title),
        line_of(anime.id),
        anime.id,
        key(anime.id, 3),
        line.start,
        line.end,
        line.viewings,
        escaped(&line.comment),
        escaped(&line.tags),
    ))
}

fn day(text: &str) -> Option<Date> {
    text.parse().ok()
}

fn entry(slug: &str, status: Status, progress: u32) -> Entry {
    Entry {
        title: "Quartz Harbor".into(),
        ids: AnimeIds {
            mal: Some(500),
            nautiljon: Some(slug.to_owned()).filter(|slug| !slug.is_empty()),
            ..AnimeIds::default()
        },
        status,
        progress,
        total: Some(12),
        started_on: day("2026-01-02"),
        finished_on: day("2026-03-04").filter(|_| status == Status::Completed),
        ..Entry::default()
    }
}

fn harbor(line: Option<Line>) -> Anime {
    anime(41, "quartz+harbor", "Quartz Harbor", line)
}

fn lantern() -> Anime {
    let mut line = Line::new("1", 3);
    line.comment = "à garder".into();
    anime(42, "twin+lanterns", "Twin Lanterns", Some(line))
}

fn problem(result: Result<Outcome, Failure>) -> Problem {
    result.expect_err("refused").problem
}

fn went(result: &Result<Outcome, Failure>) -> bool {
    matches!(result, Ok(Outcome::Sent(_)))
}

#[test]
fn a_first_episode_is_added_and_dated_then_read_again() {
    let site = Fake::new(vec![harbor(None), lantern()]);
    let first = entry("quartz+harbor", Status::Watching, 1);
    let sent = site.send(&first, Clue::default());
    let Ok(Outcome::Sent(sent)) = sent else {
        panic!("{sent:?}")
    };
    assert_eq!((sent.from, sent.to), (None, (Status::Watching, 1)));
    // The site dates no change, and its scores are not used.
    assert_eq!((sent.seen_at, sent.looked.score), (None, None));
    assert_eq!(sent.looked.page.as_deref(), Some("quartz+harbor"));
    let line = site.line(41).expect("added");
    assert_eq!(
        (line.status, line.seen, line.start.as_str()),
        ("1", 1, "02/01/2026")
    );
    let asked = site.asked();
    let written = asked.iter().filter(|asked| writes(asked)).count();
    assert_eq!(written, 2, "{asked:#?}");
    // Nothing is asked back to back.
    let rests = site.with(|world| world.rests.clone());
    assert_eq!(rests.len(), asked.len() - 1);
    assert!(rests.iter().all(|rest| (4..=9).contains(&rest.as_secs())));
    // The other line did not move, and there is nothing to do a second time.
    assert_eq!(site.line(42), lantern().line);
    let again = site.send(&first, Clue::default());
    assert!(matches!(again, Ok(Outcome::Same(_))), "{again:?}");
    assert!(!site.wrote());
}

#[test]
fn the_last_episode_ends_the_anime_and_everything_else_in_the_form_survives() {
    let mut line = Line::new("1", 11);
    line.start = "01/01/2026".into();
    line.comment = "Très « bien » & \"drôle\" <3 l'été\nligne 2 100%+1".into();
    line.tags = "a&b, été".into();
    line.priority = "3";
    line.private = true;
    let site = Fake::new(vec![harbor(Some(line.clone())), lantern()]);
    let done = entry("quartz+harbor", Status::Completed, 12);
    let sent = site.send(&done, Clue::default());
    assert!(went(&sent), "{sent:?}");
    let expected = Line {
        status: "2",
        seen: 12,
        // The start was there already.
        end: "04/03/2026".into(),
        comment: line.comment.replace('\n', "\r\n"),
        ..line.clone()
    };
    assert_eq!(site.line(41), Some(expected));
    // Dated before it is ended: cut in between, it is still there to end.
    let mut written = site.asked();
    written.retain(|asked| writes(asked));
    assert!(
        written[0].starts_with("POST") && written[1].contains("nb=12&t=2"),
        "{written:#?}"
    );

    // Next to a partial date, written by hand, no date is added.
    line.start = "10/2002".into();
    let site = Fake::new(vec![harbor(Some(line))]);
    assert!(went(&site.send(&done, Clue::default())));
    let now = site.line(41).expect("line");
    assert_eq!(
        (now.start.as_str(), now.end.as_str(), now.seen),
        ("10/2002", "", 12)
    );
}

#[test]
fn an_action_cut_after_any_request_is_finished_by_the_next_try() {
    let harbor_at = |status, seen| entry("quartz+harbor", status, seen);
    for (before, local) in [
        (None, harbor_at(Status::Watching, 1)),
        (None, harbor_at(Status::OnHold, 5)),
        (None, harbor_at(Status::Completed, 12)),
        (Some(Line::new("1", 1)), harbor_at(Status::Dropped, 1)),
        (Some(Line::new("1", 11)), harbor_at(Status::Completed, 12)),
        (Some(Line::new("3", 4)), harbor_at(Status::Watching, 6)),
    ] {
        let start = || Fake::new(vec![harbor(before.clone()), lantern()]);
        let straight = start();
        let sent = straight.send(&local, Clue::default());
        assert!(went(&sent), "{sent:?}");
        for cut in 0..straight.asked().len() {
            let site = start();
            site.with(|world| world.cut = Some(cut));
            assert_eq!(
                problem(site.send(&local, Clue::default())),
                Problem::Offline
            );
            assert_eq!(site.asked().len(), cut + 1, "asked on after the cut");
            site.with(|world| world.cut = None);
            site.send(&local, Clue::default()).expect("finished");
            assert_eq!(
                site.line(41),
                straight.line(41),
                "{local:?} cut after {cut}"
            );
            assert_eq!(site.line(42), lantern().line);
        }
    }
}

#[test]
fn a_sign_of_blocking_stops_everything_at_once() {
    let answers: Vec<(&dyn Fn() -> Page, Problem)> = vec![
        (&|| page(429, ""), Problem::Busy),
        (&|| page(403, "Accès refusé"), Problem::Refused(403)),
        (
            &|| page(403, "<title>Just a moment...</title>"),
            Problem::Challenge,
        ),
        (
            &|| Page {
                mitigated: true,
                ..page(200, "")
            },
            Problem::Challenge,
        ),
        (&|| page(503, ""), Problem::Down(503)),
        (
            &|| Page {
                location: Some("/accueil".into()),
                ..page(302, "")
            },
            Problem::Refused(302),
        ),
        (&|| page(200, "<html>Maintenance</html>"), Problem::Garbled),
        (
            &|| Page {
                message: true,
                ..page(200, "Trop d'actions")
            },
            Problem::Garbled,
        ),
    ];
    let local = entry("quartz+harbor", Status::Completed, 12);
    let straight = Fake::new(vec![harbor(None)]);
    straight.send(&local, Clue::default()).expect("sent");
    let requests = straight.asked();
    for (answer, expected) in &answers {
        for (at, request) in requests.iter().enumerate() {
            let site = Fake::new(vec![harbor(None)]);
            site.with(|world| world.instead = Some((at, answer())));
            let problem = problem(site.send(&local, Clue::default()));
            assert!(Service::Nautiljon.stops_at(&problem), "{problem:?}");
            let asked = site.asked().len();
            // What adding answers is only a panel: the list is what says it was not done.
            match request.contains("collection_add.php") && page_is_plain(&answer()) {
                true => assert_eq!((problem, asked), (absent(), at + 2)),
                false => assert_eq!((&problem, asked), (expected, at + 1), "{request}"),
            }
        }
    }
}

fn page_is_plain(page: &Page) -> bool {
    page.status == 200 && !page.message && !page.mitigated
}

fn absent() -> Problem {
    Problem::Differs(vec![Field::Status])
}

#[test]
fn an_expired_session_is_opened_again_once() {
    let local = entry("quartz+harbor", Status::Watching, 5);
    let site = Fake::new(vec![harbor(Some(Line::new("1", 4)))]);
    site.with(|world| world.signed_out = true);
    assert!(went(&site.send(&local, Clue::default())));
    // Signed out again: no second sign-in, and nothing more is asked.
    site.asked();
    site.with(|world| world.signed_out = true);
    let failure = problem(site.send(&local, Clue::default()));
    assert_eq!(failure, Problem::SignIn);
    assert!(Service::Nautiljon.stops_at(&failure));
    assert_eq!(site.asked().len(), 1);

    // Sent to the sign-in page in the middle of an action.
    let site = Fake::new(vec![harbor(Some(Line::new("1", 4)))]);
    let login = Page {
        location: Some("/login.html".into()),
        ..page(302, "")
    };
    site.with(|world| world.instead = Some((2, login)));
    assert_eq!(problem(site.send(&local, Clue::default())), Problem::SignIn);
    assert_eq!(site.asked().len(), 3);
}

#[test]
fn an_older_write_is_done_again_later_and_never_taken_for_a_success() {
    let local = entry("quartz+harbor", Status::Watching, 5);
    let site = Fake::new(vec![harbor(Some(Line::new("1", 4)))]);
    site.with(|world| world.instead = Some((2, page(204, ""))));
    let failure = problem(site.send(&local, Clue::default()));
    assert_eq!(failure, Problem::Stale);
    assert!(failure.passing() && !Service::Nautiljon.stops_at(&failure));
    // Another count than the one that was sent.
    site.asked();
    site.with(|world| world.instead = Some((2, page(200, "4"))));
    assert_eq!(
        problem(site.send(&local, Clue::default())),
        Problem::Garbled
    );
}

#[test]
fn what_the_page_says_after_the_write_is_what_counts() {
    let local = entry("quartz+harbor", Status::Watching, 5);
    let mut line = Line::new("1", 4);
    line.start = "02/01/2026".into();
    let site = Fake::new(vec![harbor(Some(line))]);
    // Answered as done, but not done.
    site.with(|world| world.instead = Some((2, page(200, "5"))));
    assert_eq!(
        problem(site.send(&local, Clue::default())),
        Problem::Differs(vec![Field::Progress])
    );
    // The comment is gone once the dates are there.
    let mut line = Line::new("1", 4);
    line.comment = "à garder".into();
    let site = Fake::new(vec![harbor(Some(line))]);
    site.with(|world| {
        world.edit = |_, body| match body.contains("value=\"02/01/2026\"") {
            true => body.replace("à garder", ""),
            false => body,
        }
    });
    assert_eq!(
        problem(site.send(&local, Clue::default())),
        Problem::Differs(vec![Field::Notes])
    );
}

#[test]
fn a_page_that_is_not_the_one_expected_writes_nothing() {
    let edits: [Edit; 12] = [
        // Within its first line: the lines before a cut are whole, and can be trusted.
        |path, body| match path.starts_with("/membre/") {
            true => body.chars().take(body.chars().count() / 3).collect(),
            false => body,
        },
        |path, body| match path.contains("show&") {
            true => body.chars().take(body.chars().count() / 2).collect(),
            false => body,
        },
        |_, body| body.replace("name=\"tags\"", "name=\"etiquettes\""),
        |_, body| body.replace("</form>", "<input name=\"nouveau\" value=\"1\"></form>"),
        |_, body| body.replace("name=\"d\" value=\"\"", "name=\"d\" value=\"hier\""),
        |_, body| body.replace("name=\"e\" value=\"41\"", "name=\"e\" value=\"42\""),
        |_, body| {
            body.replace(
                "maxlength=\"255\" value=\"",
                "maxlength=\"255\" value=\"&hearts;",
            )
        },
        |_, body| body.replace("'vu',41,", "'vu',42,"),
        |_, body| body.replace("data-st=\"1\"", "data-st=\"5\""),
        |_, body| body.replace("listingListe", "liste"),
        |_, body| body.replace("Tout <span>2</span>", "Tout <span>1</span>"),
        |_, body| body.replace(&key(41, 2), "0123"),
    ];
    let local = entry("quartz+harbor", Status::Watching, 5);
    for (at, edit) in edits.into_iter().enumerate() {
        let site = Fake::new(vec![harbor(Some(Line::new("1", 4))), lantern()]);
        site.with(|world| world.edit = edit);
        let failure = problem(site.send(&local, Clue::default()));
        assert_eq!(failure, Problem::Garbled, "edit {at}");
        assert!(!site.wrote(), "edit {at}");
    }
    // The same field written another way is the same form.
    let site = Fake::new(vec![harbor(Some(Line::new("1", 4)))]);
    site.with(|world| {
        world.edit = |_, body| {
            body.replace(
                "<input type=\"text\" id=\"colInfosDu\" name=\"d\" value=\"\" placeholder=\"jj/mm/aaaa\">",
                "<input value=\"\" placeholder=\"jj/mm/aaaa\" name=\"d\" type=\"text\" />",
            )
        }
    });
    assert!(went(&site.send(&local, Clue::default())));
}

#[test]
fn an_anime_is_searched_only_without_its_page_and_added_only_without_a_doubt() {
    let clue = || Clue {
        work: Some(Work {
            titles: vec!["Quartz Harbor".into()],
            year: Some(2021),
            format: Some(Format::Series),
            episodes: Some(12),
        }),
        ..Clue::default()
    };
    let local = entry("", Status::Watching, 1);
    let sequel = || anime(43, "quartz+harbor+2", "Quartz Harbor 2", None);
    let site = Fake::new(vec![sequel(), harbor(None)]);
    let sent = site.send(&local, clue());
    let Ok(Outcome::Sent(sent)) = sent else {
        panic!("{sent:?}")
    };
    // Its page is known from now on.
    assert_eq!(sent.looked.page.as_deref(), Some("quartz+harbor"));
    assert!(site.line(41).is_some() && site.line(43).is_none());

    let but = |change: fn(&mut Anime)| {
        let mut anime = harbor(None);
        change(&mut anime);
        vec![anime]
    };
    let twin = anime(44, "quartz+harbor+(2)", "Quartz Harbor", None);
    for animes in [
        vec![sequel()],
        but(|anime| anime.year = "2022"),
        but(|anime| anime.year = ""),
        but(|anime| anime.format = "Film"),
        but(|anime| anime.format = "Inconnu"),
        but(|anime| anime.total = 24),
        // Two pages that could both be it.
        vec![harbor(None), twin],
    ] {
        let site = Fake::new(animes.clone());
        let failure = problem(site.send(&local, clue()));
        assert_eq!(failure, Problem::Unidentified, "{animes:?}");
        // The user has to give the page: nothing else stops for that.
        assert!(!failure.passing() && !Service::Nautiljon.stops_at(&failure));
        assert!(!site.wrote());
    }
    // Nothing certain to search with: a title alone is not enough.
    let site = Fake::new(vec![harbor(None)]);
    let failure = problem(site.send(&local, Clue::default()));
    assert_eq!(failure, Problem::Unidentified);
    assert!(site.asked().is_empty());
}

#[test]
fn a_page_given_by_the_user_is_used_as_it_is() {
    let local = entry("", Status::Watching, 5);
    let slug = |slug: &str| Clue {
        slug: Some(slug.to_owned()),
        ..Clue::default()
    };
    let by_id = Clue {
        id: Some(41),
        ..Clue::default()
    };
    for clue in [slug("quartz+harbor"), by_id] {
        let other = Anime {
            title: "Another Title",
            year: "1999",
            ..harbor(Some(Line::new("1", 4)))
        };
        let site = Fake::new(vec![other, lantern()]);
        assert!(went(&site.send(&local, clue)));
        assert_eq!(site.line(41).map(|line| line.seen), Some(5));
        assert!(!site.asked().iter().any(|asked| asked.contains("kw=")));
    }
    // An address that leads nowhere is for the user to fix, not a refusal of the site.
    let site = Fake::new(vec![lantern()]);
    let failure = problem(site.send(&local, slug("nowhere")));
    assert_eq!(failure, Problem::Unidentified);

    // Planned in the site's other list: what adding does to it was never seen.
    let first = entry("quartz+harbor", Status::Watching, 1);
    let site = Fake::new(vec![Anime {
        to_see: true,
        ..harbor(None)
    }]);
    let failure = problem(site.send(&first, Clue::default()));
    assert_eq!(failure, Problem::Elsewhere);
    // Not out yet: the site has no button that adds it as being watched.
    let site = Fake::new(vec![Anime {
        out: false,
        ..harbor(None)
    }]);
    let failure = problem(site.send(&first, Clue::default()));
    assert_eq!(failure, Problem::Unknown);
    assert!(!site.wrote());
}

#[test]
fn an_anime_out_of_a_list_shown_in_part_is_not_taken_for_absent() {
    let site = Fake::new(vec![harbor(None), lantern()]);
    site.with(|world| {
        world.edit = |_, body| {
            body.replace("Tout <span>1</span>", "Tout <span>1\u{a0}200</span>")
                .replace(
                    "<div id=\"listingListe\">",
                    "<div id=\"listingListe\"><p class=\"collection_suite\"></p>",
                )
        }
    });
    let local = entry("quartz+harbor", Status::Watching, 1);
    let failure = problem(site.send(&local, Clue::default()));
    assert_eq!(failure, Problem::Partial);
    assert!(!site.wrote());
    let failure = site.visit().whole_list().expect_err("partial");
    assert_eq!(failure.problem, Problem::Partial);
    // What it does show can still move on.
    let shown = entry("twin+lanterns", Status::Watching, 4);
    assert!(went(&site.send(&shown, Clue::default())));
}

#[test]
fn nothing_is_asked_for_what_the_list_has_no_place_for() {
    let site = Fake::new(vec![harbor(None)]);
    for (status, seen) in [(Status::Planned, 0), (Status::Watching, 0)] {
        let sent = site.send(&entry("quartz+harbor", status, seen), Clue::default());
        assert!(matches!(sent, Ok(Outcome::Same(_))), "{sent:?}");
    }
    assert!(site.asked().is_empty());
}

#[test]
fn an_anime_on_air_moves_on_but_is_not_ended() {
    let done = entry("quartz+harbor", Status::Completed, 12);
    for line in [None, Some(Line::new("1", 11))] {
        let site = Fake::new(vec![Anime {
            airing: true,
            ..harbor(line)
        }]);
        assert!(went(&site.send(&done, Clue::default())));
        let line = site.line(41).expect("line");
        assert_eq!((line.status, line.seen, line.end.as_str()), ("1", 12, ""));
    }
}

#[test]
fn the_whole_list_is_its_page_and_its_export_in_agreement() {
    let mut ended = Line::new("2", 12);
    (ended.start, ended.end) = ("01/02/2026".into(), "00/00/0000".into());
    ended.comment = "un ; et des \"\"guillemets\"\"".into();
    let site = Fake::new(vec![
        Anime {
            other: "Le Port",
            ..harbor(Some(ended))
        },
        Anime {
            airing: true,
            ..lantern()
        },
    ]);
    let list = site.visit().whole_list().expect("list");
    assert_eq!(site.asked().len(), 2);
    let first = &list[0];
    assert_eq!(
        (first.entry.status, first.entry.progress),
        (Status::Completed, 12)
    );
    assert_eq!(first.entry.started_on, day("2026-02-01"));
    assert_eq!(first.entry.finished_on, None);
    assert_eq!(first.entry.ids.nautiljon.as_deref(), Some("quartz+harbor"));
    assert_eq!(first.work.titles, ["Quartz Harbor", "Le Port"]);
    assert_eq!(
        (first.work.year, first.work.format),
        (Some(2021), Some(Format::Series))
    );
    assert!(!first.airing && list[1].airing);

    let edits: [Edit; 5] = [
        // One line missing from the export, then another status, column or anime in it.
        |path, body| match path.ends_with("export=1") {
            true => body.lines().take(2).collect::<Vec<_>>().join("\r\n"),
            false => body,
        },
        |_, body| body.replace(";Terminé;", ";En cours;"),
        |_, body| body.replace("Début du visionnage", "Début"),
        |_, body| body.replace("com/animes/twin+lanterns", "com/animes/another"),
        |path, body| match path.ends_with("export=1") {
            true => "<html>".into(),
            false => body,
        },
    ];
    for (at, edit) in edits.into_iter().enumerate() {
        site.with(|world| world.edit = edit);
        let failure = site.visit().whole_list().expect_err("refused");
        assert_eq!(failure.problem, Problem::Garbled, "edit {at}");
    }
}

#[test]
fn small_readers_refuse_what_they_do_not_know() {
    assert_eq!(number("1\u{a0}234 animes"), Some(1234));
    assert_eq!(number("12 34"), Some(12));
    assert_eq!(number("animes"), None);
    assert_eq!(
        decoded("a &amp; b &#039;c&#x27; & d").as_deref(),
        Some("a & b 'c' & d")
    );
    assert_eq!(decoded("&hearts;"), None);
    assert_eq!(Day::read("2002"), Some(Day::Vague));
    assert_eq!(Day::read("00/10/2002"), Some(Day::Vague));
    assert_eq!(Day::read("31/02/2002"), None);
    assert_eq!(
        slug_in("/animes/some+show.html").as_deref(),
        Some("some+show")
    );
    assert_eq!(slug_in("https://example.org/animes/some+show.html"), None);
    assert_eq!(slug_in("/mangas/some+show.html"), None);
}

#[test]
fn nothing_shown_in_a_log_names_the_account_or_a_token() {
    let site = Fake::new(vec![harbor(Some(Line::new("1", 4)))]);
    let rows = site.visit().list().expect("list").rows;
    let body = format!("{USER} {}", key(41, 2));
    site.asked();
    site.with(|world| world.instead = Some((1, page(403, &body))));
    let local = entry("quartz+harbor", Status::Watching, 5);
    let failure = site.send(&local, Clue::default()).expect_err("refused");
    let shown = format!("{rows:?} {failure:?}");
    for secret in [USER, &key(41, 2), &key(41, 3)] {
        assert!(!shown.contains(secret), "{shown}");
    }
}

/// An anime not yet released cannot be added, but its page is shown, at the exact address the site
/// gives.
#[test]
fn a_page_is_shown_as_the_site_writes_its_address() {
    let line = |id: u32, slug: &str, name: &str, meta: &str| {
        format!(
            "<li class=\"ajout_rapide_ligne\" data-id=\"{id}\"><a class=\"ajout_rapide_nom\" \
             href=\"/animes/{slug}.html\">{name}</a>\
             <span class=\"ajout_rapide_meta\">{meta}</span></li>"
        )
    };
    let body = format!(
        "<li class=\"ajout_rapide_titre\">2 résultats</li>{}{}",
        line(1, "quartz+n°8+é", "Quartz N°8 É", "Film - 2027 · Le Quartz"),
        line(2, "quartz", "Quartz", "Inconnu"),
    );
    let answer = answer_in(&body).expect("an answer");
    assert!(answer.whole);
    let [first, second] = answer.rows.as_slice() else {
        panic!("two rows");
    };
    assert_eq!(first.slug, "quartz+n°8+é");
    assert_eq!(first.work.titles, ["Quartz N°8 É", "Le Quartz"]);
    assert_eq!(
        (first.work.year, first.work.format),
        (Some(2027), Some(Format::Film))
    );
    assert_eq!((second.work.year, second.work.format), (None, None));
    assert_eq!(
        fiche_path(&first.slug),
        "/animes/quartz+n%C2%B08+%C3%A9.html"
    );

    let cut = body.replace("2 résultats", "20 résultats (les 20 premiers)");
    assert!(!answer_in(&cut).expect("an answer").whole);
    let none = answer_in("<li class=\"ajout_rapide_titre\">Aucun résultat</li>");
    assert!(none.is_some_and(|none| none.whole && none.rows.is_empty()));
    // Another page is not an empty response.
    assert!(answer_in("<html>Just a moment...</html>").is_none());
}

#[test]
fn a_rewatch_that_is_over_adds_a_viewing_and_keeps_the_rest() {
    let mut line = Line::new("2", 12);
    line.start = "01/01/2025".into();
    line.comment = "à garder".into();
    line.viewings = 2;
    let site = Fake::new(vec![harbor(Some(line.clone())), lantern()]);
    let seen = |status, progress, rewatches| Entry {
        rewatches,
        started_on: day("2025-01-01"),
        finished_on: None,
        ..entry("quartz+harbor", status, progress)
    };
    let going = site.send(&seen(Status::Rewatching, 5, 1), Clue::default());
    assert!(matches!(going, Ok(Outcome::Same(_))), "{going:?}");
    assert!(!site.wrote(), "nothing to tell while it goes on");

    let over = site.send(&seen(Status::Completed, 12, 2), Clue::default());
    assert!(went(&over), "{over:?}");
    let expected = Line {
        viewings: 3,
        ..line
    };
    assert_eq!(site.line(41), Some(expected));
    let again = site.send(&seen(Status::Completed, 12, 2), Clue::default());
    assert!(matches!(again, Ok(Outcome::Same(_))), "{again:?}");
    // More viewings there are left there.
    let fewer = site.send(&seen(Status::Completed, 12, 0), Clue::default());
    assert!(matches!(fewer, Ok(Outcome::Same(_))), "{fewer:?}");
}

/// The page with something else in the place of its bins.
fn without_bins(_: &str, body: String) -> String {
    body.replace("colSupprime(", "colPlie(")
}

/// The page with the address its bins ask for, as another version of it may write them.
fn with_links(_: &str, body: String) -> String {
    let mut out = body;
    for line in [line_of(41), line_of(42)] {
        let bin = format!("colSupprime({line},'");
        let link = format!("xmlGet(x,'/inc/ajax/collection_add.php?del={line}&amp;h=");
        out = out.replace(&bin, &link);
    }
    out
}

fn removal(site: &Fake, entry: &Entry) -> Result<Removed, Failure> {
    let job = Job {
        service: Service::Nautiljon,
        entry: entry.clone(),
        hand: ByHand::default(),
        known: Known::default(),
    };
    remove(&job, &Writer::on(site.visit(), Clue::default()), &|| true)
}

#[test]
fn an_anime_is_removed_by_the_bin_of_its_own_line_and_the_list_read_again() {
    let linked = Fake::new(vec![harbor(Some(Line::new("1", 4))), lantern()]);
    linked.with(|world| world.edit = with_links);
    let site = Fake::new(vec![harbor(Some(Line::new("1", 4))), lantern()]);
    let harbor = entry("quartz+harbor", Status::Watching, 4);
    assert_eq!(removal(&linked, &harbor), Ok(Removed::Done));
    assert_eq!(removal(&site, &harbor), Ok(Removed::Done));
    assert_eq!(site.line(41), None);
    assert!(site.line(42).is_some());
    let asked = site.asked();
    assert_eq!(asked.iter().filter(|asked| writes(asked)).count(), 1);
    assert!(
        asked
            .last()
            .is_some_and(|last| last.contains("/membre/vu,"))
    );
    // Once gone, there is nothing to ask for but the reading.
    assert_eq!(removal(&site, &harbor), Ok(Removed::Absent));
    assert!(!site.wrote());
}

#[test]
fn a_page_without_a_bin_stops_before_anything_is_asked_for() {
    let site = Fake::new(vec![harbor(Some(Line::new("1", 4))), lantern()]);
    site.with(|world| world.edit = without_bins);
    let harbor = entry("quartz+harbor", Status::Watching, 4);
    // No key of another action is used in its place.
    let failure = removal(&site, &harbor).expect_err("no link");
    assert_eq!(failure.problem, Problem::Garbled);
    assert!(!site.wrote());
    assert!(site.line(41).is_some());
    // An anime known only by the ids of the other services is not looked for.
    let failure = removal(&site, &entry("", Status::Watching, 4)).expect_err("no page");
    assert_eq!(failure.problem, Problem::Unidentified);
    assert!(site.asked().is_empty());
}
