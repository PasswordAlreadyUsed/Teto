//! Secret vault for systems without DPAPI.
//!
//! Each value is sealed with ChaCha20-Poly1305 in its own file, as DPAPI does under Windows. The
//! master key comes from the host application, which keeps it in the desktop keyring (Secret
//! Service, Keychain) and, failing that, in a file readable by its owner alone: the vault method of
//! Teto.
//!
//! Until [`unlock`] has received the key, every operation fails with a clear message: a value is
//! never written in plain text.
//!
//! The module is compiled everywhere, so that its rules are tested on all systems; Windows does not
//! use it.

#![cfg_attr(windows, allow(dead_code))]

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chacha20poly1305::aead::{Aead as _, KeyInit as _, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};

use crate::platform::{SecretError, SecretStore};

/// Bytes of the master key.
pub const MASTER: usize = 32;

/// Extension of sealed files, distinct from that of DPAPI files.
const EXTENSION: &str = "sealed";

/// Bytes of the unique number that precedes each sealed value.
const NONCE: usize = 12;

static KEY: OnceLock<[u8; MASTER]> = OnceLock::new();

/// Gives the master key to the vault, once for the whole session.
pub fn unlock(master: &[u8]) -> Result<(), SecretError> {
    let master = <[u8; MASTER]>::try_from(master)
        .map_err(|_| SecretError::Backend("master key of an invalid length"))?;
    KEY.set(master)
        .map_err(|_| SecretError::Backend("vault already open"))
}

/// A new random master key.
pub fn new_master() -> Result<[u8; MASTER], SecretError> {
    let mut master = [0; MASTER];
    random(&mut master)?;
    Ok(master)
}

/// True if values are already sealed under `directory`: making another key would make them
/// unreadable.
pub fn holds_secrets(directory: &Path) -> bool {
    fs::read_dir(directory).is_ok_and(|files| {
        files.flatten().any(|file| {
            file.path()
                .extension()
                .is_some_and(|kind| kind == EXTENSION)
        })
    })
}

/// Writes `bytes` to a file readable by its owner alone, never leaving a partial version behind.
pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    fs::create_dir_all(folder)?;
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let _ = fs::remove_file(&temporary);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// The vault: one sealed file per key under `directory`.
pub struct SealedStore {
    directory: PathBuf,
    master: Option<[u8; MASTER]>,
}

impl SealedStore {
    /// A vault opened with the session key, if there is one.
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            master: match cfg!(feature = "test-support") {
                true => Some([7; MASTER]),
                false => KEY.get().copied(),
            },
        }
    }

    fn key(&self) -> Result<ChaCha20Poly1305, SecretError> {
        let master = self.master.as_ref().ok_or(SecretError::Unavailable(
            "the desktop's keychain did not give the key of the vault",
        ))?;
        ChaCha20Poly1305::new_from_slice(master)
            .map_err(|_| SecretError::Backend("invalid master key"))
    }

    fn path_for(&self, key: &str) -> PathBuf {
        let name: String = key
            .chars()
            .map(|character| match character {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => character,
                _ => '_',
            })
            .collect();
        self.directory.join(format!("{name}.{EXTENSION}"))
    }
}

impl SecretStore for SealedStore {
    fn store(&self, key: &str, secret: &[u8]) -> Result<(), SecretError> {
        if secret.is_empty() {
            return self.remove(key);
        }
        let sealing = self.key()?;
        let mut nonce = [0; NONCE];
        random(&mut nonce)?;
        // The name is authenticated: a renamed file does not pass for another secret.
        let sealed = sealing
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: secret,
                    aad: key.as_bytes(),
                },
            )
            .map_err(|_| SecretError::Backend("cannot encrypt"))?;
        let bytes = [&nonce[..], &sealed].concat();
        write_private(&self.path_for(key), &bytes)
            .map_err(|_| SecretError::Backend("cannot write the secret file"))
    }

    fn load(&self, key: &str) -> Result<Option<Vec<u8>>, SecretError> {
        let bytes = match fs::read(self.path_for(key)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => {
                return Err(SecretError::Backend("cannot read the secret file"));
            }
        };
        let opening = self.key()?;
        let refused = SecretError::Backend("secret file refused by the key of the vault");
        let Some((nonce, sealed)) = bytes.split_first_chunk::<NONCE>() else {
            return Err(refused);
        };
        opening
            .decrypt(
                &Nonce::from(*nonce),
                Payload {
                    msg: sealed,
                    aad: key.as_bytes(),
                },
            )
            .map(Some)
            .map_err(|_| refused)
    }

    fn remove(&self, key: &str) -> Result<(), SecretError> {
        match fs::remove_file(self.path_for(key)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(SecretError::Backend("cannot remove the secret file")),
        }
    }
}

fn random(bytes: &mut [u8]) -> Result<(), SecretError> {
    getrandom::fill(bytes).map_err(|_| SecretError::Backend("no random generator"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("teto-sealed-{}-{unique}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }

        fn store(&self, master: Option<u8>) -> SealedStore {
            SealedStore {
                directory: self.0.clone(),
                master: master.map(|byte| [byte; MASTER]),
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_secret_opens_only_with_its_key_and_under_its_name() {
        let folder = TempDir::new();
        let store = folder.store(Some(1));
        assert!(!holds_secrets(&folder.0));
        store
            .store("jellyfin.api_key", b"secret-value")
            .expect("sealed");
        assert!(holds_secrets(&folder.0));

        let path = folder.0.join("jellyfin.api_key.sealed");
        let raw = fs::read(&path).expect("file");
        assert!(!raw.windows(6).any(|part| part == b"secret"));
        assert_eq!(
            store.load("jellyfin.api_key").expect("opened").as_deref(),
            Some(&b"secret-value"[..])
        );

        assert!(folder.store(Some(2)).load("jellyfin.api_key").is_err());
        fs::rename(&path, folder.0.join("mal.access_token.sealed")).expect("renamed");
        assert!(store.load("mal.access_token").is_err());
    }

    #[test]
    fn a_locked_store_refuses_to_write_and_says_why() {
        let folder = TempDir::new();
        let locked = folder.store(None);
        assert!(matches!(
            locked.store("key", b"value"),
            Err(SecretError::Unavailable(_))
        ));
        assert!(!folder.0.exists());
        assert_eq!(locked.load("key"), Ok(None));
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let folder = TempDir::new();
        let store = folder.store(Some(1));
        store.store("key", b"value").expect("sealed");
        let path = folder.0.join("key.sealed");
        let mut raw = fs::read(&path).expect("file");
        *raw.last_mut().expect("bytes") ^= 1;
        fs::write(&path, &raw).expect("damaged");
        assert!(store.load("key").is_err());
        fs::write(&path, b"short").expect("cut");
        assert!(store.load("key").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_private_file_is_readable_by_its_owner_alone() {
        use std::os::unix::fs::PermissionsExt as _;

        let folder = TempDir::new();
        let path = folder.0.join("private");
        write_private(&path, b"value").expect("written");
        let mode = fs::metadata(&path).expect("file").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
