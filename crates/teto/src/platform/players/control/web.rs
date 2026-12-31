//! The web interfaces of VLC and of MPC-HC / MPC-BE, asked on 127.0.0.1 only.
//!
//! VLC: `share/lua/http/requests/README.txt`, with `lua/intf/modules/httprequests.lua` for the
//! answers. MPC: `WebClientSocket.cpp` (HC) and `WebClient.cpp` (BE), whose `/variables.html`
//! and `/command.html` are the same.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;
use zeroize::Zeroizing;

use super::{
    Abilities, Order, OrderError, Reading, Remote, Web, file_of_uri, streamed, uri_of_file,
};
use crate::domain::spoken::Language;
use crate::platform::browsers::MediaState;

const WAIT: Duration = Duration::from_millis(1000);
const MAX_ANSWER: u64 = 4 * 1024 * 1024;

/// The `WM_COMMAND` numbers of MPC, the same in both forks (`resource.h`).
const PLAY: u32 = 887;
const PAUSE: u32 = 888;
const PREVIOUS_FILE: u32 = 919;
const NEXT_FILE: u32 = 920;

pub(super) struct Vlc {
    port: u16,
    password: Zeroizing<String>,
}

impl Vlc {
    pub(super) fn new(port: u16, password: Zeroizing<String>) -> Self {
        Self { port, password }
    }

    fn ask(&self, page: &str) -> Result<Value, OrderError> {
        // The name is empty, only the password counts.
        let secret = Zeroizing::new(format!(":{}", self.password.as_str()));
        let secret = Zeroizing::new(format!("Basic {}", STANDARD.encode(secret.as_bytes())));
        let answer = get(self.port, page, Some(&secret))?;
        serde_json::from_str(&answer).map_err(|_| OrderError::NotConnected)
    }
}

impl Remote for Vlc {
    fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
        let status = self.ask("/requests/status.json")?;
        let state = match status["state"].as_str() {
            Some("playing") => MediaState::Playing,
            Some("paused") => MediaState::Paused,
            _ => return Ok(None),
        };
        let playlist = self.ask("/requests/playlist.json")?;
        Ok(Some(vlc_reading(&status, state, &playlist)))
    }

    fn send(&mut self, order: Order) -> Result<(), OrderError> {
        let command = match order {
            Order::Pause => "pl_forcepause".to_owned(),
            Order::Resume => "pl_forceresume".to_owned(),
            // It counts whole seconds.
            Order::Seek(to) => format!("seek&val={}", to.as_secs_f64().round()),
            Order::Next => "pl_next".to_owned(),
            Order::Previous => "pl_previous".to_owned(),
        };
        self.ask(&format!("/requests/status.json?command={command}"))
            .map(|_| ())
    }

    fn open(&mut self, path: &Path) -> Result<(), OrderError> {
        let uri = uri_of_file(path).ok_or(OrderError::NoNeighbour)?;
        // The address is itself a value in the address of the request.
        let uri = uri.replace('%', "%25");
        self.ask(&format!(
            "/requests/status.json?command=in_play&input={uri}"
        ))
        .map(|_| ())
    }
}

