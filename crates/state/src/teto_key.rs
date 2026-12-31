//! The master key Teto's secrets are sealed under, on the systems without DPAPI.
//!
//! The key lives in the OS keychain. A desktop with
//! no keychain service, such as a bare Wayland compositor with no Secret Service running, gets a
//! key file readable by the owner alone instead, beside Teto's data. Whoever can read that file
//! as the owner can open the secrets.
//!
//! The key must never change once a secret is sealed under it, so a fresh one is made only when
//! neither the keychain nor the key file holds one and nothing is sealed yet. A keychain that
//! fails to answer leaves the secrets locked for the session rather than replacing the key.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use gpui::{AppContext as _, AsyncApp};
use teto_core::platform::sealed::{MASTER, holds_secrets, new_master, unlock, write_private};

/// The keychain entry the master key is stored under.
const KEYCHAIN_URL: &str = "teto://secrets";
const KEYCHAIN_USER: &str = "teto";
/// What a keychain error says when the desktop has no Secret Service at all, rather than one
/// that is locked, busy or declined. Only these count as having no keychain to ask. Inside
/// Flatpak or Snap the keychain is reached through the Secret portal, which a desktop with no
/// keyring behind it does not offer.
const NO_SERVICE: [&str; 4] = [
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
    "address error",
    "`org.freedesktop.portal.Secret` was not found",
];

/// Where the key and what it seals are kept.
pub(crate) struct Places {
    pub key_file: PathBuf,
    pub secrets: PathBuf,
    /// Whether to ask the keychain. A test run leaves the user's alone and keeps to its folder.
    pub keychain: bool,
}

/// Finds the master key, or makes and stores one on a first run, and opens the secrets with it.
pub(crate) async fn open(places: Places, cx: &mut AsyncApp) -> Result<()> {
    let master = master(&places, cx).await?;
    unlock(&master).map_err(|error| anyhow!("{error}"))
}

/// The keychain answering that it holds no key is not proof that none exists, since macOS
/// answers the same when the user declines its prompt. An existing key file is used then.
async fn master(places: &Places, cx: &mut AsyncApp) -> Result<Vec<u8>> {
    let file = places.key_file.clone();
    let stored = cx.background_spawn(async move { from_file(&file) }).await?;
    if !places.keychain {
        return match stored {
            Some(master) => Ok(master),
            None => fresh(places, false, cx).await,
        };
    }
    let read = cx.update(|cx| cx.read_credentials(KEYCHAIN_URL)).await;
    match (read, stored) {
        (Ok(Some((_, master))), _) if master.len() == MASTER => Ok(master),
        (Ok(Some(_)), _) => bail!("the keychain holds a key of the wrong length"),
        (_, Some(master)) => Ok(master),
        (Ok(None), None) => fresh(places, true, cx).await,
        (Err(error), None) if no_service(&error) => {
            log::warn!("teto: there is no keychain, using a key file: {error:#}");
            fresh(places, false, cx).await
        }
        (Err(error), None) => Err(error.context(
            "the keychain did not answer and there is no key file, so no key is made until a \
             launch where it does",
        )),
    }
}

/// Makes a new master key and stores it in the keychain when `keychain` allows, or in the key
/// file. It refuses while any secret is sealed, since that was done under a key that still
/// exists somewhere.
async fn fresh(places: &Places, keychain: bool, cx: &mut AsyncApp) -> Result<Vec<u8>> {
    let secrets = places.secrets.clone();
    if cx
        .background_spawn(async move { holds_secrets(&secrets) })
        .await
    {
        bail!("no key was found, but secrets are sealed under one, so no key is made");
    }
    let master = new_master().map_err(|error| anyhow!("{error}"))?;
    if keychain {
        let written = cx
            .update(|cx| cx.write_credentials(KEYCHAIN_URL, KEYCHAIN_USER, &master))
            .await;
        match written {
            Ok(()) => return Ok(master.to_vec()),
            Err(error) => {
                log::warn!("teto: the keychain will not store a key, using a file: {error:#}")
            }
        }
    }
    let file = places.key_file.clone();
    cx.background_spawn(async move { write_private(&file, &master) })
        .await
        .context("cannot write the key file")?;
    Ok(master.to_vec())
}

/// Whether a keychain error means the desktop has no keychain at all, which a later launch will
/// not change, rather than one that failed this time.
fn no_service(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}");
    NO_SERVICE.iter().any(|sign| text.contains(sign))
}

/// The master key from the key file, or `None` when there is no file.
fn from_file(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(master) if master.len() == MASTER => Ok(Some(master)),
        Ok(_) => bail!("the key file has the wrong length"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("cannot read the key file"),
    }
}
