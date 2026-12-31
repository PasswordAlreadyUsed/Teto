//! Which addresses a session may use: private ones and this computer's own, and one public
//! address when the user says that theirs leads to this computer.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// An address that is not reachable from the internet by itself. Nothing else can be listened
/// on, and nothing else is dialled or accepted but in a session opened to the internet.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PrivateAddr(IpAddr);

/// The address of a home on the internet, as its router has it. This computer never listens on
/// it: the router has to send on what comes to it, once its owner set it to or was asked (`router`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublicAddr(Ipv4Addr);

impl PublicAddr {
    /// `ip` when anyone on the internet could be there.
    pub fn new(ip: Ipv4Addr) -> Option<Self> {
        let [a, b, c, _] = ip.octets();
        let reserved = kind(ip.into()).is_some()
            || ip.is_link_local()
            || ip.is_documentation()
            // 0.0.0.0/8, multicast, and what was never given out.
            || a == 0
            || a >= 224
            // Protocol assignments, old 6to4 relays, and networks for measuring.
            || [a, b, c] == [192, 0, 0]
            || [a, b, c] == [192, 88, 99]
            || (a == 198 && b & 0xfe == 18);
        (!reserved).then_some(Self(ip))
    }

    /// The same from what someone typed.
    pub fn parse(text: &str) -> Option<Self> {
        Self::new(text.trim().parse().ok()?)
    }

    pub fn ip(self) -> Ipv4Addr {
        self.0
    }
}

impl std::fmt::Debug for PublicAddr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PublicAddr(..)")
    }
}

/// What a home's router has on its other side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beyond {
    /// The internet: whoever has this address can come as far as the router.
    Internet(PublicAddr),
    /// The inner network of the internet provider, who gives one address to many homes (CGNAT):
    /// nobody can come from the internet, whatever the router does.
    Provider,
    /// Another private network: a second router, or a provider that uses such addresses.
    Router,
    /// Nothing: the router is not connected, or does not say.
    Nothing,
}

impl Beyond {
    /// What a router is on that has `ip` on its other side.
    pub fn of(ip: Ipv4Addr) -> Self {
        match PublicAddr::new(ip) {
            Some(public) => Self::Internet(public),
            None if is_shared(ip) => Self::Provider,
            None if ip.is_private() => Self::Router,
            None => Self::Nothing,
        }
    }
}

/// Where a link leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Private(PrivateAddr),
    Internet(PublicAddr),
}

impl Target {
    pub fn ip(self) -> IpAddr {
        match self {
            Self::Private(address) => address.ip(),
            Self::Internet(address) => address.ip().into(),
        }
    }
}

/// The kind of network an address is on, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NetworkKind {
    /// A home or office network, or the inner network of a VPN.
    Local,
    /// `100.64.0.0/10`: a VPN such as Tailscale, or the inner network of some internet
    /// providers.
    Shared,
    /// A private IPv6 network, as VPNs use.
    Unique,
    /// This computer only.
    Loopback,
}

/// An address of this computer a session can be opened on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// The network card's name, as the system shows it.
    pub name: String,
    pub address: PrivateAddr,
    pub kind: NetworkKind,
}

impl PrivateAddr {
    /// `ip` when it is private, an IPv4 address written as IPv6 being judged as what it is.
    pub fn new(ip: IpAddr) -> Option<Self> {
        let ip = ip.to_canonical();
        kind(ip).map(|_| Self(ip))
    }

    pub fn ip(self) -> IpAddr {
        self.0
    }
}

impl std::fmt::Debug for PrivateAddr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PrivateAddr(..)")
    }
}

/// The addresses of this computer a session can be opened on. It has two for itself alone, of
/// which the IPv4 one is enough.
pub fn networks() -> std::io::Result<Vec<Network>> {
    let mut found: Vec<Network> = if_addrs::get_if_addrs()?
        .into_iter()
        .filter(if_addrs::Interface::is_oper_up)
        .filter(|card| card.ip() != IpAddr::V6(Ipv6Addr::LOCALHOST))
        .filter_map(|card| {
            let address = PrivateAddr::new(card.ip())?;
            Some(Network {
                kind: kind(address.ip())?,
                name: card.name,
                address,
            })
        })
        .collect();
    found.sort_by_key(|network| (network.kind, network.address.ip()));
    found.dedup_by_key(|network| network.address);
    Ok(found)
}

