//! mpv's JSON IPC (`DOCS/man/ipc.rst` in mpv): one JSON object per line, on a named pipe under
//! Windows and on a Unix socket elsewhere.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::runtime::Runtime;

use super::{Abilities, Order, OrderError, Reading, Remote, Web, file_of_uri, streamed};
use crate::domain::spoken::Language;
use crate::platform::browsers::MediaState;

/// How long the pipe may take to open, and mpv to answer.
const WAIT: Duration = Duration::from_millis(800);
/// How much may come before an answer. mpv sends its events on the same line of talk.
const MAX_ANSWER: usize = 1024 * 1024;

trait Pipe: AsyncRead + AsyncWrite + Unpin {}

impl<T: AsyncRead + AsyncWrite + Unpin> Pipe for T {}

pub(super) struct Mpv {
    // Dropped before the runtime it is registered with.
    pipe: Box<dyn Pipe>,
    runtime: Runtime,
    asked: u64,
}

impl Mpv {
    /// Opens the pipe or socket, and makes sure the process behind it is the expected one.
    pub(super) fn connect(address: &str, process: u32) -> Result<Self, OrderError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| OrderError::NotConnected)?;
        let pipe = runtime
            .block_on(async { tokio::time::timeout(WAIT, open(address, process)).await })
            .map_err(|_| OrderError::NoAnswer)??;
        Ok(Self {
            pipe,
            runtime,
            asked: 0,
        })
    }

    /// Sends commands together and waits for all their answers, in the same order. A command
    /// mpv refused answers `None`.
    fn ask(&mut self, commands: &[Value]) -> Result<Vec<Option<Value>>, OrderError> {
        let first = self.asked + 1;
        self.asked += commands.len() as u64;
        let lines: String = (first..)
            .zip(commands)
            .map(|(id, command)| format!("{}\n", json!({ "command": command, "request_id": id })))
            .collect();
        let pipe = &mut self.pipe;
        let count = commands.len();
        self.runtime
            .block_on(async {
                tokio::time::timeout(WAIT, talk(pipe.as_mut(), &lines, first, count)).await
            })
            .map_err(|_| OrderError::NoAnswer)?
    }
}

async fn talk(
    pipe: &mut dyn Pipe,
    lines: &str,
    first: u64,
    count: usize,
) -> Result<Vec<Option<Value>>, OrderError> {
    pipe.write_all(lines.as_bytes())
        .await
        .map_err(|_| OrderError::Gone)?;
    let mut answers: Vec<Option<Option<Value>>> = vec![None; count];
    let mut pending = Vec::new();
    let mut read = 0;
    let mut chunk = [0u8; 4096];
    while answers.iter().any(Option::is_none) {
        let length = pipe.read(&mut chunk).await.map_err(|_| OrderError::Gone)?;
        read += length;
        if length == 0 || read > MAX_ANSWER {
            return Err(OrderError::Gone);
        }
        pending.extend_from_slice(&chunk[..length]);
        while let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = pending.drain(..=end).collect();
            let Ok(mut line) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            // Events have no number, and a late answer has an old one.
            let slot = line["request_id"]
                .as_u64()
                .and_then(|id| usize::try_from(id.checked_sub(first)?).ok())
                .and_then(|at| answers.get_mut(at));
            if let Some(slot) = slot {
                *slot = Some((line["error"] == "success").then(|| line["data"].take()));
            }
        }
    }
    Ok(answers.into_iter().flatten().collect())
}

#[cfg(windows)]
async fn open(address: &str, process: u32) -> Result<Box<dyn Pipe>, OrderError> {
    use std::os::windows::io::AsRawHandle as _;

    use tokio::net::windows::named_pipe::ClientOptions;
    use windows::Win32::Foundation::ERROR_PIPE_BUSY;
    use windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
    use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;

    let pipe = loop {
        // The other end may learn who we are and never act in our name. `ClientOptions` adds
        // SECURITY_SQOS_PRESENT, without which this would be ignored.
        let opened = ClientOptions::new()
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(address);
        match opened {
            Ok(pipe) => break pipe,
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(_) => return Err(OrderError::NotConnected),
        }
    };
    let mut server = 0;
    // SAFETY: the pipe is open during the call and `server` receives the id.
    let known = unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &raw mut server) };
    match known != 0 && server == process {
        true => Ok(Box::new(pipe)),
        false => Err(OrderError::NotConnected),
    }
}

#[cfg(unix)]
async fn open(address: &str, process: u32) -> Result<Box<dyn Pipe>, OrderError> {
    let socket = tokio::net::UnixStream::connect(address)
        .await
        .map_err(|_| OrderError::NotConnected)?;
    let server = socket
        .peer_cred()
        .ok()
        .and_then(|peer| peer.pid())
        .and_then(|pid| u32::try_from(pid).ok());
    match server == Some(process) {
        true => Ok(Box::new(socket)),
        false => Err(OrderError::NotConnected),
    }
}

