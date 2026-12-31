//! Media players under Windows: their windows (Win32), the files they hold open, the media
//! sessions of the system and the audio mixer.

mod open_files;
mod ports;
mod potplayer;
pub(in crate::platform) mod sessions;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, GetWindowThreadProcessId, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use super::control::{Address, Connections, Order, OrderError, Target, carry_out, connect};
use super::list::{Player, Strategy, players};
use super::seen::Seen;
use super::{OpenVideo, ScanError};
use crate::platform::browsers::windows::{
    process_path, sounding_processes, top_windows, window_class, window_text,
};
use open_files::OpenFiles;
use sessions::Sessions;

pub(super) use ports::listens;
pub(super) use potplayer::PotPlayer;

/// How long a player that made a sound still counts as heard: a scene may be quiet.
const QUIET: Duration = Duration::from_secs(30);

/// The reader of Windows. Its COM objects stay on the thread that made it.
pub(super) struct Reader {
    sessions: Sessions,
    files: OpenFiles,
    /// When each process was last heard.
    heard: HashMap<u32, Instant>,
}

impl Reader {
    pub(super) fn new() -> Self {
        start_com();
        Self {
            sessions: Sessions::default(),
            files: OpenFiles::default(),
            heard: HashMap::new(),
        }
    }

    pub(super) fn read(&mut self, connections: &Connections) -> Result<Vec<OpenVideo>, ScanError> {
        let mut found = running(players());
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let listening = self.listen();
        let opening: Vec<u32> = found
            .iter()
            .filter(|seen| {
                seen.known
                    .is_some_and(|player| player.uses(Strategy::OpenFiles))
            })
            .filter_map(|seen| seen.process)
            .collect();
        let mut files = self.files.of(&opening);
        for seen in &mut found {
            let Some(process) = seen.process else {
                continue;
            };
            seen.files = files.remove(&process).unwrap_or_default();
            seen.audible = listening.then(|| self.heard.contains_key(&process));
        }
        self.sessions.give(&mut found);
        Ok(found
            .into_iter()
            .filter_map(|seen| seen.video(connections))
            .collect())
    }

    /// Notes the processes that make a sound. False when the mixer cannot be read.
    fn listen(&mut self) -> bool {
        let sounding = sounding_processes()
            .inspect_err(|error| log::debug!("players: the audio mixer cannot be read ({error})"));
        let Ok(sounding) = sounding else {
            return false;
        };
        let now = Instant::now();
        self.heard
            .extend(sounding.into_iter().map(|process| (process, now)));
        self.heard.retain(|_, at| at.elapsed() < QUIET);
        true
    }
}

/// Carries out the orders, on a thread of its own.
pub(super) struct Controls {
    sessions: Sessions,
}

impl Controls {
    pub(super) fn new() -> Self {
        start_com();
        Self {
            sessions: Sessions::default(),
        }
    }

    pub(super) fn order(
        &mut self,
        target: &Target,
        order: Order,
        connections: &Connections,
    ) -> Result<(), OrderError> {
        let process = target.process.ok_or(OrderError::Gone)?;
        // The number of a closed process is given to another one.
        if process_path(process) != target.program {
            return Err(OrderError::Gone);
        }
        match &target.address {
            Address::Session { app, title } => {
                let mut session = self.sessions.find(app, title)?;
                session.steps = steps_by_file(target.program.as_deref());
                carry_out(&mut session, order)
            }
            address => carry_out(connect(address, process, connections)?.as_mut(), order),
        }
    }
}

/// Whether "next" is the next file in the player's media session. mpv first goes to the next
/// chapter (`osdep/win32/smtc.cpp`), which nobody here means.
fn steps_by_file(program: Option<&Path>) -> bool {
    !program
        .and_then(stem)
        .is_some_and(|stem| stem.eq_ignore_ascii_case("mpv") || stem.eq_ignore_ascii_case("mpvnet"))
}

pub(in crate::platform) fn start_com() {
    // SAFETY: called once, on the thread that will own every COM object.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if com.is_err() {
        log::warn!("players: COM is unavailable ({com})");
    }
}

/// The players with a window, the front one first, and one entry for each process.
fn running(players: &'static [Player]) -> Vec<Seen> {
    let system = std::env::var("SystemRoot")
        .map(|root| format!("{}\\", root.to_lowercase()))
        .unwrap_or_default();
    let mut found: Vec<Seen> = Vec::new();
    for window in top_windows() {
        if is_tool(window) {
            continue;
        }
        let Some((process, program)) = window_process(window) else {
            continue;
        };
        let shown = program.to_string_lossy().to_lowercase();
        if !system.is_empty() && shown.starts_with(&system) {
            continue;
        }
        let Some(executable) = stem(&program) else {
            continue;
        };
        let class = window_class(window);
        let Some(player) = players.iter().find(|p| p.owns(&class, &executable)) else {
            continue;
        };
        let at = found
            .iter()
            .position(|seen| seen.process == Some(process))
            .unwrap_or_else(|| {
                found.push(Seen {
                    name: player.name.clone(),
                    known: Some(player),
                    process: Some(process),
                    program: Some(program),
                    ..Seen::default()
                });
                found.len() - 1
            });
        found[at].windows.push(window.0 as isize);
        found[at].titles.extend(window_text(window));
    }
    found
}

/// Tooltips, toolbars and the like, as anisthesia leaves out.
fn is_tool(window: HWND) -> bool {
    // SAFETY: a window that closed meanwhile answers 0.
    let (style, extended) = unsafe {
        (
            GetWindowLongW(window, GWL_STYLE) as u32,
            GetWindowLongW(window, GWL_EXSTYLE) as u32,
        )
    };
    let tool = extended & WS_EX_TOOLWINDOW.0 != 0;
    tool && (style & WS_POPUP.0 != 0 || extended & WS_EX_TOPMOST.0 != 0)
}

