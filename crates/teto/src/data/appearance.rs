//! Appearance settings (Settings → Appearance page), ported from the Appearance section of Teto
//! (`crates/state`: `[appearance]`, `[window]`, `[motion]` tables and theme files, plus
//! `crates/views`: Appearance page).
//!
//! Persisted in `config\appearance.json`; user themes live in `config\themes\` (free files or
//! family folders, as in Teto). The bundled themes are the JSON files of `assets\themes`, embedded
//! as they are.
//!
//! Format of a theme file (version 1): `{ "name": "…", "author": "…", "version": 1, "theme": {
//! …colors… } }` where `theme` only contains fields accepted by `ThemeOverrides::is_color`.
//!
//! Not taken over from Teto (documented in the iteration 40 report): `teto://theme/` install links,
//! folder watching, the "Panels" page for rearranging bars, and the interface settings that do not
//! exist here (page width, ambient, player bar, visualizer…).

use std::fs;
use std::io;
use std::path::Path;

use serde::Deserialize;
use ui::{
    Look, MAX_FONT, MAX_TRANSPARENCY, MIN_FONT, Pace, Rounding, RowSize, Stillness, Theme,
    ThemeKind, ThemeOverrides,
};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;

/// System font in the settings: the app's embedded one (Inter).
pub const SYSTEM_FONT: &str = "auto";

/// Persisted appearance settings. The defaults reproduce the former theme hard-coded in
/// `ui::mod::look`: dark, subtle corners, 14 px.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    /// Chosen theme: id of `ThemeKind` (`system`/`dark`/`light`) or id of a theme file (`nord`,
    /// `catppuccin/mocha`…).
    pub theme: String,
    /// Adaptive tint: colors the neutral themes from the poster currently playing.
    pub adaptive_theme: bool,
    /// Chosen icon pack, by its id.
    pub icons: String,
    /// Rounded corners, by their id (`Rounding::from_id`).
    pub rounding: String,
    /// Row height, by its id (`RowSize::from_id`).
    pub row_size: String,
    /// Interface font size, in pixels (capped at rendering).
    pub font_size: f32,
    /// Interface font: `SYSTEM_FONT` or the name of an installed font.
    pub font: String,
    /// Reduced motion, by its id (`Stillness::from_id`).
    pub stillness: String,
    /// Animation pace, by its id (`Pace::from_id`).
    pub pace: String,
    /// Transparent window (the background lets the desktop show through).
    pub transparent: bool,
    /// Transparency intensity (0 opaque → `MAX_TRANSPARENCY`).
    pub transparency: f32,
    /// Blur of the interface treatments (menus, badges…).
    pub blur: bool,
    /// Blur of the desktop behind the transparent window (platform).
    pub blur_window: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_owned(),
            adaptive_theme: false,
            icons: "lucide".to_owned(),
            rounding: Rounding::Subtle.id().to_owned(),
            row_size: RowSize::Regular.id().to_owned(),
            font_size: 14.0,
            font: SYSTEM_FONT.to_owned(),
            stillness: Stillness::System.id().to_owned(),
            pace: Pace::Base.id().to_owned(),
            transparent: false,
            transparency: 0.0,
            blur: true,
            blur_window: false,
        }
    }
}

impl AppearanceSettings {
    /// The appearance to apply, excluding the adaptive tint (added by the interface, which knows
    /// the current poster).
    pub fn look(&self) -> Look {
        Look {
            kind: ThemeKind::from_id(&self.theme),
            rounding: Rounding::from_id(&self.rounding),
            rows: RowSize::from_id(&self.row_size),
            font: self.font_size.clamp(MIN_FONT, MAX_FONT),
            transparent: self.transparent,
            transparency: self.transparency.clamp(0.0, MAX_TRANSPARENCY),
            blur: self.blur,
            blur_window: self.blur_window,
            tint: None,
            tint_secondary: None,
        }
    }

    pub fn stillness(&self) -> Stillness {
        Stillness::from_id(&self.stillness)
    }

    pub fn pace(&self) -> Pace {
        Pace::from_id(&self.pace)
    }

    /// The color overrides of the chosen theme file, or the default.
    pub fn overrides(&self, families: &[ThemeFamily]) -> ThemeOverrides {
        families
            .iter()
            .flat_map(|family| family.variants.iter())
            .find(|variant| variant.id == self.theme)
            .map_or_else(ThemeOverrides::default, |variant| variant.overrides.clone())
    }
}

/// Loads the appearance settings; a missing or unreadable file gives the defaults.
pub fn load_appearance(paths: &AppPaths) -> AppearanceSettings {
    let path = paths.appearance_config();
    match fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(settings) => settings,
            Err(error) => {
                log::warn!("appearance: unreadable settings ({error}); using the defaults");
                AppearanceSettings::default()
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => AppearanceSettings::default(),
        Err(error) => {
            log::warn!("appearance: cannot read the settings ({error}); using the defaults");
            AppearanceSettings::default()
        }
    }
}

