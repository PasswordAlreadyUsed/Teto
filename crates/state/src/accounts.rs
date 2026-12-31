//! The accounts of the services that are all reached the same way: what they sign in with, in the
//! vault, and what reads and writes their lists.
//!
//! MyAnimeList, AniList and Nautiljon came first and keep the keys they always had. Everything
//! here blocks but [`sign_in_kind`] and [`keys`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use teto_core::data::paths::AppPaths;
use teto_core::domain::crosswalk::Table;
use teto_core::domain::odb::OfflineDb;
use teto_core::domain::upload::{Problem, Service};
use teto_core::platform::{open_url, secret_store};
use teto_core::services::api::{Described, Listed};
use teto_core::services::crosswalk::{self, Ids};
use teto_core::services::mal::Renew;
use teto_core::services::oauth::{self, Provider, Tokens};
use teto_core::services::upload::{Failure, ListWriter};
use teto_core::services::{anisearch, annict, bangumi, hikka, shikimori};

use crate::teto::load_secret;
use crate::upload::problem_key;

/// Where the secrets of one account are in the vault.
pub(crate) struct Keys {
    /// What names the application its user registered on the service.
    pub client: &'static str,
    pub secret: &'static str,
    pub access: &'static str,
    pub refresh: &'static str,
}

/// How an account is signed in to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInKind {
    /// In the browser, through an application its user registers on the service.
    Browser,
    /// With a token its user makes on the service and pastes.
    Token,
}

/// How `service` is signed in to, for the ones this module holds.
pub fn sign_in_kind(service: Service) -> Option<SignInKind> {
    match service {
        Service::MyAnimeList | Service::AniList | Service::Nautiljon => None,
        Service::AniSearch | Service::Shikimori | Service::Hikka => Some(SignInKind::Browser),
        Service::Annict | Service::Bangumi => Some(SignInKind::Token),
    }
}

/// The page of `service` where its user registers the application, or makes the token.
pub fn sign_in_page(service: Service) -> Option<&'static str> {
    match service {
        Service::Nautiljon => None,
        Service::MyAnimeList => Some("https://myanimelist.net/apiconfig"),
        Service::AniList => Some("https://anilist.co/settings/developer"),
        Service::AniSearch => Some("https://www.anisearch.com/usercp/apps/create"),
        Service::Shikimori => Some("https://shikimori.io/oauth/applications"),
        Service::Hikka => Some("https://hikka.io/settings/applications/clients"),
        Service::Annict => Some(annict::TOKEN_PAGE),
        Service::Bangumi => Some(bangumi::TOKEN_PAGE),
    }
}

/// The address its user gives the application they register on `service`, which the browser comes
/// back to.
pub fn sign_in_address(service: Service) -> Option<&'static str> {
    match service {
        Service::AniSearch => Some(anisearch::PROVIDER.redirect),
        Service::Shikimori => Some(shikimori::PROVIDER.redirect),
        Service::Hikka => Some(hikka::REDIRECT_URI),
        _ => None,
    }
}

pub(crate) fn keys(service: Service) -> Option<Keys> {
    macro_rules! keys {
        ($id:literal) => {
            Some(Keys {
                client: concat!($id, ".client_id"),
                secret: concat!($id, ".client_secret"),
                access: concat!($id, ".access_token"),
                refresh: concat!($id, ".refresh_token"),
            })
        };
    }
    match service {
        Service::MyAnimeList | Service::AniList | Service::Nautiljon => None,
        Service::AniSearch => keys!("anisearch"),
        Service::Shikimori => keys!("shikimori"),
        Service::Annict => keys!("annict"),
        Service::Hikka => keys!("hikka"),
        Service::Bangumi => keys!("bangumi"),
    }
}

/// The token of a service that is signed in to with nothing else.
pub(crate) fn token_key(service: Service) -> &'static [&'static str] {
    match service {
        Service::AniSearch => &["anisearch.access_token"],
        Service::Shikimori => &["shikimori.access_token"],
        Service::Annict => &["annict.access_token"],
        Service::Hikka => &["hikka.access_token"],
        Service::Bangumi => &["bangumi.access_token"],
        Service::MyAnimeList | Service::AniList | Service::Nautiljon => &[],
    }
}

/// Why a sign-in failed, as it is told.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// In the words of what refused it.
    Said(String),
    /// By a Fluent key.
    Key(&'static str),
}

impl From<Failure> for Refused {
    fn from(failure: Failure) -> Self {
        Self::Key(problem_key(&failure.problem))
    }
}

impl From<String> for Refused {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}

/// The signed-in account of a service.
pub(crate) enum Account {
    AniSearch(anisearch::Account),
    Shikimori(shikimori::Account),
    Annict(annict::Account),
    Hikka(hikka::Account),
    Bangumi(bangumi::Account),
}

