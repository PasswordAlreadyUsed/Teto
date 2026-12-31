//! Where each anime was watched last, sealed in the vault as one value: pages, files and
//! addresses say much of someone, and an address may hold a key.

use crate::data::paths::AppPaths;
use crate::domain::resume::Left;
use crate::platform::secret::secret_store;

/// The vault key.
const KEY: &str = "resume";
/// How many anime are kept, the latest first.
const KEPT: usize = 300;

/// What is kept, or nothing when it cannot be read: it is only lost comfort.
pub fn load(paths: &AppPaths) -> Vec<Left> {
    let stored = match secret_store(&paths.secrets_dir()).load(KEY) {
        Ok(stored) => stored,
        Err(error) => {
            log::warn!("teto: where the anime were left cannot be read ({error})");
            None
        }
    };
    stored
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save(paths: &AppPaths, left: &[Left]) -> Result<(), String> {
    let mut left: Vec<&Left> = left.iter().collect();
    left.sort_by_key(|left| std::cmp::Reverse(left.at));
    left.truncate(KEPT);
    let store = secret_store(&paths.secrets_dir());
    if left.is_empty() {
        return store.remove(KEY).map_err(|error| error.to_string());
    }
    let bytes = serde_json::to_vec(&left).map_err(|error| error.to_string())?;
    store.store(KEY, &bytes).map_err(|error| error.to_string())
}
