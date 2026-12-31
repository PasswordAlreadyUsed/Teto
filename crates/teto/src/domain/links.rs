//! Public page addresses of an anime on each service.
//!
//! The detection screen links the retained work to its MyAnimeList, AniList, AniDB and Nautiljon pages.
//! Nothing is derived beyond what the identifiers or the verified Nautiljon
//! slug already say: a missing identifier gives no link.
//!
//! The other services follow once an account is signed in to.

use crate::domain::odb::id_from_source;

/// Percent-encodes a part of an address (RFC 3986).
pub fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// aniSearch page of an anime, in the German of the site.
pub fn anisearch_url(id: u32) -> String {
    format!("https://www.anisearch.de/anime/{id}")
}

/// Shikimori page of an anime, which it names by its MyAnimeList id.
pub fn shikimori_url(mal: u32) -> String {
    format!("https://shikimori.io/animes/{mal}")
}

/// Annict page of an anime.
pub fn annict_url(id: u32) -> String {
    format!("https://annict.com/works/{id}")
}

/// Hikka page of an anime.
pub fn hikka_url(slug: &str) -> String {
    format!("https://hikka.io/anime/{}", url_encode(slug))
}

/// Bangumi page of an anime.
pub fn bangumi_url(id: u32) -> String {
    format!("https://bgm.tv/subject/{id}")
}

/// MyAnimeList page of an anime.
pub fn mal_url(id: u32) -> String {
    format!("https://myanimelist.net/anime/{id}")
}

/// AniList page of an anime.
pub fn anilist_url(id: u32) -> String {
    format!("https://anilist.co/anime/{id}")
}

/// AniDB page of an anime.
pub fn anidb_url(id: u32) -> String {
    format!("https://anidb.net/anime/{id}")
}

/// Nautiljon page (`/animes/<slug>.html`) from the slug of its sheet, in the
/// site's own form (`dr.+stone+new+world`).
pub fn nautiljon_url(slug: &str) -> String {
    format!("https://www.nautiljon.com/animes/{slug}.html")
}

/// The MyAnimeList id in what was typed: the number alone, or the address of the anime's page.
pub fn read_mal_id(text: &str) -> Option<u32> {
    read_id(text, "myanimelist.net")
}

/// The AniList id in what was typed: the number alone, or the address of the anime's page.
pub fn read_anilist_id(text: &str) -> Option<u32> {
    read_id(text, "anilist.co")
}

fn read_id(text: &str, host: &str) -> Option<u32> {
    let text = text.trim();
    let id = text.parse().ok().or_else(|| id_from_source(text, host));
    id.filter(|id| *id > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_read_alone_or_in_the_address_of_its_own_service() {
        assert_eq!(read_mal_id(" 41491 "), Some(41491));
        let page = "https://myanimelist.net/anime/41491/Some_Show?q=1";
        assert_eq!(read_mal_id(page), Some(41491));
        assert_eq!(
            read_anilist_id("anilist.co/anime/116752/some-show/"),
            Some(116752)
        );
        assert_eq!(read_anilist_id(page), None);
        for wrong in ["", "0", "Some Show", "https://myanimelist.net/manga/3"] {
            assert_eq!(read_mal_id(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn urls_follow_each_services_scheme() {
        assert_eq!(mal_url(116752), "https://myanimelist.net/anime/116752");
        assert_eq!(anilist_url(116752), "https://anilist.co/anime/116752");
        assert_eq!(anidb_url(15459), "https://anidb.net/anime/15459");
        assert_eq!(
            nautiljon_url("dr.+stone+new+world"),
            "https://www.nautiljon.com/animes/dr.+stone+new+world.html"
        );
        assert_eq!(anisearch_url(7), "https://www.anisearch.de/anime/7");
        assert_eq!(shikimori_url(7), "https://shikimori.io/animes/7");
        assert_eq!(bangumi_url(7), "https://bgm.tv/subject/7");
        assert_eq!(annict_url(7), "https://annict.com/works/7");
        assert_eq!(
            hikka_url("some-show-1a"),
            "https://hikka.io/anime/some-show-1a"
        );
    }
}