impl Account {
    /// The account whose token is in the vault. `None` for a service this module does not hold.
    pub fn open(paths: &AppPaths, service: Service) -> Option<Result<Self, Failure>> {
        let keys = keys(service)?;
        let Some(token) = load_secret(paths, keys.access) else {
            return Some(Err(Problem::SignIn.into()));
        };
        // Without its table nothing says which anime is which there: it is read again later.
        let table = |table: Table| -> Result<Ids, Failure> {
            Ok(crosswalk::ids(paths, table).ok_or(Problem::Offline)?)
        };
        let renew = |provider: &'static Provider| -> Renew {
            let paths = paths.clone();
            Box::new(move |stale| renewed(&paths, service, stale, &|c, t| provider.renew(c, t)))
        };
        Some(match service {
            Service::AniSearch => {
                let account = anisearch::Account::new(token, renew(&anisearch::PROVIDER));
                Ok(Self::AniSearch(account))
            }
            Service::Shikimori => {
                let account = shikimori::Account::new(token, renew(&shikimori::PROVIDER));
                Ok(Self::Shikimori(account))
            }
            Service::Annict => {
                table(Table::Annict).map(|ids| Self::Annict(annict::Account::new(token, ids)))
            }
            Service::Hikka => Ok(Self::Hikka(hikka::Account::new(token))),
            Service::Bangumi => {
                table(Table::Bangumi).map(|ids| Self::Bangumi(bangumi::Account::new(token, ids)))
            }
            Service::MyAnimeList | Service::AniList | Service::Nautiljon => return None,
        })
    }

    pub fn name(&self) -> Result<String, Failure> {
        match self {
            Self::AniSearch(account) => account.name(),
            Self::Shikimori(account) => account.name(),
            Self::Annict(account) => account.name(),
            Self::Hikka(account) => account.name(),
            Self::Bangumi(account) => account.name(),
        }
    }

    /// The whole list. `odb` names the anime of the services that give no title.
    pub fn list(&self, odb: Option<&OfflineDb>) -> Result<Listed, Failure> {
        let describe = |mal: u32| {
            let known = odb?.by_mal_id(mal)?;
            Some(Described {
                title: known.title.clone(),
                total: known.episodes,
            })
        };
        match self {
            Self::AniSearch(account) => account.list(&describe),
            Self::Shikimori(account) => account.list(&describe),
            Self::Annict(account) => account.list(&describe),
            Self::Hikka(account) => account.list(&describe),
            Self::Bangumi(account) => account.list(&describe),
        }
    }

    pub fn writer(self) -> Box<dyn ListWriter> {
        match self {
            Self::AniSearch(account) => Box::new(account),
            Self::Shikimori(account) => Box::new(account),
            Self::Annict(account) => Box::new(account),
            Self::Hikka(account) => Box::new(account),
            Self::Bangumi(account) => Box::new(account),
        }
    }
}

/// The name of the account whose token is in the vault, asked of its service.
pub(crate) fn validate(paths: &AppPaths, service: Service) -> Result<String, Refused> {
    let account = Account::open(paths, service).ok_or(Refused::Key("upload-problem-sign-in"))?;
    Ok(account?.name()?)
}

/// The whole sign-in in the browser: waits for what it brings back, trades it for a token, keeps
/// it, and gives the name of the account.
pub(crate) fn browser_sign_in(
    paths: &AppPaths,
    service: Service,
    cancel: &AtomicBool,
) -> Result<String, Refused> {
    let keys = keys(service).ok_or(Refused::Key("upload-problem-sign-in"))?;
    let need =
        |key: &str| load_secret(paths, key).ok_or(Refused::Key("settings-account-incomplete"));
    let (client, secret) = (need(keys.client)?, need(keys.secret)?);
    let provider = match service {
        Service::AniSearch => Some(&anisearch::PROVIDER),
        Service::Shikimori => Some(&shikimori::PROVIDER),
        _ => None,
    };
    let said = |error: oauth::CallbackError| Refused::Said(error.to_string());
    let listener = oauth::bind(oauth::CALLBACK_ADDRESS, cancel).map_err(said)?;
    let (state, verifier) = (oauth::random_token(32), oauth::random_token(64));
    let (url, brought) = match provider {
        Some(provider) => (provider.authorize_url(&client, &verifier, &state), "code"),
        // It hands nothing back of what it was asked with, a state included.
        None => (hikka::authorize_url(&client), hikka::BROUGHT),
    };
    open_url(&url).map_err(|error| Refused::Said(error.to_string()))?;
    let code =
        oauth::wait_for(&listener, brought, &state, cancel, oauth::CALLBACK_WAIT).map_err(said)?;
    drop(listener);
    let tokens = match provider {
        Some(provider) => provider.exchange((&client, Some(&secret)), &code, &verifier)?,
        None => Tokens {
            access: hikka::exchange(&secret, &code)?,
            refresh: None,
        },
    };
    if cancel.load(Ordering::Relaxed) {
        return Err(said(oauth::CallbackError::Cancelled));
    }
    keep(paths, &keys, &tokens)?;
    validate(paths, service)
}