fn vlc_reading(status: &Value, state: MediaState, playlist: &Value) -> Reading {
    let meta = &status["information"]["category"]["meta"];
    let text = |name: &str| {
        meta[name]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let duration = seconds(&status["length"]).filter(|length| !length.is_zero());
    let mut items = Vec::new();
    let mut at = None;
    vlc_items(playlist, 0, &mut items, &mut at);
    // In a random order, the neighbour in the list is not the next file.
    let ordered = status["random"] != true;
    Reading {
        path: at.and_then(|at| file_of_uri(items[at])),
        streamed: at.and_then(|at| streamed(items[at])),
        web: at.and_then(|at| Web::of(items[at])),
        title: text("title").or_else(|| text("filename")),
        state: Some(state),
        position: seconds(&status["time"]),
        duration,
        language: vlc_language(status),
        can: Abilities {
            pause: true,
            resume: true,
            seek: duration.is_some(),
            next: ordered && at.is_some_and(|at| at + 1 < items.len()),
            previous: ordered && at.is_some_and(|at| at > 0),
        },
    }
}

/// The language of the only audio track. VLC lists every track and does not say which one plays,
/// so several say nothing. In another language than English VLC translates the labels too, and
/// then nothing is read.
fn vlc_language(status: &Value) -> Option<Language> {
    let parts = status["information"]["category"].as_object()?;
    let mut tracks = parts.values().filter(|part| part["Type"] == "Audio");
    let only = tracks.next()?;
    let language = tracks.next().is_none().then(|| only["Language"].as_str())?;
    language.and_then(Language::of_track)
}

/// Lists the addresses of the branch of the playlist that holds what plays, and where it is.
/// The other branches (the media library, the network) are not what "next" goes through.
fn vlc_items<'a>(
    node: &'a Value,
    depth: usize,
    items: &mut Vec<&'a str>,
    current: &mut Option<usize>,
) {
    let Some(children) = node["children"].as_array().filter(|_| depth < 16) else {
        if let Some(uri) = node["uri"].as_str() {
            if node["current"] == "current" {
                *current = Some(items.len());
            }
            items.push(uri);
        }
        return;
    };
    for child in children {
        // The first level is the root's branches.
        if depth == 0 {
            if current.is_some() {
                return;
            }
            items.clear();
        }
        vlc_items(child, depth + 1, items, current);
    }
}

pub(super) struct Mpc {
    port: u16,
}

impl Mpc {
    pub(super) fn new(port: u16) -> Self {
        Self { port }
    }
}

impl Remote for Mpc {
    fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
        let page = get(self.port, "/variables.html", None)?;
        mpc_reading(&page).ok_or(OrderError::NotConnected)
    }

    fn send(&mut self, order: Order) -> Result<(), OrderError> {
        let command = match order {
            Order::Pause => PAUSE.to_string(),
            Order::Resume => PLAY.to_string(),
            Order::Seek(to) => {
                let seconds = to.as_secs();
                format!(
                    "-1&position={}:{:02}:{:02}.{:03}",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60,
                    to.subsec_millis()
                )
            }
            Order::Next => NEXT_FILE.to_string(),
            Order::Previous => PREVIOUS_FILE.to_string(),
        };
        get(
            self.port,
            &format!("/command.html?wm_command={command}"),
            None,
        )
        .map(|_| ())
    }
}

/// Reads `/variables.html`; `None` when it is not that page, `Some(None)` when nothing plays.
fn mpc_reading(page: &str) -> Option<Option<Reading>> {
    let field = |id: &str| {
        let start = format!("<p id=\"{id}\">");
        let at = page.find(&start)? + start.len();
        let end = page[at..].find("</p>")?;
        Some(unescaped(page[at..at + end].trim()))
    };
    let state = match field("state")?.as_str() {
        "1" => MediaState::Paused,
        "2" => MediaState::Playing,
        _ => return Some(None),
    };
    let millis = |id| {
        field(id)
            .and_then(|text| text.parse().ok())
            .map(Duration::from_millis)
    };
    let text = |id| field(id).filter(|text| !text.is_empty());
    let duration = millis("duration").filter(|duration| !duration.is_zero());
    Some(Some(Reading {
        path: text("filepath")
            .filter(|path| !path.contains("://"))
            .map(PathBuf::from),
        streamed: text("filepath").and_then(|path| streamed(&path)),
        web: text("filepath").and_then(|path| Web::of(&path)),
        title: text("file"),
        state: Some(state),
        position: millis("position"),
        duration,
        // MPC-HC alone fills it.
        language: text("audiotrack").and_then(|track| Language::of_track(&track)),
        // The page does not say whether the folder or the playlist has another file.
        can: Abilities {
            pause: true,
            resume: true,
            seek: duration.is_some(),
            next: true,
            previous: true,
        },
    }))
}

