//! The HTTP client gpui asks for its images. The only
//! remote pictures are the anime posters Teto resolves (AniList, MyAnimeList and Nautiljon): the
//! client serves plain HTTPS `GET`s through Teto's bounded image downloads and refuses everything
//! else.

use std::pin::Pin;

use anyhow::{anyhow, bail};
use futures::channel::oneshot;
use gpui::http_client::http::{HeaderValue, Method, StatusCode};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url};

type Sent = Pin<Box<dyn Future<Output = anyhow::Result<Response<AsyncBody>>> + Send>>;

/// A client that only fetches posters: one worker thread per request, because the download is
/// blocking and a cover grid never asks for more than a handful at once.
pub struct Client {
    user_agent: HeaderValue,
}

impl Client {
    pub fn new() -> Self {
        Self {
            user_agent: HeaderValue::from_static("teto"),
        }
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

/// Fetches the bytes of one poster. Nautiljon sits behind Cloudflare, which refuses the plain HTTP
/// client, so its images go through Teto's own downloader; every other host is a plain CDN.
fn fetch(url: &str) -> anyhow::Result<Vec<u8>> {
    let nautiljon = Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .host_str()
                .map(|host| host.ends_with("nautiljon.com"))
        })
        .unwrap_or(false);
    match nautiljon {
        true => teto_core::services::nautiljon::download_image(url)
            .ok_or_else(|| anyhow!("poster download failed: nautiljon refused the image")),
        false => teto_core::services::anilist::download_image(url)
            .map_err(|error| anyhow!("poster download failed: {error}")),
    }
}

/// Downloads `url` on a worker thread and hands the bytes back as a `200` response.
fn download(url: String) -> Sent {
    let (sender, receiver) = oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("poster-download".into())
        .spawn(move || {
            let _ = sender.send(fetch(&url));
        });
    Box::pin(async move {
        if let Err(error) = spawned {
            bail!("cannot start the poster download: {error}");
        }
        let bytes = receiver
            .await
            .map_err(|_| anyhow!("poster download dropped"))??;
        Ok(Response::builder()
            .status(StatusCode::OK)
            .body(AsyncBody::from(bytes))?)
    })
}

impl HttpClient for Client {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(&self, request: Request<AsyncBody>) -> Sent {
        match request.method() == Method::GET {
            true => download(request.uri().to_string()),
            false => Box::pin(async move { Err(anyhow!("only GET is served by the frontend")) }),
        }
    }
}
