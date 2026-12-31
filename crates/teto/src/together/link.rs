//! The text a host gives its friends, and the secrets in it.

use std::net::{IpAddr, SocketAddr};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use zeroize::Zeroizing;

use super::address::{PrivateAddr, PublicAddr, Target};
use super::secure::{KEY, PublicKey, Secret};

const PREFIX: &str = "teto-watch:";
/// The version of the link and of everything that is said through it.
const VERSION: u8 = 2;
const IPV4: u8 = 4;
const IPV6: u8 = 6;
/// An IPv4 address of the internet: a link has to say that it leads there.
const INTERNET: u8 = 104;
/// The most bytes a link holds: the version, both keys, the address and its family, the port.
const BYTES: usize = 1 + KEY + KEY + 1 + 16 + 2;
/// Longer than any link, so a pasted book is not decoded.
const LONGEST: usize = 200;

/// Where a session is and what proves that one was invited to it. Whoever has it can ask to join.
#[derive(Clone, PartialEq, Eq)]
pub struct Link {
    pub(super) address: Target,
    pub(super) port: u16,
    /// Proves the host: only it has the private half.
    pub(super) host: PublicKey,
    /// Proves that a guest was given the link.
    pub(super) secret: Secret,
}

/// Why a text is not a link that can be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// It is something else.
    NotALink,
    /// It was cut or changed on the way.
    Broken,
    /// It comes from another version of the app.
    OtherVersion,
    /// It leads to an address of the internet without saying so, or to none at all.
    PublicAddress,
}

impl Link {
    /// Reads a pasted link, spaces and line breaks around it aside.
    pub fn parse(text: &str) -> Result<Self, LinkError> {
        let text = text.trim();
        if text.len() > LONGEST {
            return Err(LinkError::NotALink);
        }
        let code = text.strip_prefix(PREFIX).ok_or(LinkError::NotALink)?;
        let bytes = URL_SAFE_NO_PAD.decode(code);
        let bytes = Zeroizing::new(bytes.map_err(|_| LinkError::Broken)?);
        let (&version, rest) = bytes.split_first().ok_or(LinkError::Broken)?;
        if version != VERSION {
            return Err(LinkError::OtherVersion);
        }
        let (host, rest) = rest.split_first_chunk::<KEY>().ok_or(LinkError::Broken)?;
        let (secret, rest) = rest.split_first_chunk::<KEY>().ok_or(LinkError::Broken)?;
        let (&family, rest) = rest.split_first().ok_or(LinkError::Broken)?;
        let (rest, port) = rest.split_last_chunk::<2>().ok_or(LinkError::Broken)?;
        let ip = match family {
            IPV4 | INTERNET => <[u8; 4]>::try_from(rest).map(IpAddr::from),
            IPV6 => <[u8; 16]>::try_from(rest).map(IpAddr::from),
            _ => return Err(LinkError::Broken),
        }
        .map_err(|_| LinkError::Broken)?;
        let port = u16::from_be_bytes(*port);
        if port == 0 {
            return Err(LinkError::Broken);
        }
        let address = match (family, ip) {
            (INTERNET, IpAddr::V4(ip)) => PublicAddr::new(ip).map(Target::Internet),
            _ => PrivateAddr::new(ip).map(Target::Private),
        };
        Ok(Self {
            address: address.ok_or(LinkError::PublicAddress)?,
            port,
            host: PublicKey(*host),
            secret: Secret::from(*secret),
        })
    }

