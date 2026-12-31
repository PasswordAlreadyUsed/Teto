//! One Teto at a time. It keeps running once its window is closed, so starting it again
//! brings that one back instead of opening a second one on the same accounts and the same list.
//!
//! Nothing travels between the two but the wish to be shown, and only one user's processes of one
//! session can ask.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use tokio::sync::mpsc::UnboundedSender;

/// What the start of this process found.
pub enum Instance {
    /// Nothing else runs. The claim holds until this is dropped.
    First(Claim),
    /// Another one runs, and was asked to show its window.
    Running,
}

/// What this process holds while it is the one that runs. `None` when the system refused, in
/// which case the app starts all the same, as if it were alone.
pub struct Claim(#[expect(dead_code, reason = "held, never read")] Option<system::Claim>);

/// Takes the place of the one that runs, or asks the one that has it to show itself. `wake` hears
/// every later start.
pub fn claim(wake: UnboundedSender<()>) -> Instance {
    match system::claim(&name(), wake) {
        Ok(Some(claim)) => Instance::First(Claim(Some(claim))),
        Ok(None) => Instance::Running,
        Err(error) => {
            log::warn!("single: cannot tell whether teto already runs ({error})");
            Instance::First(Claim(None))
        }
    }
}

/// The name the instances of one profile share. A debug build pointed at another profile stands
/// apart from the user's own.
fn name() -> String {
    match state::test_profile() {
        None => "teto".to_owned(),
        Some(folder) => {
            let mut hasher = DefaultHasher::new();
            folder.hash(&mut hasher);
            format!("teto-{:016x}", hasher.finish())
        }
    }
}

#[cfg(windows)]
mod system {
    use std::io;
    use std::ptr::null;

    use tokio::sync::mpsc::UnboundedSender;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, INFINITE, SetEvent, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

    /// The event of the one that runs, which exists as long as a process holds it.
    pub struct Claim(HANDLE);

    impl Drop for Claim {
        fn drop(&mut self) {
            // SAFETY: the handle came from `CreateEventW` and is closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn claim(name: &str, wake: UnboundedSender<()>) -> io::Result<Option<Claim>> {
        // `Local\` keeps the name to this user's session.
        let name: Vec<u16> = format!("Local\\{name}\0").encode_utf16().collect();
        // SAFETY: the name ends with a zero, and the default security closes the event to others.
        let event = unsafe { CreateEventW(null(), 0, 0, name.as_ptr()) };
        // SAFETY: read right after the call it is about.
        let known = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let claim = Claim(event);
        if known {
            // SAFETY: the event is open. The one that runs may only come to the front if the
            // process the user just started lets it.
            let asked = unsafe {
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(claim.0)
            };
            return match asked {
                0 => Err(io::Error::last_os_error()),
                _ => Ok(None),
            };
        }
        let event = event as usize;
        std::thread::Builder::new()
            .name("single-instance".to_owned())
            .spawn(move || {
                // SAFETY: the claim keeps the event open for the life of the app.
                while unsafe { WaitForSingleObject(event as HANDLE, INFINITE) } == WAIT_OBJECT_0 {
                    if wake.send(()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Some(claim))
    }
}

#[cfg(unix)]
mod system {
    use std::io;
    use std::os::unix::fs::DirBuilderExt as _;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    use tokio::sync::mpsc::UnboundedSender;

    /// The socket of the one that runs, removed when it ends.
    pub struct Claim(PathBuf);

    impl Drop for Claim {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    pub fn claim(name: &str, wake: UnboundedSender<()>) -> io::Result<Option<Claim>> {
        let path = folder()?.join(format!("{name}.sock"));
        // Reaching it is the whole message.
        if UnixStream::connect(&path).is_ok() {
            return Ok(None);
        }
        // Nobody answers there: it is what a crash left.
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        std::thread::Builder::new()
            .name("single-instance".to_owned())
            .spawn(move || {
                for asked in listener.incoming() {
                    if asked.is_ok() && wake.send(()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Some(Claim(path)))
    }

    /// A folder only this user can enter: the session's own, or one in their cache.
    fn folder() -> io::Result<PathBuf> {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty());
        if let Some(runtime) = runtime {
            return Ok(runtime.into());
        }
        let cache = dirs::cache_dir()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no runtime or cache folder"))?;
        let folder = cache.join("teto").join("run");
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)?;
        Ok(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_wakes_the_first_and_steps_aside() {
        let name = format!("teto-test-{}", std::process::id());
        let (wake, mut woken) = tokio::sync::mpsc::unbounded_channel();
        let first = system::claim(&name, wake.clone()).expect("the system answers");
        assert!(first.is_some(), "nothing else has the name");
        let second = system::claim(&name, wake).expect("the system answers");
        assert!(second.is_none(), "the name is taken");
        assert_eq!(woken.blocking_recv(), Some(()));
    }
}