/// The properties read, in the order [`Remote::reading`] takes them back.
const PROPERTIES: [&str; 11] = [
    "path",
    "working-directory",
    "media-title",
    "idle-active",
    "pause",
    "time-pos",
    "duration",
    "seekable",
    "playlist-pos",
    "playlist-count",
    "current-tracks/audio/lang",
];

impl Remote for Mpv {
    fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
        let asked = PROPERTIES.map(|name| json!(["get_property", name]));
        let answers = self.ask(&asked)?;
        // A property that has no value now is an error for mpv, and is null here.
        let mut values = answers.into_iter().map(Option::unwrap_or_default);
        let mut next = || values.next().unwrap_or_default();
        let (path, folder, title, idle, paused) = (next(), next(), next(), next(), next());
        let (position, duration, seekable) = (next(), next(), next());
        let (at, count) = (next().as_i64(), next().as_i64());
        let language = next().as_str().and_then(Language::read);
        let Some(path) = path.as_str().filter(|_| idle != true) else {
            return Ok(None);
        };
        Ok(Some(Reading {
            path: file(path, folder.as_str()),
            streamed: streamed(path),
            web: Web::of(path),
            title: title.as_str().map(str::to_owned),
            state: paused.as_bool().map(|paused| match paused {
                true => MediaState::Paused,
                false => MediaState::Playing,
            }),
            position: seconds(&position),
            duration: seconds(&duration).filter(|duration| !duration.is_zero()),
            language,
            can: Abilities {
                pause: true,
                resume: true,
                seek: seekable == true,
                next: at.zip(count).is_some_and(|(at, count)| at + 1 < count),
                previous: at.is_some_and(|at| at > 0),
            },
        }))
    }

    fn send(&mut self, order: Order) -> Result<(), OrderError> {
        let command = match order {
            Order::Pause => json!(["set_property", "pause", true]),
            Order::Resume => json!(["set_property", "pause", false]),
            Order::Seek(to) => json!(["seek", to.as_secs_f64(), "absolute+exact"]),
            Order::Next => json!(["playlist-next"]),
            Order::Previous => json!(["playlist-prev"]),
        };
        match self.ask(&[command])?.pop().flatten() {
            Some(_) => Ok(()),
            None => Err(OrderError::Refused),
        }
    }

    fn open(&mut self, path: &Path) -> Result<(), OrderError> {
        let path = path.to_str().ok_or(OrderError::NoNeighbour)?;
        match self.ask(&[json!(["loadfile", path])])?.pop().flatten() {
            Some(_) => Ok(()),
            None => Err(OrderError::Refused),
        }
    }
}

/// The file of mpv's `path`, which may be relative to the folder mpv was started in.
fn file(path: &str, folder: Option<&str>) -> Option<PathBuf> {
    if path.starts_with("file:") {
        return file_of_uri(path);
    }
    if path.contains("://") {
        return None;
    }
    // An absolute path replaces the folder.
    Some(folder.map_or_else(|| PathBuf::from(path), |f| PathBuf::from(f).join(path)))
}

fn seconds(value: &Value) -> Option<Duration> {
    value
        .as_f64()
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
}

#[cfg(all(test, windows))]
mod tests {
    use std::time::Instant;

    use tokio::net::windows::named_pipe::ServerOptions;

    use super::*;
    use crate::platform::players::control::carry_out;
    use crate::platform::players::real_mpv::{RealMpv, same, until};

    fn pipe_name(name: &str) -> String {
        format!(r"\\.\pipe\teto-test-{}-{name}", std::process::id())
    }

