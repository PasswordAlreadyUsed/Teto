//! For the tests to run by hand: an mpv of their own, without a window, a sound or the user's
//! configuration, on a video it made itself. `TETO_TEST_MPV` is the path of its `mpv.exe`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub(super) struct RealMpv {
    child: Child,
    folder: PathBuf,
}

impl RealMpv {
    /// Makes a video of ten minutes, then opens it twice with a few more options.
    pub(super) fn start(name: &str, options: &[&str]) -> Self {
        let folder =
            std::env::temp_dir().join(format!("teto-real-mpv-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        let video = folder.join("Some Show - 05.mkv");
        let made = Self::command()
            .args(["--ovc=mpeg4", "--of=matroska"])
            .arg(format!("--o={}", video.display()))
            .arg("av://lavfi:testsrc=duration=600:size=32x32:rate=2")
            .status()
            .expect("mpv");
        assert!(made.success(), "the video is made");
        std::fs::copy(&video, folder.join("Some Show - 06.mkv")).expect("copy");
        let child = Self::command()
            .args(["--vo=null", "--ao=null"])
            .args(options)
            .args([&video, &folder.join("Some Show - 06.mkv")])
            .spawn()
            .expect("mpv");
        Self { child, folder }
    }

    fn command() -> Command {
        let program = std::env::var("TETO_TEST_MPV").expect("TETO_TEST_MPV");
        let mut command = Command::new(program);
        command
            .args(["--no-config", "--no-terminal"])
            .stdin(Stdio::null());
        command
    }

    pub(super) fn process(&self) -> u32 {
        self.child.id()
    }

    /// The path of the first video.
    pub(super) fn video(&self) -> PathBuf {
        self.folder.join("Some Show - 05.mkv")
    }
}

/// Only the mpv started here is stopped.
impl Drop for RealMpv {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Waits until something is true, for a few seconds.
pub(super) fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Whether two paths are the same file, however they are written.
pub(super) fn same(one: &Path, other: &Path) -> bool {
    one.canonicalize()
        .is_ok_and(|one| other.canonicalize().is_ok_and(|other| one == other))
}
