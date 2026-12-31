//! The files a process holds open, from the handles of the whole system, as anisthesia reads
//! them (`win_open_files.cpp`).
//!
//! A question about a pipe that is being read waits until the pipe is done, which may be never.
//! So a handle is left out by its access rights first, and what is left is asked on a thread
//! that can be given up.

use std::collections::{HashMap, HashSet};
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use windows::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    FILE_APPEND_DATA, FILE_NAME_NORMALIZED, FILE_NAME_OPENED, FILE_READ_DATA, FILE_TYPE_DISK,
    FILE_WRITE_ATTRIBUTES, FILE_WRITE_EA, GETFINALPATHNAMEBYHANDLE_FLAGS, GetFileType,
    GetFinalPathNameByHandleW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE};

use crate::domain::file_name::media_kind;

/// `SystemExtendedHandleInformation`, whose process ids are whole.
const EXTENDED_HANDLES: i32 = 64;
const LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
const FIRST_SIZE: usize = 4 << 20;
const MAX_SIZE: usize = 256 << 20;
/// How long a handle may take to tell its path.
const PATH_WAIT: Duration = Duration::from_millis(400);

windows::core::link!("ntdll.dll" "system" fn NtQuerySystemInformation(
    class: i32,
    information: *mut core::ffi::c_void,
    length: u32,
    returned: *mut u32,
) -> i32);

/// `SYSTEM_HANDLE_TABLE_ENTRY_INFO_EX`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Entry {
    object: usize,
    process: usize,
    handle: usize,
    access: u32,
    back_trace: u16,
    kind: u16,
    attributes: u32,
    reserved: u32,
}

/// A handle of another process: the process and its number there.
type Place = (u32, usize);

#[derive(Default)]
pub(super) struct OpenFiles {
    /// The number of the "File" kind, which changes from one Windows to another.
    file_kind: Option<u16>,
    prober: Option<Prober>,
    /// The handles that never answered, not to be asked again.
    stuck: HashSet<Place>,
}

impl OpenFiles {
    /// The videos and the music each process holds open. A process that cannot be opened, as
    /// one run as an administrator, is left out.
    pub(super) fn of(&mut self, processes: &[u32]) -> HashMap<u32, Vec<PathBuf>> {
        let mut found: HashMap<u32, Vec<PathBuf>> = HashMap::new();
        let owners: HashMap<u32, OwnedHandle> = processes
            .iter()
            .filter_map(|process| Some((*process, open_process(*process)?)))
            .collect();
        self.stuck
            .retain(|(process, _)| owners.contains_key(process));
        if owners.is_empty() {
            return found;
        }
        // A file of our own shows which kind of handle a file is.
        let ours = std::env::current_exe().and_then(std::fs::File::open).ok();
        let Some(handles) = system_handles() else {
            log::debug!("players: the open files cannot be listed");
            return found;
        };
        if self.file_kind.is_none() {
            let ours = ours.map_or(0, |file| file.as_raw_handle() as usize);
            self.file_kind = handles
                .iter()
                .find(|entry| entry.process as u32 == std::process::id() && entry.handle == ours)
                .map(|entry| entry.kind);
        }
        for entry in &handles {
            let process = entry.process as u32;
            let Some(owner) = owners.get(&process) else {
                continue;
            };
            let place = (process, entry.handle);
            if Some(entry.kind) != self.file_kind
                || !reads_only(entry.access)
                || self.stuck.contains(&place)
            {
                continue;
            }
            let Some(handle) = duplicate(owner, entry.handle) else {
                continue;
            };
            match self.path(handle) {
                Ok(Some(path)) => found.entry(process).or_default().push(path),
                Ok(None) => {}
                Err(Stuck) => {
                    self.stuck.insert(place);
                }
            }
        }
        found
    }

