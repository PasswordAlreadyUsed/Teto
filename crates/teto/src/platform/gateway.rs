//! The router a network of this computer goes through.

use std::net::Ipv4Addr;

/// The address of the router on the network this computer has `local` on, or `None` when that
/// network has none, as the inner network of a VPN, or when the system cannot tell.
pub fn gateway_of(local: Ipv4Addr) -> Option<Ipv4Addr> {
    system::gateway_of(local)
}

#[cfg(windows)]
mod system {
    use std::net::Ipv4Addr;

    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};

    /// More than any computer has cards for.
    const MOST: u32 = 1024 * 1024;

    pub fn gateway_of(local: Ipv4Addr) -> Option<Ipv4Addr> {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS
            | GAA_FLAG_SKIP_ANYCAST
            | GAA_FLAG_SKIP_MULTICAST
            | GAA_FLAG_SKIP_DNS_SERVER;
        let mut size: u32 = 16 * 1024;
        loop {
            // u64s, since what is written there starts with one.
            let mut room = vec![0u64; size.div_ceil(8) as usize];
            let first = room.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            // SAFETY: `first` leads to `size` bytes at least, aligned for the structure.
            let answer = unsafe {
                GetAdaptersAddresses(
                    u32::from(AF_INET),
                    flags,
                    std::ptr::null(),
                    first,
                    &mut size,
                )
            };
            match answer {
                NO_ERROR => {
                    // SAFETY: the system filled the list, whose links lead inside `room`, which
                    // outlives the reading.
                    return unsafe { find(first, local) };
                }
                ERROR_BUFFER_OVERFLOW if size <= MOST => {}
                _ => return None,
            }
        }
    }

    /// # Safety
    ///
    /// `card` starts a list `GetAdaptersAddresses` filled, which is still there.
    unsafe fn find(mut card: *const IP_ADAPTER_ADDRESSES_LH, local: Ipv4Addr) -> Option<Ipv4Addr> {
        // SAFETY: every link is null or leads to an entry of the list.
        while let Some(entry) = unsafe { card.as_ref() } {
            let mut own = entry.FirstUnicastAddress;
            let mut here = false;
            // SAFETY: as above.
            while let Some(address) = unsafe { own.as_ref() } {
                // SAFETY: as above.
                here |= unsafe { read(&address.Address) } == Some(local);
                own = address.Next;
            }
            // SAFETY: as above.
            if here && let Some(gateway) = unsafe { entry.FirstGatewayAddress.as_ref() } {
                // SAFETY: as above.
                return unsafe { read(&gateway.Address) }.filter(|ip| !ip.is_unspecified());
            }
            card = entry.Next;
        }
        None
    }

    /// # Safety
    ///
    /// `address` comes from the list, so that it leads to as many bytes as it says.
    unsafe fn read(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
        if address.lpSockaddr.is_null()
            || (address.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>()
        {
            return None;
        }
        // SAFETY: there is room for one, checked above; it may be aligned for less.
        let socket = unsafe { address.lpSockaddr.cast::<SOCKADDR_IN>().read_unaligned() };
        // SAFETY: every reading of the four bytes is valid.
        let bytes = unsafe { socket.sin_addr.S_un.S_addr };
        (socket.sin_family == AF_INET).then(|| Ipv4Addr::from(bytes.to_ne_bytes()))
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::net::Ipv4Addr;

    pub fn gateway_of(local: Ipv4Addr) -> Option<Ipv4Addr> {
        let cards = if_addrs::get_if_addrs().ok()?;
        let card = cards.into_iter().find(|card| card.ip() == local)?.name;
        let routes = std::fs::read_to_string("/proc/net/route").ok()?;
        super::routed(&routes, &card)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use std::net::Ipv4Addr;

    pub fn gateway_of(_: Ipv4Addr) -> Option<Ipv4Addr> {
        None
    }
}

/// The router of `card` in Linux's table of routes: a line for each, with addresses written as
/// the number the processor has them as.
#[cfg(any(target_os = "linux", test))]
fn routed(table: &str, card: &str) -> Option<Ipv4Addr> {
    table.lines().skip(1).find_map(|line| {
        let mut words = line.split_whitespace();
        let (name, to, through) = (words.next()?, words.next()?, words.next()?);
        let through = u32::from_str_radix(through, 16).ok()?;
        (name == card && to == "00000000" && through != 0)
            .then(|| Ipv4Addr::from(through.to_ne_bytes()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_endian = "little")]
    fn linux_routes_name_the_router_of_each_card() {
        let table = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\n\
            wg0\t00000000\t00000000\t0001\t0\t0\t50\t00000000\n\
            eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\n\
            eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\n";
        assert_eq!(routed(table, "eth0"), Some(Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(routed(table, "wg0"), None);
        assert_eq!(routed(table, "wlan0"), None);
    }

    #[test]
    fn this_computer_alone_goes_through_no_router() {
        assert_eq!(gateway_of(Ipv4Addr::LOCALHOST), None);
    }
}
