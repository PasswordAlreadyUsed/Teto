//! Kodi's JSON-RPC over TCP (`xbmc/interfaces/json-rpc/schema/methods.json`), on 127.0.0.1.
//! Its messages have no separator, and its notifications come between the answers.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Abilities, Order, OrderError, Reading, Remote};
use crate::domain::spoken::Language;
use crate::platform::browsers::MediaState;

const WAIT: Duration = Duration::from_millis(1000);
const MAX_ANSWER: usize = 1024 * 1024;

pub(super) struct Kodi {
    stream: TcpStream,
    /// What was received and is not a whole message yet.
    pending: Vec<u8>,
    asked: u64,
}

impl Kodi {
    pub(super) fn connect(port: u16) -> Result<Self, OrderError> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&address, WAIT)
            .and_then(|stream| {
                stream.set_write_timeout(Some(WAIT))?;
                Ok(stream)
            })
            .map_err(|_| OrderError::NotConnected)?;
        Ok(Self {
            stream,
            pending: Vec::new(),
            asked: 0,
        })
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, OrderError> {
        self.asked += 1;
        let id = self.asked;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.stream
            .write_all(request.to_string().as_bytes())
            .map_err(|_| OrderError::Gone)?;
        let until = Instant::now() + WAIT;
        loop {
            while let Some(mut message) = self.message()? {
                if message["id"].as_u64() != Some(id) {
                    continue;
                }
                return match message.get("error") {
                    Some(_) => Err(OrderError::Refused),
                    None => Ok(message["result"].take()),
                };
            }
            let left = until.saturating_duration_since(Instant::now());
            // A timeout of zero would mean none.
            if left.is_zero() || self.stream.set_read_timeout(Some(left)).is_err() {
                return Err(OrderError::NoAnswer);
            }
            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(OrderError::Gone),
                Ok(length) => self.pending.extend_from_slice(&chunk[..length]),
                Err(_) => return Err(OrderError::NoAnswer),
            }
        }
    }

    /// The next whole message, `None` while it is still coming.
    fn message(&mut self) -> Result<Option<Value>, OrderError> {
        let mut messages = serde_json::Deserializer::from_slice(&self.pending).into_iter();
        let message = messages.next();
        let end = messages.byte_offset();
        match message {
            Some(Ok(message)) => {
                self.pending.drain(..end);
                Ok(Some(message))
            }
            Some(Err(error)) if !error.is_eof() => Err(OrderError::NotConnected),
            _ if self.pending.len() > MAX_ANSWER => Err(OrderError::NotConnected),
            _ => Ok(None),
        }
    }

    /// The number of the player that shows a video.
    fn player(&mut self) -> Result<Option<u64>, OrderError> {
        let players = self.call("Player.GetActivePlayers", json!({}))?;
        Ok(players.as_array().and_then(|players| {
            players
                .iter()
                .find(|player| player["type"] == "video")
                .and_then(|player| player["playerid"].as_u64())
        }))
    }
}

impl Remote for Kodi {
    fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
        let Some(player) = self.player()? else {
            return Ok(None);
        };
        let state = self.call(
            "Player.GetProperties",
            json!({ "playerid": player, "properties":
                ["time", "totaltime", "speed", "canseek", "playlistid", "position", "shuffled",
                 "currentaudiostream"] }),
        )?;
        let item = self.call(
            "Player.GetItem",
            json!({ "playerid": player, "properties":
                ["file", "title", "showtitle", "season", "episode"] }),
        )?;
        let count = match (state["playlistid"].as_u64(), state["position"].as_i64()) {
            // A file opened by itself is at no position.
            (Some(list), Some(0..)) => self.call(
                "Playlist.GetProperties",
                json!({ "playlistid": list, "properties": ["size"] }),
            )?["size"]
                .as_i64(),
            _ => None,
        };
        Ok(Some(reading(&state, &item["item"], count)))
    }

    fn send(&mut self, order: Order) -> Result<(), OrderError> {
        let player = self.player()?.ok_or(OrderError::NothingOpen)?;
        let (method, params) = match order {
            Order::Pause => (
                "Player.PlayPause",
                json!({ "playerid": player, "play": false }),
            ),
            Order::Resume => (
                "Player.PlayPause",
                json!({ "playerid": player, "play": true }),
            ),
            Order::Seek(to) => (
                "Player.Seek",
                json!({ "playerid": player, "value": { "time": {
                    "hours": to.as_secs() / 3600,
                    "minutes": to.as_secs() / 60 % 60,
                    "seconds": to.as_secs() % 60,
                    "milliseconds": to.subsec_millis(),
                }}}),
            ),
            Order::Next => ("Player.GoTo", json!({ "playerid": player, "to": "next" })),
            Order::Previous => (
                "Player.GoTo",
                json!({ "playerid": player, "to": "previous" }),
            ),
        };
        self.call(method, params).map(|_| ())
    }
}