    /// The link as text, to copy or show because the user asked. It is a secret: it never goes
    /// into a log, a toast or a file.
    pub fn reveal(&self) -> Zeroizing<String> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(BYTES));
        bytes.push(VERSION);
        bytes.extend_from_slice(&self.host.0);
        bytes.extend_from_slice(self.secret.bytes());
        match self.address.ip() {
            IpAddr::V4(ip) => {
                bytes.push(match self.is_public() {
                    true => INTERNET,
                    false => IPV4,
                });
                bytes.extend_from_slice(&ip.octets());
            }
            IpAddr::V6(ip) => {
                bytes.push(IPV6);
                bytes.extend_from_slice(&ip.octets());
            }
        }
        bytes.extend_from_slice(&self.port.to_be_bytes());
        let code = Zeroizing::new(URL_SAFE_NO_PAD.encode(&*bytes));
        Zeroizing::new(format!("{PREFIX}{}", *code))
    }

    /// Whether it leads to a computer across the internet.
    pub fn is_public(&self) -> bool {
        matches!(self.address, Target::Internet(_))
    }

    pub(super) fn target(&self) -> SocketAddr {
        SocketAddr::new(self.address.ip(), self.port)
    }
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Link(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(ip: &str) -> Link {
        Link {
            address: Target::Private(
                PrivateAddr::new(ip.parse().expect("an address")).expect("a private one"),
            ),
            port: 40123,
            host: PublicKey([7; KEY]),
            secret: Secret::random().expect("random bytes"),
        }
    }

    fn encoded(bytes: &[u8]) -> String {
        format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
    }

    fn bytes_of(link: &Link) -> Vec<u8> {
        let text = link.reveal();
        let code = text.strip_prefix(PREFIX).expect("the prefix");
        URL_SAFE_NO_PAD.decode(code).expect("base64")
    }

    #[test]
    fn a_link_reads_back_as_it_was() {
        for ip in ["192.168.1.20", "100.100.1.1", "fd7a:115c:a1e0::1"] {
            let link = link(ip);
            let text = format!("  {}\r\n", *link.reveal());
            assert_eq!(Link::parse(&text), Ok(link));
        }
    }

    #[test]
    fn a_link_to_the_internet_says_so_and_no_other_leads_there() {
        let link = Link {
            address: Target::Internet(PublicAddr::parse("8.8.8.8").expect("a public one")),
            ..link("10.0.0.1")
        };
        let read = Link::parse(&link.reveal()).expect("a link");
        assert!(read.is_public() && read == link);
        assert_eq!(read.target().ip().to_string(), "8.8.8.8");
        let changed = |at: usize, value: u8| {
            let mut bytes = bytes_of(&link);
            bytes[at] = value;
            Link::parse(&encoded(&bytes))
        };
        let family = 1 + KEY + KEY;
        assert_eq!(changed(family, IPV4), Err(LinkError::PublicAddress));
        // Neither does it lead into someone's home or their own computer.
        for first in [0, 10, 127, 224] {
            assert_eq!(changed(family + 1, first), Err(LinkError::PublicAddress));
        }
        assert!(!format!("{link:?} {:?}", link.address).contains('8'));
    }

    #[test]
    fn two_links_never_share_a_secret() {
        assert_ne!(link("10.0.0.1").secret, link("10.0.0.1").secret);
    }

    #[test]
    fn a_cut_changed_or_foreign_link_is_refused_and_never_a_panic() {
        let bytes = bytes_of(&link("192.168.1.20"));
        for length in 0..bytes.len() {
            assert!(Link::parse(&encoded(&bytes[..length])).is_err(), "{length}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(Link::parse(&encoded(&longer)), Err(LinkError::Broken));

        let changed = |at: usize, value: u8| {
            let mut bytes = bytes.clone();
            bytes[at] = value;
            Link::parse(&encoded(&bytes))
        };
        assert_eq!(changed(0, 1), Err(LinkError::OtherVersion));
        assert_eq!(changed(1 + KEY + KEY, IPV6), Err(LinkError::Broken));
        assert_eq!(changed(1 + KEY + KEY, 9), Err(LinkError::Broken));
        // 192.168.1.20 becomes 8.168.1.20
        assert_eq!(changed(2 + KEY + KEY, 8), Err(LinkError::PublicAddress));

        for text in [
            "",
            "https://example.com",
            "teto-watch",
            "\u{202e}teto-watch:AA",
        ] {
            assert_eq!(Link::parse(text), Err(LinkError::NotALink), "{text:?}");
        }
        assert_eq!(Link::parse("teto-watch:é*"), Err(LinkError::Broken));
        let book = format!("{PREFIX}{}", "A".repeat(1 << 20));
        assert_eq!(Link::parse(&book), Err(LinkError::NotALink));
    }

    #[test]
    fn a_link_prints_nothing_of_itself() {
        let link = link("192.168.1.20");
        let printed = format!(
            "{link:?} {:?} {:?} {:?}",
            link.secret, link.host, link.address
        );
        assert_eq!(
            printed,
            "Link(..) Secret(..) PublicKey(..) Private(PrivateAddr(..))"
        );
    }
}