fn unescaped(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&amp;", "&")
}

/// Gets a page of this computer: no proxy, no redirection, nothing encrypted to set up.
fn get(port: u16, page: &str, authorization: Option<&str>) -> Result<String, OrderError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(WAIT))
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = agent.get(format!("http://127.0.0.1:{port}{page}"));
    if let Some(authorization) = authorization {
        request = request.header("Authorization", authorization);
    }
    // The error of `ureq` is dropped: it may quote the address.
    let mut answer = request.call().map_err(|error| match error {
        ureq::Error::Timeout(_) => OrderError::NoAnswer,
        _ => OrderError::NotConnected,
    })?;
    match answer.status().as_u16() {
        200..=299 => {}
        401 | 403 => return Err(OrderError::WrongPassword),
        404 => return Err(OrderError::NotConnected),
        _ => return Err(OrderError::Refused),
    }
    let mut body = Vec::new();
    answer
        .body_mut()
        .as_reader()
        .take(MAX_ANSWER)
        .read_to_end(&mut body)
        .map_err(|_| OrderError::NoAnswer)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

fn seconds(value: &Value) -> Option<Duration> {
    value
        .as_f64()
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;
    use crate::platform::players::control::carry_out;

    type Asked = Arc<Mutex<Vec<String>>>;

    /// A web server that keeps what it was asked, header included.
    fn serve(answer: impl Fn(&str) -> (u16, String) + Send + 'static) -> (u16, Asked) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("address").port();
        let asked = Asked::default();
        let kept = asked.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(length) if length > 0 => request.extend_from_slice(&chunk[..length]),
                        _ => break,
                    }
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let (status, body) = answer(&request);
                kept.lock().expect("lock").push(request);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (port, asked)
    }

    fn lines(asked: &Asked) -> Vec<String> {
        let asked = asked.lock().expect("lock");
        asked
            .iter()
            .filter_map(|request| Some(request.split(' ').nth(1)?.to_owned()))
            .collect()
    }

    fn vlc_pages(request: &str) -> (u16, String) {
        // ":secret" in base64.
        if !request.contains("Basic OnNlY3JldA==") {
            return (401, String::new());
        }
        let page = match request.contains("playlist.json") {
            true => json!({ "type": "node", "name": "", "children": [
                { "type": "node", "name": "Playlist", "children": [
                    { "type": "leaf", "id": "4", "uri": "file:///v/Show%20-%2005.mkv",
                      "current": "current" },
                    { "type": "leaf", "id": "5", "uri": "file:///v/Show%20-%2006.mkv" },
                ]},
                { "type": "node", "name": "Media Library", "children": [
                    { "type": "leaf", "id": "9", "uri": "file:///v/other.mkv" },
                ]},
            ]}),
            false => json!({ "state": "playing", "time": 61, "length": 1440, "random": false,
                "information": { "category": { "meta": { "filename": "Show - 05.mkv" } } } }),
        };
        (200, page.to_string())
    }

    #[test]
    fn vlc_is_read_and_obeys() {
        let (port, asked) = serve(vlc_pages);
        let mut vlc = Vlc::new(port, Zeroizing::new("secret".into()));
        let reading = vlc.reading().expect("answers").expect("a file");
        let path = reading.path.expect("a path");
        assert!(path.ends_with("Show - 05.mkv"));
        assert_eq!(reading.title.as_deref(), Some("Show - 05.mkv"));
        assert_eq!(reading.state, Some(MediaState::Playing));
        assert_eq!(reading.position, Some(Duration::from_secs(61)));
        assert_eq!(reading.duration, Some(Duration::from_secs(1440)));
        assert!(reading.can.next && !reading.can.previous && reading.can.seek);
        asked.lock().expect("lock").clear();
        let mut order = |order| carry_out(&mut vlc, order).expect("obeys");
        order(Order::Pause);
        order(Order::Seek(Duration::from_millis(90_400)));
        order(Order::Next);
        let commands: Vec<String> = lines(&asked)
            .into_iter()
            .filter(|line| line.contains("command"))
            .collect();
        assert_eq!(
            commands,
            [
                "/requests/status.json?command=pl_forcepause",
                "/requests/status.json?command=seek&val=90",
                "/requests/status.json?command=pl_next",
            ]
        );
    }

    #[test]
    fn vlc_says_when_the_password_is_wrong() {
        let (port, _) = serve(vlc_pages);
        let mut vlc = Vlc::new(port, Zeroizing::new("other".into()));
        assert_eq!(vlc.reading(), Err(OrderError::WrongPassword));
    }

    const VARIABLES: &str = "<body>\n<p id=\"file\">Show &amp; Co - 05.mkv</p>\n\
        <p id=\"filepatharg\">x</p>\n<p id=\"filepath\">C:\\v\\Show &amp; Co - 05.mkv</p>\n\
        <p id=\"state\">1</p>\n<p id=\"position\">61500</p>\n<p id=\"duration\">1440000</p>\n\
        </body>";

    #[test]
    fn mpc_is_read_and_obeys() {
        let (port, asked) = serve(|_| (200, VARIABLES.to_owned()));
        let mut mpc = Mpc::new(port);
        let reading = mpc.reading().expect("answers").expect("a file");
        assert_eq!(
            reading.path,
            Some(PathBuf::from(r"C:\v\Show & Co - 05.mkv"))
        );
        assert_eq!(reading.title.as_deref(), Some("Show & Co - 05.mkv"));
        assert_eq!(reading.state, Some(MediaState::Paused));
        assert_eq!(reading.position, Some(Duration::from_millis(61_500)));
        assert_eq!(reading.duration, Some(Duration::from_secs(1440)));
        asked.lock().expect("lock").clear();
        let mut order = |order| carry_out(&mut mpc, order).expect("obeys");
        order(Order::Resume);
        order(Order::Seek(Duration::from_millis(1_261_250)));
        order(Order::Previous);
        let commands: Vec<String> = lines(&asked)
            .into_iter()
            .filter(|line| line.contains("command"))
            .collect();
        assert_eq!(
            commands,
            [
                "/command.html?wm_command=887",
                "/command.html?wm_command=-1&position=0:21:01.250",
                "/command.html?wm_command=919",
            ]
        );
    }

    #[test]
    fn the_track_heard_is_known_when_nothing_else_could_be() {
        let status = |tracks: &[&str]| {
            let mut parts = json!({ "meta": { "filename": "a.mkv" } });
            for (at, language) in tracks.iter().enumerate() {
                parts[format!("Stream {}", at + 1)] =
                    json!({ "Type": "Audio", "Language": language });
            }
            json!({ "information": { "category": parts } })
        };
        assert_eq!(
            vlc_language(&status(&["Japanese"])),
            Some(Language::Japanese)
        );
        assert_eq!(vlc_language(&status(&["Japanese", "French"])), None);
        assert_eq!(vlc_language(&json!({})), None);
        let page = VARIABLES.replace(
            "</body>",
            "<p id=\"audiotrack\">A: French [fre] (aac)</p></body>",
        );
        let reading = mpc_reading(&page).flatten().expect("a file");
        assert_eq!(reading.language, Some(Language::French));
    }

    #[test]
    fn another_page_is_not_mpcs_and_a_stopped_player_plays_nothing() {
        assert_eq!(mpc_reading("<html>It works!</html>"), None);
        assert_eq!(
            mpc_reading(&VARIABLES.replace("\"state\">1", "\"state\">0")),
            Some(None)
        );
    }

    #[test]
    fn a_server_that_is_mute_is_given_up() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("address").port();
        let started = std::time::Instant::now();
        assert_eq!(Mpc::new(port).reading(), Err(OrderError::NoAnswer));
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