/// The kind of private network `ip` is on, or `None` for every other address: public, link-local,
/// multicast, broadcast and unspecified ones.
fn kind(ip: IpAddr) -> Option<NetworkKind> {
    match ip {
        IpAddr::V4(ip) if ip.is_loopback() => Some(NetworkKind::Loopback),
        IpAddr::V4(ip) if ip.is_private() => Some(NetworkKind::Local),
        IpAddr::V4(ip) if is_shared(ip) => Some(NetworkKind::Shared),
        IpAddr::V6(ip) if ip.is_loopback() => Some(NetworkKind::Loopback),
        IpAddr::V6(ip) if is_unique(ip) => Some(NetworkKind::Unique),
        _ => None,
    }
}

/// `100.64.0.0/10`, RFC 6598.
fn is_shared(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    first == 100 && second & 0xc0 == 0x40
}

/// `fc00::/7`, RFC 4193.
fn is_unique(ip: Ipv6Addr) -> bool {
    ip.segments()[0] & 0xfe00 == 0xfc00
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(ip: &str) -> Option<NetworkKind> {
        let ip = ip.parse().expect("an address");
        PrivateAddr::new(ip).and_then(|address| kind(address.ip()))
    }

    #[test]
    fn private_addresses_are_taken() {
        for (ip, expected) in [
            ("10.0.0.1", NetworkKind::Local),
            ("172.16.0.1", NetworkKind::Local),
            ("172.31.255.254", NetworkKind::Local),
            ("192.168.1.20", NetworkKind::Local),
            ("100.64.0.1", NetworkKind::Shared),
            ("100.127.255.254", NetworkKind::Shared),
            ("fd7a:115c:a1e0::1", NetworkKind::Unique),
            ("fc00::1", NetworkKind::Unique),
            ("127.0.0.1", NetworkKind::Loopback),
            ("::1", NetworkKind::Loopback),
            ("::ffff:192.168.1.20", NetworkKind::Local),
            ("::ffff:100.100.1.1", NetworkKind::Shared),
        ] {
            assert_eq!(kind_of(ip), Some(expected), "{ip}");
        }
    }

    #[test]
    fn a_public_address_is_one_that_anyone_can_have() {
        for ip in [
            "8.8.8.8",
            "1.1.1.1",
            "100.63.255.255",
            " 172.32.0.1 ",
            "223.255.255.254",
        ] {
            assert!(PublicAddr::parse(ip).is_some(), "{ip}");
        }
        for ip in [
            "",
            "example.com",
            "8.8.8.8:26386",
            "8.8.8",
            "::1",
            "2606:4700:4700::1111",
            "0.1.2.3",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.1.1",
            "172.16.0.1",
            "192.0.0.1",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "240.0.0.1",
            "255.255.255.255",
        ] {
            assert_eq!(PublicAddr::parse(ip), None, "{ip}");
        }
    }

    #[test]
    fn every_other_address_is_refused() {
        for ip in [
            "0.0.0.0",
            "::",
            "8.8.8.8",
            "100.63.255.255",
            "100.128.0.0",
            "172.15.0.1",
            "172.32.0.1",
            "192.169.0.1",
            "169.254.10.10",
            "224.0.0.1",
            "255.255.255.255",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "2001:db8::1",
            "2606:4700:4700::1111",
            // public addresses in disguise: mapped, translated and tunnelled ones
            "::ffff:8.8.8.8",
            "::ffff:0.0.0.0",
            "::ffff:169.254.1.1",
            "::8.8.8.8",
            "::10.0.0.1",
            "64:ff9b::a00:1",
            "2002:a00:1::1",
        ] {
            assert_eq!(kind_of(ip), None, "{ip}");
        }
    }

    #[test]
    fn this_computer_is_offered_only_on_private_addresses() {
        for network in networks().expect("the cards of this computer") {
            assert_eq!(kind(network.address.ip()), Some(network.kind));
        }
    }
}