/// Saves the appearance settings (atomic write).
pub fn save_appearance(paths: &AppPaths, settings: &AppearanceSettings) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("cannot encode the appearance settings: {error}"),
        )
    })?;
    write_atomic(&paths.appearance_config(), &bytes)
}

// -- Theme files ---------------------------------------------------------

/// The themes bundled with the app, in the order of the Appearance page.
const ORDER: [&str; 15] = [
    "catppuccin/latte",
    "catppuccin/frappe",
    "catppuccin/macchiato",
    "catppuccin/mocha",
    "rose-pine/main",
    "rose-pine/moon",
    "rose-pine/dawn",
    "gruvbox/dark",
    "gruvbox/dark-hard",
    "gruvbox/light",
    "gruvbox/light-hard",
    "solarized/dark",
    "solarized/light",
    "nord",
    "dracula",
];

const BUNDLED: &[(&str, &[u8])] = &[
    (
        "dracula",
        include_bytes!("../../../../assets/themes/dracula.json"),
    ),
    (
        "nord",
        include_bytes!("../../../../assets/themes/nord.json"),
    ),
    (
        "catppuccin/frappe",
        include_bytes!("../../../../assets/themes/catppuccin/frappe.json"),
    ),
    (
        "catppuccin/latte",
        include_bytes!("../../../../assets/themes/catppuccin/latte.json"),
    ),
    (
        "catppuccin/macchiato",
        include_bytes!("../../../../assets/themes/catppuccin/macchiato.json"),
    ),
    (
        "catppuccin/mocha",
        include_bytes!("../../../../assets/themes/catppuccin/mocha.json"),
    ),
    (
        "gruvbox/dark",
        include_bytes!("../../../../assets/themes/gruvbox/dark.json"),
    ),
    (
        "gruvbox/dark-hard",
        include_bytes!("../../../../assets/themes/gruvbox/dark-hard.json"),
    ),
    (
        "gruvbox/light",
        include_bytes!("../../../../assets/themes/gruvbox/light.json"),
    ),
    (
        "gruvbox/light-hard",
        include_bytes!("../../../../assets/themes/gruvbox/light-hard.json"),
    ),
    (
        "rose-pine/dawn",
        include_bytes!("../../../../assets/themes/rose-pine/dawn.json"),
    ),
    (
        "rose-pine/main",
        include_bytes!("../../../../assets/themes/rose-pine/main.json"),
    ),
    (
        "rose-pine/moon",
        include_bytes!("../../../../assets/themes/rose-pine/moon.json"),
    ),
    (
        "solarized/dark",
        include_bytes!("../../../../assets/themes/solarized/dark.json"),
    ),
    (
        "solarized/light",
        include_bytes!("../../../../assets/themes/solarized/light.json"),
    ),
];

/// A theme variant: a file, in a family (its folder, or itself alone).
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeVariant {
    /// Id stored in the settings (`catppuccin/mocha`, `nord`…).
    pub id: String,
    pub family: String,
    /// Name within its family ("Mocha"); the full title when it is alone in its family.
    pub name: String,
    /// Full name given by the file.
    pub title: String,
    pub author: String,
    pub overrides: ThemeOverrides,
    pub bundled: bool,
}

impl ThemeVariant {
    /// The colors of this variant on the base dark palette, enough to paint its card thumbnail.
    pub fn palette(&self) -> Theme {
        Theme::for_kind(ThemeKind::Dark).with_overrides(&self.overrides)
    }
}

/// A theme family as the Appearance page offers it: one name over one or more variants.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeFamily {
    pub id: String,
    pub name: String,
    pub variants: Vec<ThemeVariant>,
    pub bundled: bool,
}

impl ThemeFamily {
    pub fn variant(&self, id: &str) -> Option<&ThemeVariant> {
        self.variants.iter().find(|variant| variant.id == id)
    }
}

#[derive(Deserialize)]
struct ThemeFile {
    name: String,
    author: String,
    version: u32,
    theme: ThemeOverrides,
}

/// Parses a theme file (same checks as Teto: closed fields, version 1, valid colors, non-empty name
/// and author). `id` and `family` are those the caller assigns to the variant.
fn parse_theme(bytes: &[u8], id: &str, family: &str, bundled: bool) -> Option<ThemeVariant> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let object = value.as_object()?;
    if !object
        .keys()
        .all(|field| matches!(field.as_str(), "name" | "author" | "version" | "theme"))
    {
        return None;
    }
    let theme_object = object.get("theme")?.as_object()?;
    if !theme_object
        .keys()
        .all(|field| ThemeOverrides::is_color(field))
    {
        return None;
    }
    let file: ThemeFile = serde_json::from_value(value).ok()?;
    if file.version != 1 {
        return None;
    }
    let title = file.name.trim().to_owned();
    let author = file.author.trim().to_owned();
    if title.is_empty() || author.is_empty() || file.theme.invalid_color().is_some() {
        return None;
    }
    Some(ThemeVariant {
        id: id.to_owned(),
        family: family.to_owned(),
        name: title.clone(),
        title,
        author,
        overrides: file.theme,
        bundled,
    })
}

