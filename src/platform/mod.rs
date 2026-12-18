#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub mod generic {
    use crate::metrics::PlatformInfo;
    pub fn detect_platform_info(specified_iface: Option<&str>) -> PlatformInfo {
        PlatformInfo {
            interface_name: specified_iface.unwrap_or("eth0").to_string(),
            link_speed_mbps: None,
            link_type: "Generic Link".to_string(),
            is_virtual: false,
            bottleneck_warning: None,
        }
    }
    pub fn is_wireless_interface(name: &str) -> bool {
        let lower = name.to_lowercase();
        lower.starts_with("wl")
            || lower.contains("wi-fi")
            || lower.contains("wireless")
            || lower.contains("wlan")
    }
    pub fn apply_socket_optimizations<S>(_socket: &S, _specified_iface: Option<&str>) {}
    pub fn bind_socket_to_interface(
        _socket: &socket2::Socket,
        iface: &str,
        _is_ipv6: bool,
    ) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            format!(
                "Interface binding (-I {}) is not supported on this platform",
                iface
            ),
        ))
    }
    pub fn read_tcp_info(_fd: i32) -> Option<crate::metrics::KernelTcpInfo> {
        None
    }
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub use generic::*;

/// Determine if an interface is virtual across platforms (bridges, containers, tunnels, VPNs)
pub fn is_virtual_interface(name: &str) -> bool {
    let prefixes = [
        "veth",
        "docker",
        "br-",
        "tun",
        "tap",
        "wg",
        "tailscale",
        "dummy",
        "virbr",
        "cni",
        "flannel",
        "kube",
        "podman",
        "utun",
        "bridge",
        "p2p",
        "awdl",
        "llw",
        "cloudflarewarp",
        "warp",
        "nordlynx",
        "mullvad",
        "zt",
        "ppp",
    ];
    let lower = name.to_lowercase();
    lower == "lo"
        || prefixes.iter().any(|prefix| lower.starts_with(prefix))
        || lower.contains("virtual")
        || lower.contains("loopback")
        || lower.contains("vethernet")
}