/// `count` is the length of the playlist, when what plays is in one.
fn reading(state: &Value, item: &Value, count: Option<i64>) -> Reading {
    let text = |name: &str| item[name].as_str().filter(|text| !text.is_empty());
    let at = |name: &str| item[name].as_u64();
    // Kodi's library knows the series, which its title is not: "Show S02E05".
    let title = match (text("showtitle"), at("season"), at("episode")) {
        (Some(show), Some(season), Some(episode)) => {
            Some(format!("{show} S{season:02}E{episode:02}"))
        }
        _ => text("title").or_else(|| text("label")).map(str::to_owned),
    };
    let duration = time(&state["totaltime"]).filter(|total| !total.is_zero());
    let place = count
        .zip(state["position"].as_i64())
        .filter(|_| state["shuffled"] != true);
    Reading {
        path: text("file").and_then(file),
        streamed: None,
        web: None,
        title,
        state: Some(match state["speed"] == 0 {
            true => MediaState::Paused,
            false => MediaState::Playing,
        }),
        position: time(&state["time"]),
        duration,
        language: state["currentaudiostream"]["language"]
            .as_str()
            .and_then(Language::read),
        can: Abilities {
            pause: true,
            resume: true,
            seek: state["canseek"] == true,
            next: place.is_some_and(|(count, at)| at + 1 < count),
            previous: place.is_some_and(|(_, at)| at > 0),
        },
    }
}

/// Kodi writes a network file as an address, which may hold a name and a password.
fn file(path: &str) -> Option<PathBuf> {
    let Some((scheme, rest)) = path.split_once("://") else {
        return Some(PathBuf::from(path));
    };
    if !matches!(scheme, "smb" | "nfs") {
        return None;
    }
    let (host, folders) = rest.split_once('/')?;
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    Some(PathBuf::from(format!("//{host}/{folders}")))
}

fn time(value: &Value) -> Option<Duration> {
    let part = |name: &str| value[name].as_u64();
    let seconds = part("hours")? * 3600 + part("minutes")? * 60 + part("seconds")?;
    Some(Duration::from_secs(seconds) + Duration::from_millis(part("milliseconds")?))
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use crate::platform::players::control::carry_out;

    /// A Kodi with one video in a list of two. It sends a notification before each answer, and
    /// cuts its messages in two.
    fn fake() -> (u16, Receiver<Value>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("address").port();
        let (keep, kept) = channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("client");
            let mut reader = stream.try_clone().expect("clone");
            for request in serde_json::Deserializer::from_reader(&mut reader).into_iter::<Value>() {
                let Ok(request) = request else { return };
                let result = match request["method"].as_str().unwrap_or_default() {
                    "Player.GetActivePlayers" => {
                        json!([{ "playerid": 1, "type": "video", "playertype": "internal" }])
                    }
                    "Player.GetProperties" => json!({
                        "time": { "hours": 0, "minutes": 1, "seconds": 1, "milliseconds": 500 },
                        "totaltime": { "hours": 0, "minutes": 24, "seconds": 0, "milliseconds": 0 },
                        "speed": 1, "canseek": true, "playlistid": 1, "position": 0,
                        "shuffled": false,
                    }),
                    "Player.GetItem" => json!({ "item": {
                        "file": "smb://me:secret@nas/Show/05.mkv", "title": "The Name",
                        "showtitle": "Some Show", "season": 2, "episode": 5, "label": "x",
                    }}),
                    "Playlist.GetProperties" => json!({ "size": 2 }),
                    _ => json!("OK"),
                };
                let text = format!(
                    "{}{}",
                    json!({ "jsonrpc": "2.0", "method": "Player.OnPlay", "params": {} }),
                    json!({ "jsonrpc": "2.0", "id": request["id"], "result": result })
                );
                keep.send(request).ok();
                let (start, end) = text.split_at(text.len() - 7);
                stream.write_all(start.as_bytes()).ok();
                std::thread::sleep(Duration::from_millis(5));
                stream.write_all(end.as_bytes()).ok();
            }
        });
        (port, kept)
    }

    #[test]
    fn kodi_is_read_and_obeys() {
        let (port, asked) = fake();
        let mut kodi = Kodi::connect(port).expect("connected");
        let reading = kodi.reading().expect("answers").expect("a video");
        assert_eq!(
            reading.path,
            Some(PathBuf::from("//nas/Show/05.mkv")),
            "without the name and the password"
        );
        assert_eq!(reading.title.as_deref(), Some("Some Show S02E05"));
        assert_eq!(reading.state, Some(MediaState::Playing));
        assert_eq!(reading.position, Some(Duration::from_millis(61_500)));
        assert_eq!(reading.duration, Some(Duration::from_secs(1440)));
        assert!(reading.can.next && !reading.can.previous && reading.can.seek);

        carry_out(&mut kodi, Order::Pause).expect("pause");
        carry_out(&mut kodi, Order::Seek(Duration::from_millis(754_250))).expect("seek");
        carry_out(&mut kodi, Order::Next).expect("next");
        let sent: Vec<Value> = asked
            .try_iter()
            .filter(|request| {
                let method = request["method"].as_str().unwrap_or_default();
                !method.contains("Get")
            })
            .collect();
        assert_eq!(sent[0]["params"], json!({ "playerid": 1, "play": false }));
        assert_eq!(
            sent[1]["params"]["value"]["time"],
            json!({ "hours": 0, "minutes": 12, "seconds": 34, "milliseconds": 250 })
        );
        assert_eq!(sent[2]["params"], json!({ "playerid": 1, "to": "next" }));
        assert_eq!(sent.len(), 3);
    }

    #[test]
    fn only_a_file_gives_a_path() {
        assert_eq!(file(r"C:\v\05.mkv"), Some(PathBuf::from(r"C:\v\05.mkv")));
        assert_eq!(file("plugin://video.some/play?id=5"), None);
        assert_eq!(file("https://example.com/05.mkv"), None);
    }
}
