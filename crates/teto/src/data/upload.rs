//! What the user has decided about synchronizations and uploads, `config\upload.json`.
//!
//! In automatic mode, a connected account receives what is seen, as long as the user has not said
//! no; a no remains a no. A site without an API always waits for a yes, and in manual mode all of
//! them wait.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;

use serde::{Deserialize, Serialize};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::pace::Pace;
use crate::domain::upload::Service;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadSettings {
    /// The services allowed by the user.
    pub send_to: BTreeSet<Service>,
    /// Those refused by the user. A service in neither list was not decided: files from before this
    /// field only recorded yeses.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub never: BTreeSet<Service>,
    /// Read nothing and send nothing of what is missing without the user asking for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub manual: bool,
    /// The local list already contained an anime: empty, it is not new but lost.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub had_list: bool,
    /// The services where the user accepted a first copy of their list: the rest is added there
    /// without asking.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub copied: BTreeSet<Service>,
    /// The pace of sites without an API.
    #[serde(default)]
    pub pace: Pace,
    /// This pace was set by the user. Without this, a saved value is only the one that was proposed
    /// at the time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pace_chosen: bool,
    /// When each token that is only valid for a while was saved, in milliseconds.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub token_since: BTreeMap<Service, i64>,
}

/// The wait between two anime, in minutes, first proposed and written into the files.
const FORMER_MINUTES: u32 = 3;

impl UploadSettings {
    /// True if uploads to `service` are allowed.
    pub fn sends_to(&self, service: Service) -> bool {
        let undecided = !self.never.contains(&service) && !service.is_unofficial();
        self.send_to.contains(&service) || (undecided && !self.manual)
    }

    /// Records what the user decided for `service`.
    pub fn decide(&mut self, service: Service, on: bool) {
        let (yes, no) = match on {
            true => (&mut self.send_to, &mut self.never),
            false => (&mut self.never, &mut self.send_to),
        };
        no.remove(&service);
        yes.insert(service);
    }

    /// Records the pace chosen by the user.
    pub fn choose_pace(&mut self, pace: Pace) {
        self.pace = pace.bounded();
        self.pace_chosen = true;
    }

    /// The same, without the old proposed wait if nobody chose it.
    fn brought_up_to_date(mut self) -> Self {
        if !self.pace_chosen && self.pace.anime_minutes == FORMER_MINUTES {
            self.pace.anime_minutes = Pace::default().anime_minutes;
        }
        self
    }

    /// Nothing is allowed: an unreadable file may have contained a no.
    fn nothing() -> Self {
        Self {
            never: Service::ALL.into(),
            ..Self::default()
        }
    }
}

/// Loads the settings. An unreadable file allows no upload.
pub fn load_uploads(paths: &AppPaths) -> UploadSettings {
    match fs::read(paths.upload_config()) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .unwrap_or_else(|error| {
                log::warn!("teto: cannot read the upload settings ({error}), nothing is sent");
                UploadSettings::nothing()
            })
            .brought_up_to_date(),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                log::warn!("teto: cannot open the upload settings ({error}), nothing is sent");
                return UploadSettings::nothing();
            }
            UploadSettings::default()
        }
    }
}

/// Saves the settings (atomic write).
pub fn save_uploads(paths: &AppPaths, settings: &UploadSettings) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(settings)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_atomic(&paths.upload_config(), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::dirs::PlatformDirs;

    #[test]
    fn nothing_is_sent_until_a_service_is_allowed_and_never_on_a_doubt() {
        let root = std::env::temp_dir().join(format!("teto-upload-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let paths = AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config"),
            data_root: root.join("data"),
            cache_root: root.join("cache"),
        });
        paths.ensure_layout().expect("folders");
        assert!(load_uploads(&paths).send_to.is_empty());

        let allowed = UploadSettings {
            send_to: BTreeSet::from([Service::AniList]),
            pace: Pace {
                per_hour: 5,
                ..Pace::default()
            },
            ..UploadSettings::default()
        };
        save_uploads(&paths, &allowed).expect("saved");
        assert_eq!(load_uploads(&paths), allowed);

        for broken in ["", "{", "[]", r#"{"send_to":["elsewhere"]}"#] {
            fs::write(paths.upload_config(), broken).expect("written");
            let read = load_uploads(&paths);
            assert!(read.send_to.is_empty(), "{broken}");
            assert!(!Service::ALL.iter().any(|service| read.sends_to(*service)));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_wait_nobody_chose_follows_the_new_default_and_a_chosen_one_stays() {
        let read = |text: &str| {
            let settings: UploadSettings = serde_json::from_str(text).expect("settings");
            settings.brought_up_to_date()
        };
        let old = |minutes: u32| {
            read(&format!(
                r#"{{"send_to":[],"pace":{{"request_secs":7,"anime_minutes":{minutes},"per_hour":12}}}}"#
            ))
            .pace
        };
        assert_eq!((old(3).anime_minutes, old(3).request_secs), (2, 7));
        assert_eq!(
            [1, 2, 5].map(|minutes| old(minutes).anime_minutes),
            [1, 2, 5]
        );
        // Three minutes chosen since then are three minutes, after a restart too.
        let mut settings = UploadSettings::default();
        settings.choose_pace(Pace {
            anime_minutes: 3,
            ..Pace::default()
        });
        let saved = serde_json::to_string(&settings).expect("json");
        assert_eq!(read(&saved).pace.anime_minutes, 3);
    }

    #[test]
    fn an_account_is_sent_to_unless_the_user_said_no_and_a_site_without_an_api_once_they_said_yes()
    {
        let sent = |settings: &UploadSettings| Service::ALL.map(|of| settings.sends_to(of));
        let mut settings = UploadSettings::default();
        assert_eq!(
            sent(&settings),
            [true, true, false, true, true, true, true, true]
        );
        settings.decide(Service::MyAnimeList, false);
        settings.decide(Service::Nautiljon, true);
        let saved = serde_json::to_string(&settings).expect("json");
        let mut read: UploadSettings = serde_json::from_str(&saved).expect("settings");
        assert_eq!(
            sent(&read),
            [false, true, true, true, true, true, true, true]
        );
        // By hand, only what was allowed.
        read.manual = true;
        assert_eq!(
            sent(&read),
            [false, false, true, false, false, false, false, false]
        );
        // A file from before says who is allowed, and nothing of the others.
        let old: UploadSettings =
            serde_json::from_str(r#"{"send_to":["anilist"]}"#).expect("settings");
        assert_eq!(
            sent(&old),
            [true, true, false, true, true, true, true, true]
        );
    }
}
