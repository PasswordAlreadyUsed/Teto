//! The marks of the services Teto signs in to, read once from the slug that names them.

use gpui::{App, Hsla, SharedString, rgb};
use i18n::t;
use state::{ListService, sign_in_kind};
use ui::ActiveTheme as _;

/// The brand colours of the services' marks. One without a colour of its own keeps the
/// foreground.
const JELLYFIN: u32 = 0x00a4dc;
const MYANIMELIST: u32 = 0x2e51a2;
const ANILIST: u32 = 0x02a9ff;
const ANNICT: u32 = 0xf85b73;
const BANGUMI: u32 = 0xf09199;

/// A service as its mark draws it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProviderMark {
    Jellyfin,
    MyAnimeList,
    AniList,
    Nautiljon,
    /// One of the services with a [`sign_in_kind`].
    Account(ListService),
}

impl ProviderMark {
    /// The mark of the service `slug` names, if Teto knows it.
    pub(crate) fn of(slug: &str) -> Option<Self> {
        match slug {
            "jellyfin" => Some(Self::Jellyfin),
            "mal" => Some(Self::MyAnimeList),
            "anilist" => Some(Self::AniList),
            "nautiljon" => Some(Self::Nautiljon),
            _ => ListService::ALL
                .into_iter()
                .find(|service| service.id() == slug && sign_in_kind(*service).is_some())
                .map(Self::Account),
        }
    }

    pub(crate) fn name(self) -> SharedString {
        match self {
            Self::Jellyfin => t!("settings-teto-jellyfin"),
            Self::MyAnimeList => t!("settings-teto-mal"),
            Self::AniList => t!("settings-teto-anilist"),
            Self::Nautiljon => t!("settings-teto-nautiljon"),
            Self::Account(service) => service.name().into(),
        }
    }

    pub(crate) fn logo(self) -> &'static str {
        match self {
            Self::Jellyfin => "icons/jellyfin.svg",
            Self::MyAnimeList => "icons/mal.svg",
            Self::AniList => "icons/anilist.svg",
            Self::Nautiljon => "icons/nautiljon.svg",
            Self::Account(service) => match service {
                ListService::MyAnimeList => Self::MyAnimeList.logo(),
                ListService::AniList => Self::AniList.logo(),
                ListService::Nautiljon => Self::Nautiljon.logo(),
                ListService::AniSearch => "icons/anisearch.svg",
                ListService::Shikimori => "icons/shikimori.svg",
                ListService::Annict => "icons/annict.svg",
                ListService::Hikka => "icons/hikka.svg",
                ListService::Bangumi => "icons/bangumi.svg",
            },
        }
    }

    /// The brand colour of the mark.
    pub(crate) fn brand(self, cx: &App) -> Hsla {
        match self {
            Self::Jellyfin => rgb(JELLYFIN).into(),
            Self::MyAnimeList => rgb(MYANIMELIST).into(),
            Self::AniList => rgb(ANILIST).into(),
            Self::Account(ListService::Annict) => rgb(ANNICT).into(),
            Self::Account(ListService::Bangumi) => rgb(BANGUMI).into(),
            Self::Nautiljon | Self::Account(_) => cx.theme().foreground,
        }
    }
}
