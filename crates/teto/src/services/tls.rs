//! TLS shared by the crate's HTTP clients, chosen according to the system.
//!
//! - Windows: Schannel, through `native-tls`. No library to install.
//! - Linux, FreeBSD and macOS: rustls with `ring`, verified by the system certificate store, as in
//!   Teto. `native-tls` would require the OpenSSL development files there.

use ureq::tls::TlsConfig;

/// TLS configuration of the crate's clients.
pub(crate) fn config() -> TlsConfig {
    imp::config()
}

/// Like [`config`], verified by the system roots. On Windows, ureq's default roots refuse the chain
/// of some services ("unable to find any user-specified roots in the final cert chain").
pub(crate) fn system_roots() -> TlsConfig {
    imp::system_roots()
}

/// True if the connection failed for a TLS reason: certificate refused, version…
pub(crate) fn refused(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::Tls(_)) || imp::refused(error)
}

#[cfg(windows)]
mod imp {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

    pub(super) fn config() -> TlsConfig {
        TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .build()
    }

    pub(super) fn system_roots() -> TlsConfig {
        TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build()
    }

    pub(super) fn refused(error: &ureq::Error) -> bool {
        matches!(error, ureq::Error::NativeTls(_))
    }
}

#[cfg(not(windows))]
mod imp {
    use std::sync::Arc;

    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

    pub(super) fn config() -> TlsConfig {
        system_roots()
    }

    // rustls prefers aws-lc-rs, which also resists a quantum computer, but requires CMake at
    // compile time. ring is just as strong against today's threats, and it is Teto's choice.
    #[expect(deprecated)]
    pub(super) fn system_roots() -> TlsConfig {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(provider)
            .build()
    }

    pub(super) fn refused(error: &ureq::Error) -> bool {
        matches!(error, ureq::Error::Rustls(_))
    }
}
