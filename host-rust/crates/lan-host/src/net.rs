use std::net::{IpAddr, Ipv4Addr};

/// Collect non-loopback IPv4 addresses, preferring RFC1918 LAN ranges.
pub fn lan_ipv4s() -> Vec<String> {
    let mut ips = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let IpAddr::V4(v4) = iface.ip() {
                if v4.is_unspecified() || v4.is_link_local() {
                    continue;
                }
                ips.push(v4.to_string());
            }
        }
    }
    ips.sort_by_key(|ip| lan_rank(ip));
    ips.dedup();
    if ips.is_empty() {
        ips.push(Ipv4Addr::LOCALHOST.to_string());
    }
    ips
}

fn lan_rank(ip: &str) -> u8 {
    if ip.starts_with("192.168.") {
        0
    } else if ip.starts_with("10.") {
        1
    } else if ip.starts_with("172.") {
        2
    } else {
        3
    }
}

pub fn primary_lan_ip() -> String {
    lan_ipv4s()
        .into_iter()
        .next()
        .unwrap_or_else(|| "127.0.0.1".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_returns_an_address() {
        let ips = lan_ipv4s();
        assert!(!ips.is_empty());
        assert!(!primary_lan_ip().is_empty());
    }
}
