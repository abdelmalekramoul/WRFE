//! The network: Ethernet, Wi-Fi (its name and bars) or not connected. WinRT `NetworkInformation`, which works for a program with no
//! package identity (checked on this build) and needs no location consent for what is read here: the connection profile, its
//! connectivity level, its adapter type and, for Wi-Fi, `GetConnectedSsid` and the adapter's link quality (Native Wifi, no scan),
//! falling back to `GetSignalBars`.
//!
//! EVENTS. `NetworkStatusChanged` says a connection came, went or changed its level. It does NOT say that a Wi-Fi signal got stronger
//! or weaker, so the bars on screen can lag behind the air: [`refresh`] reads again, and the panel calls it when it opens and every
//! 5 s while it is open (never from a timer while it is closed).
//!
//! ONE THREAD (MTA), started by the first [`subscribe`] and kept for the life of the process: the right island shows the network
//! symbol all the time. The WinRT handler only posts a message; the thread reads and publishes.
//!
//! THE ROUTE (the network tile's detail shows the modem's page and the DNS servers): for the adapter the connection is on,
//! Windows' own table of adapters tells the gateway (the modem, whose own pages are at that address), the name servers and the
//! speed of the link (`GetAdaptersAddresses`). Whose a name server is is worked out here ([`dns_owner`]): the modem itself (then
//! the names are asked of the modem, which by default asks the provider's servers), one of the public ones people set by hand, an
//! address of the home network that is not the modem (a filter on a small computer), or an address this does not know.
//!
//! Reading only. Wi-Fi's radio, its list of networks and connecting are `super::radio` and `super::wifi`; this module is what the
//! machine is connected through right now, for the island's symbol and the panel's network tile.

use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS};

// ------------------------------------------------------------------ the thread

/// An address of Windows' table of adapters as text.
pub(crate) unsafe fn ip_of(a: &SOCKET_ADDRESS) -> Option<std::net::IpAddr> {
    unsafe {
        let sa = a.lpSockaddr.as_ref()?;
        if sa.sa_family == AF_INET && a.iSockaddrLength as usize >= size_of::<SOCKADDR_IN>() {
            let v4 = &*(a.lpSockaddr as *const SOCKADDR_IN);
            return Some(std::net::IpAddr::V4(std::net::Ipv4Addr::from(u32::from_be(v4.sin_addr.S_un.S_addr))));
        }
        if sa.sa_family == AF_INET6 && a.iSockaddrLength as usize >= size_of::<SOCKADDR_IN6>() {
            let v6 = &*(a.lpSockaddr as *const SOCKADDR_IN6);
            return Some(std::net::IpAddr::V6(std::net::Ipv6Addr::from(v6.sin6_addr.u.Byte)));
        }
        None
    }
}
