//! Opening a URL in the default browser.
//!
//! The system-specific code stays isolated here. Under Windows, `ShellExecuteW` is called directly:
//! the URL is never interpreted by a shell. macOS uses `open`, the other Unixes `xdg-open`. Only
//! `http(s)` URLs are accepted.

use std::io;

/// Opens `url` in the default browser, without waiting for it to close.
///
/// The opening happens on a separate thread (see [`hand_over`]): only the validation of the URL is
/// passed back to the caller; a failure to open is logged.
pub fn open_url(url: &str) -> io::Result<()> {
    hand_over(url, false)
}

/// Opens `url` in the default browser as a background tab: the page opens, but the focus stays on
/// the window that had it. Under Windows the browser takes the foreground by itself; the original
/// window takes it back straight away (see [`keep_foreground`]). macOS uses `open -g`. The other
/// Unixes have no way to ask for it: the behaviour is that of [`open_url`].
pub fn open_url_in_background(url: &str) -> io::Result<()> {
    hand_over(url, true)
}

/// Validates `url` then opens it on a separate thread and returns immediately: `ShellExecuteW`
/// pumps the window messages, and called from an interface thread it makes tasks replay during the
/// handling of a click (the application's `RefCell` is then already borrowed and the program
/// stops).
fn hand_over(url: &str, background: bool) -> io::Result<()> {
    if !is_supported(url) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "only http(s) URLs are allowed",
        ));
    }
    let url = url.to_owned();
    // The window to keep in the foreground is the one from before the click: it is read here,
    // before the browser starts.
    let foreground = foreground();
    std::thread::Builder::new()
        .name("open-url".into())
        .spawn(move || {
            if let Err(error) = open(&url, background, foreground) {
                log::warn!("teto: cannot open a page in the browser ({error})");
            }
        })?;
    Ok(())
}

/// An identifier of the foreground window, `0` when there is none or when the system does not allow
/// taking it back.
fn foreground() -> usize {
    #[cfg(target_os = "windows")]
    {
        keep_foreground::current()
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

fn open(url: &str, background: bool, foreground: usize) -> io::Result<()> {
    if !is_supported(url) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "only http(s) URLs are allowed",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::{OsStr, c_void};
        use std::os::windows::ffi::OsStrExt;
        use std::ptr;

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: *mut c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show: i32,
            ) -> *mut c_void;
        }

        const SW_SHOWNORMAL: i32 = 1;
        const SW_SHOWNOACTIVATE: i32 = 4;

        let wide = |value: &str| -> Vec<u16> {
            OsStr::new(value)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };
        let operation = wide("open");
        let file = wide(url);
        let show = match background {
            true => SW_SHOWNOACTIVATE,
            false => SW_SHOWNORMAL,
        };
        // ShellExecuteW returns a value <= 32 on failure.
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                operation.as_ptr(),
                file.as_ptr(),
                ptr::null(),
                ptr::null(),
                show,
            )
        };
        if result as isize <= 32 {
            return Err(io::Error::other(
                "the system could not open the URL (ShellExecuteW)",
            ));
        }
        if background {
            keep_foreground::restore(foreground);
        }
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        let _ = foreground;
        let mut command = Command::new("open");
        if background {
            command.arg("-g");
        }
        command.arg(url).spawn()?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::process::Command;
        let _ = (background, foreground);
        Command::new("xdg-open").arg(url).spawn()?;
    }

    Ok(())
}

/// Gives the foreground back to the window that had it before a page was opened.
///
/// Windows lets a browser already launched come to the front, whatever `ShellExecuteW` asks. A
/// thread therefore watches the foreground for a few seconds and gives it back to the original
/// window as soon as another takes it, then stops once calm has returned, so as not to fight the
/// user for the focus.
#[cfg(target_os = "windows")]
pub(super) mod keep_foreground {
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    type Window = usize;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn SetForegroundWindow(window: *mut c_void) -> i32;
        fn IsWindow(window: *mut c_void) -> i32;
        fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
        fn AttachThreadInput(from: u32, to: u32, attach: i32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    /// How long the browser may take to come to the front (startup included).
    const WATCH: Duration = Duration::from_secs(5);
    /// The calm that follows a foreground takeback before stopping the watch.
    const QUIET: Duration = Duration::from_millis(1500);
    const STEP: Duration = Duration::from_millis(50);

    /// The window in the foreground now, `0` when there is none.
    pub fn current() -> Window {
        unsafe { GetForegroundWindow() as Window }
    }

    /// Gives the foreground to `window`. Windows refuses `SetForegroundWindow` to a process that is
    /// no longer in the foreground: the thread briefly attaches to that of the window that took it,
    /// which lifts the refusal without touching the keyboard.
    fn raise(window: Window) {
        unsafe {
            let holder = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
            let me = GetCurrentThreadId();
            let attached = holder != 0 && holder != me && AttachThreadInput(me, holder, 1) != 0;
            SetForegroundWindow(window as *mut c_void);
            if attached {
                AttachThreadInput(me, holder, 0);
            }
        }
    }

    /// Gives the foreground back once to `window`, if another took it.
    pub fn give_back(window: Window) {
        // SAFETY: `IsWindow` accepts any value.
        if window != 0 && current() != window && unsafe { IsWindow(window as *mut c_void) } != 0 {
            raise(window);
        }
    }

    /// Watches the foreground and gives `window` back as soon as another window takes it.
    pub fn restore(window: Window) {
        if window == 0 {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("keep-foreground".into())
            .spawn(move || {
                let started = Instant::now();
                let mut restored: Option<Instant> = None;
                while started.elapsed() < WATCH {
                    std::thread::sleep(STEP);
                    if unsafe { IsWindow(window as *mut c_void) } == 0 {
                        return;
                    }
                    if current() != window {
                        raise(window);
                        restored = Some(Instant::now());
                    } else if restored.is_some_and(|at| at.elapsed() >= QUIET) {
                        return;
                    }
                }
            });
    }
}

fn is_supported(url: &str) -> bool {
    let url = url.trim();
    url.starts_with("https://") || url.starts_with("http://")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_urls_are_accepted() {
        assert!(is_supported("https://myanimelist.net/anime/41491"));
        assert!(is_supported("http://192.168.1.10:8096"));
        assert!(!is_supported("file:///C:/secret.txt"));
        assert!(!is_supported("javascript:alert(1)"));
        assert!(!is_supported(""));
    }

    #[test]
    fn invalid_scheme_is_rejected_before_spawning() {
        let error = open_url("file:///C:/secret.txt").expect_err("refused scheme");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}