/// The bundled themes, parsed once on demand (small files).
pub fn bundled_themes() -> Vec<ThemeVariant> {
    let mut themes: Vec<ThemeVariant> = BUNDLED
        .iter()
        .filter_map(|(id, bytes)| {
            let family = id.split_once('/').map_or(*id, |(family, _)| family);
            match parse_theme(bytes, id, family, true) {
                Some(variant) => Some(variant),
                None => {
                    log::warn!("appearance: unreadable built-in theme: {id}");
                    None
                }
            }
        })
        .collect();
    themes.sort_by_key(|theme| {
        let rank = ORDER.iter().position(|id| *id == theme.id);
        (rank.unwrap_or(ORDER.len()), theme.id.clone())
    });
    themes
}

fn reserved(id: &str) -> bool {
    ThemeKind::ALL.iter().any(|kind| kind.id() == id)
}

/// Loads the themes of the user folder (free files and family folders, one level deep); unreadable
/// ones are ignored.
pub fn load_user_themes(directory: &Path) -> Vec<ThemeVariant> {
    fn collect(dir: &Path, out: &mut Vec<(String, std::path::PathBuf, bool)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
        let mut folders: Vec<std::path::PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file()
                && entry.path().extension().is_some_and(|ext| ext == "json")
                && let Some(stem) = entry.path().file_stem().and_then(|s| s.to_str())
            {
                files.push((stem.to_owned(), entry.path()));
            }
        }
        files.sort();
        folders.sort();
        out.extend(files.into_iter().map(|(stem, path)| (stem, path, false)));
        for folder in folders {
            let family = folder
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            let mut inner: Vec<(String, std::path::PathBuf, bool)> = Vec::new();
            collect(&folder, &mut inner);
            out.extend(
                inner
                    .into_iter()
                    .map(|(stem, path, _)| (format!("{family}/{stem}"), path, true)),
            );
        }
    }

    let mut read_entries: Vec<(String, std::path::PathBuf, bool)> = Vec::new();
    collect(directory, &mut read_entries);

    let mut themes = Vec::new();
    for (id, path, in_folder) in read_entries {
        if reserved(&id) {
            continue;
        }
        let family = if in_folder {
            id.split_once('/')
                .map_or_else(|| id.clone(), |(family, _)| family.to_owned())
        } else {
            id.clone()
        };
        if reserved(&family) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        match parse_theme(&bytes, &id, &family, false) {
            Some(variant) => themes.push(variant),
            None => log::warn!("appearance: unreadable user theme: {}", path.display()),
        }
    }
    themes.sort_by(|left, right| left.id.cmp(&right.id));
    themes
}

/// Names a family after the words common to all its titles, and each variant after the rest of its
/// own (port from Teto).
fn name_family(family: &mut ThemeFamily) {
    let titles: Vec<Vec<String>> = family
        .variants
        .iter()
        .map(|variant| {
            variant
                .title
                .split_whitespace()
                .map(str::to_owned)
                .collect()
        })
        .collect();
    let shared = match titles.as_slice() {
        [] | [_] => 0,
        [first, rest @ ..] => (0..first.len())
            .take_while(|&index| {
                rest.iter()
                    .all(|title| title.get(index) == first.get(index))
            })
            .count(),
    };
    family.name = match (shared, titles.as_slice()) {
        (_, [only]) => only.join(" "),
        (0, _) => family.id.clone(),
        (shared, [first, ..]) => first[..shared].join(" "),
        (_, []) => family.id.clone(),
    };
    for (variant, words) in family.variants.iter_mut().zip(&titles) {
        variant.name = match words.get(shared..).filter(|rest| !rest.is_empty()) {
            Some(rest) if titles.len() > 1 => rest.join(" "),
            _ => variant.title.clone(),
        };
    }
}

