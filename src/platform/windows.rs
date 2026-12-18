use crate::metrics::PlatformInfo;

pub fn detect_platform_info(specified_iface: Option<&str>) -> PlatformInfo {
    let iface = specified_iface.unwrap_or("Wi-Fi / Ethernet").to_string();
    let is_virtual = super::is_virtual_interface(&iface);
    let is_wireless = is_wireless_interface(&iface);
    let link_type = if is_virtual {
        "Virtual Overlay".to_string()
    } else if is_wireless {
        "Wi-Fi".to_string()
    } else {
        "Windows Native Link".to_string()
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
    lower.starts_with("wl")
        || lower.contains("wi-fi")
        || lower.contains("wireless")
        || lower.contains("wlan")
}

pub fn bind_socket_to_interface(
    _socket: &socket2::Socket,
    iface: &str,
    _is_ipv6: bool,
) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!(
            "Interface binding (-I {}) is not supported on Windows; omit -I to use OS routing",
            iface
        ),
    ))
}

pub fn apply_socket_optimizations<S>(_socket: &S, _specified_iface: Option<&str>) {
    // Windows socket options if needed
}

pub fn read_tcp_info(_fd: i32) -> Option<crate::metrics::KernelTcpInfo> {
    None
}
