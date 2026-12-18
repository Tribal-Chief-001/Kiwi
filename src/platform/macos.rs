use crate::metrics::{KernelTcpInfo, PlatformInfo};
use std::os::unix::io::{AsRawFd, RawFd};

pub fn detect_platform_info(specified_iface: Option<&str>) -> PlatformInfo {
    let iface = specified_iface.unwrap_or("en0").to_string();
    let is_virtual = super::is_virtual_interface(&iface);
    let is_wireless = is_wireless_interface(&iface);
    let link_type = if is_virtual {
        "Virtual Overlay".to_string()
    } else if is_wireless {
        "Wi-Fi".to_string()
    } else {
        "macOS CoreWLAN/Link".to_string()
    };
    PlatformInfo {
        interface_name: iface,
        link_speed_mbps: None,
        link_type,
        is_virtual,
        bottleneck_warning: None,
    }
}

pub fn is_wireless_interface(name: &str) -> bool {
    let lower = name.to_lowercase();
    name.starts_with("en0")
        || lower.starts_with("wl")
        || lower.contains("wi-fi")
        || lower.contains("wireless")
        || lower.contains("wlan")
}

/// Bind an unconnected socket2::Socket to a specific network interface via IP_BOUND_IF / IPV6_BOUND_IF.
pub fn bind_socket_to_interface(
    socket: &socket2::Socket,
    iface: &str,
    is_ipv6: bool,
) -> std::io::Result<()> {
    let c_iface = std::ffi::CString::new(iface).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Invalid interface: {}", e),
        )
    })?;
    let if_index = unsafe { libc::if_nametoindex(c_iface.as_ptr()) };
    if if_index == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Network interface '{}' not found", iface),
        ));
    }
    let idx_u32: u32 = if_index;
    let fd = socket.as_raw_fd();
    let (level, optname) = if is_ipv6 {
        (libc::IPPROTO_IPV6, 125) // IPV6_BOUND_IF on Darwin
    } else {
        (libc::IPPROTO_IP, 25) // IP_BOUND_IF on Darwin
    };
    let res = unsafe {
        libc::setsockopt(
            fd,
            level,
            optname,
            &idx_u32 as *const _ as *const libc::c_void,
            std::mem::size_of::<u32>() as libc::socklen_t,
        )
    };
    if res != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

pub fn apply_socket_optimizations<S: AsRawFd>(socket: &S, _specified_iface: Option<&str>) {
    let fd = socket.as_raw_fd();
    unsafe {
        // macOS also supports TCP_NOTSENT_LOWAT
        let lowat: libc::c_uint = 16384;
        let _ = libc::setsockopt(
            fd,
            libc::IPPROTO_TCP,
            0x201, // TCP_NOTSENT_LOWAT on darwin
            &lowat as *const _ as *const libc::c_void,
            std::mem::size_of::<libc::c_uint>() as libc::socklen_t,
        );
    }
}

/// Exact Apple XNU `<netinet/tcp.h>` `struct tcp_connection_info` (112 bytes on 64-bit).
#[repr(C)]
#[derive(Default)]
pub struct DarwinTcpConnectionInfo {
    pub tcpi_state: u8,
    pub tcpi_snd_wscale: u8,
    pub tcpi_rcv_wscale: u8,
    pub __pad1: u8,
    pub tcpi_options: u32,
    pub tcpi_flags: u32,
    pub tcpi_rto: u32,
    pub tcpi_maxseg: u32,
    pub tcpi_snd_ssthresh: u32,
    pub tcpi_snd_cwnd: u32,
    pub tcpi_snd_wnd: u32,
    pub tcpi_snd_sbbytes: u32,
    pub tcpi_rcv_wnd: u32,
    pub tcpi_rttcur: u32,
    pub tcpi_srtt: u32,
    pub tcpi_rttvar: u32,
    pub tcpi_tfo: u32,
    pub tcpi_txpackets: u64,
    pub tcpi_txbytes: u64,
    pub tcpi_txretransmitbytes: u64,
    pub tcpi_rxpackets: u64,
    pub tcpi_rxbytes: u64,
    pub tcpi_rxoutoforderbytes: u64,
    pub tcpi_txretransmitpackets: u64,
}

const _: () = assert!(std::mem::size_of::<DarwinTcpConnectionInfo>() == 112);

/// Read live kernel TCP socket metrics via getsockopt(TCP_CONNECTION_INFO) directly from Darwin kernel
pub fn read_tcp_info(fd: RawFd) -> Option<KernelTcpInfo> {
    if fd < 0 {
        return None;
    }
    unsafe {
        let mut info: DarwinTcpConnectionInfo = std::mem::zeroed();
        let mut len = std::mem::size_of::<DarwinTcpConnectionInfo>() as libc::socklen_t;
        // TCP_CONNECTION_INFO on Darwin is 0x106
        let res = libc::getsockopt(
            fd,
            libc::IPPROTO_TCP,
            0x106,
            &mut info as *mut _ as *mut libc::c_void,
            &mut len,
        );
        if res == 0 && (len as usize) >= 56 {
            // Darwin tcpi_snd_cwnd is in bytes; convert to MSS packet count for cross-platform parity.
            let mss = if info.tcpi_maxseg > 0 {
                info.tcpi_maxseg
            } else {
                1460
            };
            let cwnd_pkts = if info.tcpi_snd_cwnd > 0 {
                (info.tcpi_snd_cwnd / mss).max(1)
            } else {
                0
            };
            let retrans_pkts = if (len as usize) >= 112 {
                info.tcpi_txretransmitpackets as u32
            } else {
                0
            };
            Some(KernelTcpInfo {
                rtt_us: info.tcpi_srtt.saturating_mul(1000),
                min_rtt_us: info.tcpi_rttcur.saturating_mul(1000),
                snd_cwnd: cwnd_pkts,
                retrans: retrans_pkts,
                total_retrans: retrans_pkts,
                delivery_rate_bps: None,
            })
        } else {
            None
        }
    }
}