/// Groups the bundled and user themes into ordered families: bundled first (`ORDER` order), then
/// user themes by name; a user theme replaces the bundled one with the same id.
pub fn catalog(user: &[ThemeVariant]) -> Vec<ThemeFamily> {
    let mut user: Vec<ThemeVariant> = user.to_vec();
    user.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });

    let mut families: Vec<ThemeFamily> = Vec::new();
    for theme in bundled_themes().into_iter().chain(user) {
        match families.iter_mut().find(|family| family.id == theme.family) {
            Some(family) => match family.variants.iter_mut().find(|v| v.id == theme.id) {
                Some(slot) => *slot = theme,
                None => family.variants.push(theme),
            },
            None => families.push(ThemeFamily {
                id: theme.family.clone(),
                name: String::new(),
                bundled: theme.bundled,
                variants: vec![theme],
            }),
        }
    }

    for family in &mut families {
        family.variants.sort_by_key(|variant| {
            let rank = ORDER.iter().position(|id| *id == variant.id);
            (rank.unwrap_or(ORDER.len()), variant.id.clone())
        });
        name_family(family);
    }
    let first_user = families.iter().position(|family| !family.bundled);
    if let Some(start) = first_user {
        families[start..].sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.id.cmp(&right.id))
        });
    }
    families
}

/// Full catalog for the Appearance page: bundled plus user folder.
pub fn load_catalog(paths: &AppPaths) -> Vec<ThemeFamily> {
    catalog(&load_user_themes(&paths.themes_dir()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::dirs::PlatformDirs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "teto-appearance-{}-{}-{}",
                label,
                std::process::id(),
                unique
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("the test folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn paths_under(root: &Path) -> AppPaths {
        AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config-root"),
            data_root: root.join("data-root"),
            cache_root: root.join("cache-root"),
        })
    }

    #[test]
    fn defaults_reproduce_the_previous_look() {
        let settings = AppearanceSettings::default();
        let look = settings.look();
        assert_eq!(look.kind, ThemeKind::Dark);
        assert_eq!(look.rounding, Rounding::Subtle);
        assert_eq!(look.font, 14.0);
        assert_eq!(look.rows, RowSize::Regular);
        assert!(look.blur && !look.transparent && !look.blur_window);
        assert_eq!(settings.stillness(), Stillness::System);
        assert_eq!(settings.pace(), Pace::Base);
    }

    #[test]
    fn settings_round_trip_and_font_is_clamped() {
        let root = TempRoot::new("round-trip");
        let paths = paths_under(root.path());
        let settings = AppearanceSettings {
            theme: "nord".into(),
            font_size: 99.0,
            transparency: 2.0,
            ..AppearanceSettings::default()
        };
        save_appearance(&paths, &settings).expect("written");
        let loaded = load_appearance(&paths);
        assert_eq!(loaded.theme, "nord");
        assert_eq!(loaded.font_size, 99.0);
        // Clamping happens at rendering, not at storage.
        assert_eq!(loaded.look().font, MAX_FONT);
        assert_eq!(loaded.look().transparency, MAX_TRANSPARENCY);
        // Missing file: defaults.
        let other_root = root.path().join("other");
        let other = paths_under(&other_root);
        assert_eq!(load_appearance(&other).theme, "dark");
    }

    #[test]
    fn bundled_themes_parse_and_group_into_families() {
        let families = catalog(&[]);
        assert!(families.len() >= 6, "families: {}", families.len());
        let catppuccin = families
            .iter()
            .find(|family| family.id == "catppuccin")
            .expect("the catppuccin family");
        assert_eq!(catppuccin.variants.len(), 4);
        assert!(catppuccin.bundled);
        // The shared name becomes the family name, the rest names the variants.
        assert_eq!(catppuccin.name, "Catppuccin");
        let nord = families
            .iter()
            .find(|family| family.id == "nord")
            .expect("nord");
        assert_eq!(nord.variants.len(), 1);
        assert!(nord.variants[0].overrides.background.is_some());
    }

    #[test]
    fn invalid_theme_files_are_rejected() {
        let bad_version = br#"{"name":"X","author":"Y","version":2,"theme":{}}"#;
        assert!(parse_theme(bad_version, "x", "x", false).is_none());
        let bad_color = br##"{"name":"X","author":"Y","version":1,"theme":{"nope":"#fff"}}"##;
        assert!(parse_theme(bad_color, "x", "x", false).is_none());
        let bad_value =
            br#"{"name":"X","author":"Y","version":1,"theme":{"primary":"pas-une-couleur"}}"#;
        assert!(parse_theme(bad_value, "x", "x", false).is_none());
        let ok = br##"{"name":"X","author":"Y","version":1,"theme":{"primary":"#ff0000"}}"##;
        assert!(parse_theme(ok, "x", "x", false).is_some());
    }

    #[test]
    fn user_theme_replaces_bundled_with_same_id() {
        let mut user = bundled_themes()
            .into_iter()
            .find(|theme| theme.id == "nord")
            .expect("nord is built in");
        user.bundled = false;
        user.title = "Mon Nord".into();
        let families = catalog(&[user]);
        let nord = families
            .iter()
            .find(|family| family.id == "nord")
            .expect("nord");
        assert_eq!(nord.variants.len(), 1);
        assert_eq!(nord.variants[0].title, "Mon Nord");
        assert!(!nord.variants[0].bundled);
    }
}
