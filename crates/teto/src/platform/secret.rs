//! File-based secret store.
//!
//! The [`SecretStore`] interface stays independent of the platform. On Windows, each value is
//! encrypted with DPAPI (user scope) then written to its own file; elsewhere, it is sealed with a
//! key that the desktop keyring keeps (`sealed`). No error message contains the secret value.

use std::path::Path;

use crate::platform::SecretStore;

/// Builds the store suited to the current platform.
///
/// `secrets_dir` belongs to Teto.
pub fn secret_store(secrets_dir: &Path) -> Box<dyn SecretStore> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::DpapiStore::new(secrets_dir.to_path_buf()))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Box::new(crate::platform::sealed::SealedStore::new(
            secrets_dir.to_path_buf(),
        ))
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::ffi::c_void;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    use crate::platform::{SecretError, SecretStore};

    /// Never display an interface during encryption or decryption.
    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            data_in: *const DataBlob,
            data_descr: *const u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt_struct: *mut c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            data_in: *const DataBlob,
            data_descr: *mut *mut u16,
            optional_entropy: *const DataBlob,
            reserved: *mut c_void,
            prompt_struct: *mut c_void,
            flags: u32,
            data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    /// DPAPI store: one file encrypted by key under `secrets_dir`.
    pub struct DpapiStore {
        directory: PathBuf,
    }

    impl DpapiStore {
        pub fn new(directory: PathBuf) -> Self {
            Self { directory }
        }

        fn path_for(&self, key: &str) -> PathBuf {
            let mut name = String::with_capacity(key.len() + 4);
            for character in key.chars() {
                if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                    name.push(character);
                } else {
                    name.push('_');
                }
            }
            name.push_str(".bin");
            self.directory.join(name)
        }
    }

    impl SecretStore for DpapiStore {
        fn store(&self, key: &str, secret: &[u8]) -> Result<(), SecretError> {
            if secret.is_empty() {
                return self.remove(key);
            }
            let encrypted = protect(secret)?;
            write_atomic(&self.path_for(key), &encrypted)
                .map_err(|_| SecretError::Backend("cannot write the secret file"))
        }

        fn load(&self, key: &str) -> Result<Option<Vec<u8>>, SecretError> {
            match fs::read(self.path_for(key)) {
                Ok(bytes) => unprotect(&bytes).map(Some),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(_) => Err(SecretError::Backend("cannot read the secret file")),
            }
        }

        fn remove(&self, key: &str) -> Result<(), SecretError> {
            match fs::remove_file(self.path_for(key)) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(_) => Err(SecretError::Backend("cannot remove the secret file")),
            }
        }
    }

    fn protect(secret: &[u8]) -> Result<Vec<u8>, SecretError> {
        let input = DataBlob {
            cb_data: secret.len() as u32,
            pb_data: secret.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        // SAFETY: `input` points to the `secret` slice, valid for the duration of the call;
        // `output` is an initialized structure that DPAPI fills.
        let result = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if result == 0 || output.pb_data.is_null() {
            return Err(SecretError::Backend("DPAPI refused to encrypt"));
        }
        // SAFETY: on success, DPAPI returns a buffer of `cb_data` bytes allocated with LocalAlloc;
        // it must be freed by LocalFree.
        let bytes =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(bytes)
    }

    fn unprotect(encrypted: &[u8]) -> Result<Vec<u8>, SecretError> {
        if encrypted.is_empty() {
            return Err(SecretError::Backend("empty secret file"));
        }
        let input = DataBlob {
            cb_data: encrypted.len() as u32,
            pb_data: encrypted.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        // SAFETY: same guarantees as `protect`; the optional output descriptor is ignored
        // (`null_mut`).
        let result = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if result == 0 || output.pb_data.is_null() {
            return Err(SecretError::Backend("DPAPI refused to decrypt"));
        }
        // SAFETY: same contract as for `protect`.
        let bytes =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() };
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(bytes)
    }

    fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid secret name"))?;
        let temporary = path.with_file_name(format!("{name}.tmp"));
        fs::write(&temporary, bytes)?;
        if let Err(error) = fs::rename(&temporary, path) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        Ok(())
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
                let path = std::env::temp_dir().join(format!(
                    "teto-dpapi-{}-{}",
                    std::process::id(),
                    unique
                ));
                let _ = fs::remove_dir_all(&path);
                fs::create_dir_all(&path).expect("the test folder");
                Self(path)
            }
        }

        impl Drop for TempDir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn dpapi_round_trip_is_scoped_to_the_key() {
            let directory = TempDir::new();
            let store = DpapiStore::new(directory.0.clone());
            let key = "jellyfin.api_key";

            assert_eq!(store.load(key).expect("read while missing"), None);
            store.store(key, b"secret-value").expect("encryption");

            let stored = fs::read(directory.0.join("jellyfin.api_key.bin")).expect("file");
            assert_ne!(
                stored, b"secret-value",
                "the file must not be in clear text"
            );

            let value = store.load(key).expect("decrypted").expect("value");
            assert_eq!(value, b"secret-value");

            store.remove(key).expect("removal");
            assert_eq!(store.load(key).expect("read after the removal"), None);
            store.remove(key).expect("removal is idempotent");
        }
    }
}
