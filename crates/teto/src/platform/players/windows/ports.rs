//! Which process waits on a TCP port.

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

/// Whether a process waits for connections on a port, over IPv4 or IPv6.
pub(in crate::platform::players) fn listens(process: u32, port: u16) -> bool {
    let owns = |local: u32, owner: u32| owner == process && local_port(local) == port;
    rows::<MIB_TCPROW_OWNER_PID>(AF_INET)
        .iter()
        .any(|row| owns(row.dwLocalPort, row.dwOwningPid))
        || rows::<MIB_TCP6ROW_OWNER_PID>(AF_INET6)
            .iter()
            .any(|row| owns(row.dwLocalPort, row.dwOwningPid))
}

/// The port is in the first two bytes, the highest first.
fn local_port(value: u32) -> u16 {
    let bytes = value.to_ne_bytes();
    u16::from_be_bytes([bytes[0], bytes[1]])
}

/// The listening sockets of one family. `Row` has to be the row of that family's table.
fn rows<Row: Copy>(family: u16) -> Vec<Row> {
    let mut size = 16 * 1024u32;
    for _ in 0..5 {
        let mut buffer = vec![0u32; size.div_ceil(4) as usize];
        // SAFETY: the buffer holds at least `size` bytes, and is aligned for the table.
        let status = unsafe {
            GetExtendedTcpTable(
                buffer.as_mut_ptr().cast(),
                &raw mut size,
                0,
                u32::from(family),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if status != NO_ERROR {
            break;
        }
        // The table is the number of its rows, then the rows, all made of 32-bit numbers.
        let count = buffer[0] as usize;
        let room = (buffer.len() - 1) * 4 / size_of::<Row>();
        // SAFETY: `room` keeps the slice in the buffer, whose rows the system wrote.
        let table =
            unsafe { std::slice::from_raw_parts(buffer[1..].as_ptr().cast(), count.min(room)) };
        return table.to_vec();
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_belongs_to_the_process_that_listens_on_it() {
        for address in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(listener) = std::net::TcpListener::bind(address) else {
                continue; // no IPv6 here
            };
            let port = listener.local_addr().expect("address").port();
            assert!(listens(std::process::id(), port), "{address}");
            assert!(!listens(std::process::id() + 1, port), "{address}");
            drop(listener);
            assert!(!listens(std::process::id(), port), "{address}");
        }
    }
}