    fn path(&mut self, handle: OwnedHandle) -> Result<Option<PathBuf>, Stuck> {
        let prober = match self.prober.take() {
            Some(prober) => prober,
            None => Prober::start().ok_or(Stuck)?,
        };
        let path = prober.path(handle)?;
        // One that is stuck is dropped above, and its thread ends when the handle answers.
        self.prober = Some(prober);
        Ok(path)
    }
}

struct Stuck;

/// The thread that asks a handle for its path.
struct Prober {
    ask: Sender<OwnedHandle>,
    answers: Receiver<Option<PathBuf>>,
}

impl Prober {
    fn start() -> Option<Self> {
        let (ask, asked) = channel::<OwnedHandle>();
        let (answer, answers) = channel();
        std::thread::Builder::new()
            .name("player-files".into())
            .spawn(move || {
                while let Ok(handle) = asked.recv() {
                    if answer.send(media_path(&handle)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { ask, answers })
    }

    fn path(&self, handle: OwnedHandle) -> Result<Option<PathBuf>, Stuck> {
        self.ask.send(handle).map_err(|_| Stuck)?;
        self.answers.recv_timeout(PATH_WAIT).map_err(|_| Stuck)
    }
}

/// Whether the rights of a handle are those of a file being played: read, and never written.
/// It leaves out nearly every pipe without asking it anything.
fn reads_only(access: u32) -> bool {
    let written = FILE_APPEND_DATA.0 | FILE_WRITE_EA.0 | FILE_WRITE_ATTRIBUTES.0;
    access & FILE_READ_DATA.0 != 0 && access & written == 0
}

/// The path of a handle, if it is a video or music on a disk.
fn media_path(handle: &OwnedHandle) -> Option<PathBuf> {
    let handle = HANDLE(handle.as_raw_handle());
    // SAFETY: the handle is ours and open.
    if unsafe { GetFileType(handle) } != FILE_TYPE_DISK {
        return None;
    }
    // Some virtual drives only know the name the file was opened with.
    let path = final_path(handle, FILE_NAME_NORMALIZED)
        .or_else(|| final_path(handle, FILE_NAME_OPENED))?;
    media_kind(&path)?;
    let path = PathBuf::from(path);
    let system = std::env::var_os("SystemRoot").map(PathBuf::from);
    let of_system = system.is_some_and(|root| path.starts_with(root));
    (!of_system && path.is_file()).then_some(path)
}

fn final_path(handle: HANDLE, flags: GETFINALPATHNAMEBYHANDLE_FLAGS) -> Option<String> {
    let mut buffer = vec![0u16; 1024];
    loop {
        // SAFETY: the handle is open and the buffer is passed with its size.
        let length = unsafe { GetFinalPathNameByHandleW(handle, &mut buffer, flags) } as usize;
        if length == 0 {
            return None;
        }
        // A length over the buffer's is the one it needs.
        if length < buffer.len() {
            return Some(plain_path(&String::from_utf16_lossy(&buffer[..length])));
        }
        buffer.resize(length + 1, 0);
    }
}

/// The path without the prefix that turns off its checks: "\\?\C:\a" is "C:\a".
fn plain_path(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
    }
}

fn open_process(process: u32) -> Option<OwnedHandle> {
    // SAFETY: the handle, if any, is ours from here on.
    unsafe {
        let handle = OpenProcess(PROCESS_DUP_HANDLE, false, process).ok()?;
        Some(OwnedHandle::from_raw_handle(handle.0))
    }
}

fn duplicate(owner: &OwnedHandle, handle: usize) -> Option<OwnedHandle> {
    let mut copy = HANDLE::default();
    // SAFETY: `owner` is open. A handle its process closed meanwhile is an error, and the copy
    // is ours from here on.
    unsafe {
        DuplicateHandle(
            HANDLE(owner.as_raw_handle()),
            HANDLE(handle as *mut _),
            GetCurrentProcess(),
            &raw mut copy,
            0,
            false,
            DUPLICATE_SAME_ACCESS,
        )
        .ok()?;
        Some(OwnedHandle::from_raw_handle(copy.0))
    }
}

/// Every handle of the system.
fn system_handles() -> Option<Vec<Entry>> {
    let mut size = FIRST_SIZE;
    while size <= MAX_SIZE {
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
        let mut needed = 0;
        // SAFETY: the buffer holds `size` bytes at least.
        let status = unsafe {
            NtQuerySystemInformation(
                EXTENDED_HANDLES,
                buffer.as_mut_ptr().cast(),
                size as u32,
                &raw mut needed,
            )
        };
        if status == LENGTH_MISMATCH {
            // Handles are opened meanwhile: take some room.
            size = (needed as usize + needed as usize / 8).max(size * 2);
            continue;
        }
        if status < 0 {
            return None;
        }
        // The number of entries, a reserved word, then the entries.
        let room = (buffer.len() - 2) * size_of::<usize>() / size_of::<Entry>();
        // SAFETY: `room` keeps the slice in the buffer, which is aligned for `Entry` and whose
        // entries the system wrote.
        let entries = unsafe {
            std::slice::from_raw_parts(buffer[2..].as_ptr().cast::<Entry>(), buffer[0].min(room))
        };
        return Some(entries.to_vec());
    }
    None
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_file_being_written_or_a_two_way_pipe_is_never_asked() {
        // What players open a video with, then handles anisthesia saw hang.
        assert!(reads_only(0x0012_0089));
        for access in [
            0x0010_0000,
            0x0012_019f,
            0x0016_019f,
            0x001a_019f,
            0x0012_0196,
        ] {
            assert!(!reads_only(access), "{access:#x}");
        }
    }

    #[test]
    fn the_prefix_of_a_path_is_taken_off() {
        assert_eq!(plain_path(r"\\?\C:\v\a.mkv"), r"C:\v\a.mkv");
        assert_eq!(plain_path(r"\\?\UNC\nas\v\a.mkv"), r"\\nas\v\a.mkv");
    }

    /// Reads this very process: a video it holds open, a text it holds open, a video it writes,
    /// and a pipe that is being read and never answers.
    #[test]
    fn the_open_videos_of_a_process_are_found_despite_a_stuck_pipe() {
        use std::io::Read as _;

        let folder = std::env::temp_dir().join(format!("teto-open-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let file = |name: &str| {
            let path = folder.join(name);
            std::fs::write(&path, b"x").expect("write");
            path
        };
        let video = file("Show - 05.mkv");
        let opened = std::fs::File::open(&video).expect("open");
        let text = std::fs::File::open(file("notes.txt")).expect("open");
        let written = std::fs::File::create(folder.join("Show - 06.mkv")).expect("create");
        let (mut pipe, end) = std::io::pipe().expect("pipe");
        let reading = std::thread::spawn(move || {
            let _ = pipe.read(&mut [0u8; 1]);
        });
        std::thread::sleep(Duration::from_millis(50));

        let process = std::process::id();
        let mut files = OpenFiles::default();
        for _ in 0..2 {
            let started = Instant::now();
            let mut found = files.of(&[process]).remove(&process).unwrap_or_default();
            assert!(started.elapsed() < Duration::from_secs(5));
            // Other tests open files too.
            let real = folder.canonicalize().expect("folder");
            found.retain(|path| {
                path.canonicalize()
                    .is_ok_and(|path| path.starts_with(&real))
            });
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].file_name(), video.file_name());
        }
        drop(end);
        reading.join().expect("the reader");
        drop((opened, text, written));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    #[ignore = "starts a real mpv"]
    fn the_file_a_real_mpv_plays_is_found() {
        use crate::platform::players::real_mpv::{RealMpv, same, until};

        let real = RealMpv::start("files", &["--pause", "--media-controls=no"]);
        let mut files = OpenFiles::default();
        until("its file is open", || {
            files
                .of(&[real.process()])
                .remove(&real.process())
                .is_some_and(|found| found.iter().any(|path| same(path, &real.video())))
        });
        assert!(files.stuck.is_empty(), "no handle of mpv hangs");
    }
}