fn window_process(window: HWND) -> Option<(u32, PathBuf)> {
    let mut process = 0;
    // SAFETY: `process` receives the id.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    Some((process, process_path(process)?))
}

/// The name of a program without its extension.
fn stem(program: &Path) -> Option<String> {
    Some(program.file_stem()?.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_WNDPROC, MSG,
        PM_REMOVE, PeekMessageW, SW_SHOWNOACTIVATE, SetWindowLongPtrW, ShowWindow, WM_USER,
        WS_EX_NOACTIVATE,
    };
    use windows::core::{HSTRING, w};

    use super::*;
    use crate::platform::players::list::parse;
    use crate::platform::players::{Channel, PlayerScanner, PlayerState};

    /// What the fake PotPlayer holds: its status (1 paused, 2 playing) and its position.
    static STATUS: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(2);
    static POSITION: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(61_500);

    unsafe extern "system" fn potplayer(
        window: HWND,
        message: u32,
        command: WPARAM,
        value: LPARAM,
    ) -> LRESULT {
        use std::sync::atomic::Ordering::SeqCst;

        if message != WM_USER {
            // SAFETY: the message is passed on as it came.
            return unsafe { DefWindowProcW(window, message, command, value) };
        }
        LRESULT(match command.0 {
            0x5002 => 1_440_000,
            0x5004 => POSITION.load(SeqCst),
            0x5005 => POSITION.swap(value.0, SeqCst),
            0x5006 => STATUS.load(SeqCst),
            0x5007 => STATUS.swap(value.0, SeqCst),
            _ => 0,
        })
    }

    /// A window of the test's own, out of the screen, answering as PotPlayer does. The list of
    /// players is made for it: this program is not called PotPlayer.
    #[test]
    #[ignore = "opens a window and lists those of the real desktop"]
    fn a_window_is_found_with_its_open_file_and_obeys() {
        let folder = std::env::temp_dir().join(format!("teto-players-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let file = folder.join("Some Show - 05.mkv");
        std::fs::write(&file, b"x").expect("write");
        let other = folder.join("Some Show - 06.mkv");
        std::fs::write(&other, b"x").expect("write");
        let _open = [
            std::fs::File::open(&file).expect("open"),
            std::fs::File::open(&other).expect("open"),
        ];

        let (close, closed) = channel::<()>();
        let (opened, open) = channel::<isize>();
        let thread = std::thread::spawn(move || {
            // SAFETY: the window is made, served and destroyed on this thread.
            unsafe {
                let window = CreateWindowExW(
                    WS_EX_NOACTIVATE,
                    w!("Static"),
                    &HSTRING::from("Some Show - 05.mkv - PotPlayer"),
                    WS_POPUP,
                    -32000,
                    -32000,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("window");
                SetWindowLongPtrW(window, GWLP_WNDPROC, potplayer as *const () as isize);
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                opened.send(window.0 as isize).expect("opened");
                let mut message = MSG::default();
                while closed.try_recv().is_err() {
                    while PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&raw const message);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                let _ = DestroyWindow(window);
            }
        });
        let window = open.recv().expect("window");

        let program = process_path(std::process::id()).expect("this program");
        let list = format!(
            "PotPlayer\n\twindows:\n\t\tStatic\n\texecutables:\n\t\t{}\n\tstrategies:\n\t\t\
             open_files\n\t\twindow_title:\n\t\t\t^PotPlayer|(.+) - PotPlayer\n",
            stem(&program).expect("a name")
        );
        let players: &'static [Player] = Vec::leak(parse(&list).expect("a list"));
        let mut found = running(players);
        assert_eq!(found.len(), 1, "one process, one player");
        let mut seen = found.remove(0);
        assert_eq!(seen.windows, [window]);
        let mut files = OpenFiles::default();
        let started = Instant::now();
        seen.files = files
            .of(&[std::process::id()])
            .remove(&std::process::id())
            .unwrap_or_default();
        println!("open files read in {:?}", started.elapsed());
        let connections = Connections::default();
        let video = seen.video(&connections).expect("a video");
        let canonical = |path: &Path| path.canonicalize().expect("a file");
        assert_eq!(
            video.path.as_deref().map(canonical),
            Some(canonical(&file)),
            "the title tells which of the two"
        );
        assert_eq!(video.title.as_deref(), Some("Some Show - 05.mkv"));
        assert_eq!(video.state, PlayerState::Playing);
        assert_eq!(video.position, Some(Duration::from_millis(61_500)));
        assert_eq!(video.duration, Some(Duration::from_secs(1440)));
        assert_eq!(video.control.map(|c| c.channel), Some(Channel::PotPlayer));

        let scanner = PlayerScanner::default();
        scanner.order(&video, Order::Pause).expect("pause");
        scanner
            .order(&video, Order::Seek(Duration::from_secs(300)))
            .expect("seek");
        let read = connect(
            &Address::PotPlayer(window),
            std::process::id(),
            &connections,
        )
        .and_then(|mut player| player.reading())
        .expect("answers")
        .expect("a file");
        assert_eq!(read.position, Some(Duration::from_secs(300)));
        assert_eq!(
            read.state,
            Some(crate::platform::browsers::MediaState::Paused)
        );

        close.send(()).expect("close");
        thread.join().expect("the window's thread");
        assert_eq!(scanner.order(&video, Order::Resume), Err(OrderError::Gone));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