/// Keeps fresh tokens, and drops what the ones before left.
fn keep(paths: &AppPaths, keys: &Keys, tokens: &Tokens) -> Result<(), String> {
    let store = secret_store(&paths.secrets_dir());
    let put = |key: &str, value: &str| store.store(key, value.as_bytes());
    put(keys.access, &tokens.access).map_err(|error| error.to_string())?;
    match &tokens.refresh {
        Some(refresh) => put(keys.refresh, refresh).map_err(|error| error.to_string())?,
        None => {
            let _ = store.remove(keys.refresh);
        }
    }
    Ok(())
}

/// What trades a client and a refresh token for new tokens.
type Trade<'a> = &'a dyn Fn((&str, Option<&str>), &str) -> Result<Tokens, Failure>;

/// A new token in the place of `stale`, which was refused. Renewing spends the refresh token, so
/// one task does it at a time, and the others take the token it got.
fn renewed(
    paths: &AppPaths,
    service: Service,
    stale: &str,
    trade: Trade,
) -> Result<String, Failure> {
    static RENEWING: Mutex<()> = Mutex::new(());
    let _one = RENEWING.lock().unwrap_or_else(PoisonError::into_inner);
    let keys = keys(service).ok_or(Problem::SignIn)?;
    let load = |key: &str| load_secret(paths, key);
    if let Some(token) = load(keys.access).filter(|now| now != stale) {
        return Ok(token);
    }
    let (Some(client), Some(refresh)) = (load(keys.client), load(keys.refresh)) else {
        return Err(Problem::SignIn.into());
    };
    let secret = load(keys.secret);
    let mut tokens = trade((&client, secret.as_deref()), &refresh)?;
    // A service that says nothing of it lets the same one serve again.
    tokens.refresh.get_or_insert(refresh);
    if let Err(error) = keep(paths, &keys, &tokens) {
        log::warn!("teto: cannot keep a renewed token ({error})");
    }
    Ok(tokens.access)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use teto_core::platform::dirs::PlatformDirs;

    use super::*;

    #[test]
    fn every_account_has_its_own_place_in_the_vault() {
        let mut places: Vec<&str> = Vec::new();
        for service in Service::ALL {
            assert_eq!(keys(service).is_some(), sign_in_kind(service).is_some());
            assert_eq!(service.is_unofficial(), sign_in_page(service).is_none());
            let browser = sign_in_kind(service) == Some(SignInKind::Browser);
            assert_eq!(browser, sign_in_address(service).is_some());
            let Some(keys) = keys(service) else {
                assert!(token_key(service).is_empty());
                continue;
            };
            assert_eq!(token_key(service), [keys.access]);
            places.extend([keys.client, keys.secret, keys.access, keys.refresh]);
        }
        let count = places.len();
        places.sort_unstable();
        places.dedup();
        assert_eq!((places.len(), count), (20, 20));
    }

    #[test]
    fn a_token_is_renewed_once_for_everyone_it_was_refused_to() {
        let root = std::env::temp_dir().join(format!("teto-accounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config"),
            data_root: root.join("data"),
            cache_root: root.join("cache"),
        });
        paths.ensure_layout().expect("folders");
        let service = Service::Shikimori;
        let of = keys(service).expect("keys");
        let store = secret_store(&paths.secrets_dir());
        for (key, value) in [
            (of.client, "id"),
            (of.secret, "secret"),
            (of.access, "old"),
            (of.refresh, "first"),
        ] {
            store.store(key, value.as_bytes()).expect("stored");
        }
        let traded = Cell::new(0);
        let trade = |client: (&str, Option<&str>), refresh: &str| {
            assert_eq!((client, refresh), (("id", Some("secret")), "first"));
            traded.set(traded.get() + 1);
            Ok(Tokens {
                access: "new".to_owned(),
                refresh: Some("second".to_owned()),
            })
        };
        for _ in 0..2 {
            let token = renewed(&paths, service, "old", &trade).expect("renewed");
            assert_eq!(token, "new");
        }
        assert_eq!(traded.get(), 1);
        assert_eq!(load_secret(&paths, of.refresh).as_deref(), Some("second"));

        // Nothing to renew with: the user signs in again.
        store.remove(of.refresh).expect("removed");
        let failure = renewed(&paths, service, "new", &trade).expect_err("refused");
        assert_eq!(failure.problem, Problem::SignIn);
        let _ = std::fs::remove_dir_all(&root);
    }
}