    /// A pipe that answers `lines` once it was sent something, then waits.
    fn fake(name: &str, lines: &'static str) -> String {
        let address = pipe_name(name);
        let (ready, started) = std::sync::mpsc::channel();
        let served = address.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime");
            runtime.block_on(async {
                let mut server = ServerOptions::new().create(&served).expect("pipe");
                ready.send(()).expect("ready");
                server.connect().await.expect("client");
                let mut asked = [0u8; 4096];
                let _ = server.read(&mut asked).await;
                let _ = server.write_all(lines.as_bytes()).await;
                let _ = server.read(&mut asked).await;
            });
        });
        started.recv().expect("started");
        address
    }

    #[test]
    fn events_between_the_answers_are_skipped() {
        let address = fake(
            "events",
            concat!(
                "{\"event\":\"seek\"}\nnot json\n",
                "{\"data\":\"a.mkv\",\"request_id\":1,\"error\":\"success\"}\n",
                "{\"data\":\"/v\",\"request_id\":2,\"error\":\"success\"}\n",
                "{\"data\":\"The Name\",\"request_id\":3,\"error\":\"success\"}\n",
                "{\"data\":false,\"request_id\":4,\"error\":\"success\"}\n",
                "{\"data\":true,\"request_id\":5,\"error\":\"success\"}\n",
                "{\"data\":61.5,\"request_id\":6,\"error\":\"success\"}\n",
                "{\"event\":\"tick\"}\n",
                "{\"request_id\":7,\"error\":\"property unavailable\"}\n",
                "{\"data\":true,\"request_id\":8,\"error\":\"success\"}\n",
                "{\"data\":1,\"request_id\":9,\"error\":\"success\"}\n",
                "{\"data\":2,\"request_id\":10,\"error\":\"success\"}\n",
                "{\"data\":\"fre\",\"request_id\":11,\"error\":\"success\"}\n",
            ),
        );
        let mut mpv = Mpv::connect(&address, std::process::id()).expect("connected");
        let reading = mpv.reading().expect("answers").expect("a file");
        assert_eq!(reading.path, Some(Path::new("/v").join("a.mkv")));
        assert_eq!(reading.title.as_deref(), Some("The Name"));
        assert_eq!(reading.state, Some(MediaState::Paused));
        assert_eq!(reading.position, Some(Duration::from_millis(61_500)));
        assert_eq!(reading.duration, None);
        assert_eq!(reading.language, Some(Language::French));
        assert!(reading.can.previous && !reading.can.next);
    }

    #[test]
    fn a_pipe_of_another_program_or_one_that_is_mute_is_given_up() {
        let address = fake("other", "");
        assert_eq!(
            Mpv::connect(&address, std::process::id() + 1).err(),
            Some(OrderError::NotConnected)
        );
        let address = fake("mute", "{\"event\":\"tick\"}\n");
        let mut mpv = Mpv::connect(&address, std::process::id()).expect("connected");
        let started = Instant::now();
        assert_eq!(mpv.reading(), Err(OrderError::NoAnswer));
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(
            Mpv::connect(&pipe_name("none"), 1).err(),
            Some(OrderError::NotConnected)
        );
    }

    #[test]
    fn an_address_that_is_not_a_file_gives_no_path() {
        assert_eq!(file("https://example.com/a.mkv", Some("/v")), None);
        assert_eq!(file("a.mkv", None), Some(PathBuf::from("a.mkv")));
        assert_eq!(
            file(r"C:\v\a.mkv", Some(r"D:\w")),
            Some(PathBuf::from(r"C:\v\a.mkv"))
        );
    }

    #[test]
    #[ignore = "starts a real mpv"]
    fn a_real_mpv_is_read_and_obeys() {
        let address = pipe_name("real");
        let server = format!("--input-ipc-server={address}");
        let real = RealMpv::start("ipc", &["--pause", "--media-controls=no", &server]);
        let read = || {
            Mpv::connect(&address, real.process())
                .and_then(|mut mpv| mpv.reading())
                .ok()
                .flatten()
                .filter(|reading| reading.position.is_some())
        };
        let near = |reading: &Reading, seconds| {
            reading.position.is_some_and(|at| {
                at.abs_diff(Duration::from_secs(seconds)) < Duration::from_secs(1)
            })
        };
        until("it answers", || read().is_some());
        let first = read().expect("a reading");
        assert_eq!(first.state, Some(MediaState::Paused));
        assert!(first.path.is_some_and(|path| same(&path, &real.video())));
        assert!(
            first
                .duration
                .is_some_and(|d| d.as_secs().abs_diff(600) <= 1)
        );
        assert!(first.can.next && first.can.seek && !first.can.previous);

        let mut mpv = Mpv::connect(&address, real.process()).expect("connected");
        let mut order = |order| carry_out(&mut mpv, order);
        order(Order::Resume).expect("resume");
        until("it plays", || {
            read().is_some_and(|r| r.position > Some(Duration::from_millis(500)))
        });
        order(Order::Pause).expect("pause");
        order(Order::Seek(Duration::from_secs(120))).expect("seek");
        until("it went there", || {
            read().is_some_and(|r| near(&r, 120) && r.state == Some(MediaState::Paused))
        });
        assert_eq!(order(Order::Previous), Err(OrderError::NoNeighbour));
        order(Order::Seek(Duration::from_secs(9000))).expect("seek");
        until("it stays in the file", || {
            read().is_some_and(|r| near(&r, 599) && r.can.next)
        });
        order(Order::Next).expect("next");
        until("it is on the second file", || {
            read().is_some_and(|r| r.can.previous && !r.can.next)
        });
        assert_eq!(order(Order::Next), Err(OrderError::NoNeighbour));
        assert_eq!(
            Mpv::connect(&address, std::process::id()).err(),
            Some(OrderError::NotConnected),
            "the pipe belongs to mpv"
        );
    }
}
