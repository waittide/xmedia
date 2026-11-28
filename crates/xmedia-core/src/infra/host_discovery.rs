use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostAddressCandidateDto {
    pub url: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostAddressesResponseDto {
    pub host_id: String,
    pub addresses: Vec<HostAddressCandidateDto>,
}

fn classify_ipv4(ip: Ipv4Addr) -> Option<(&'static str, u8)> {
    let octets = ip.octets();
    if ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || octets[0] == 0
    {
        return None;
    }
    // RFC 5737 documentation ranges (used as dummy UDP route targets, never real host IPs)
    if (octets[0] == 192 && octets[1] == 0 && octets[2] == 2)
        || (octets[0] == 198 && octets[1] == 51 && octets[2] == 100)
        || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
    {
        return None;
    }
    // Tailscale / Carrier-Grade NAT 100.64.0.0/10
    if octets[0] == 100 && (64..=127).contains(&octets[1]) {
        return Some(("tailscale", 3));
    }
    if octets[0] == 192 && octets[1] == 168 {
        return Some(("lan", 0));
    }
    if octets[0] == 10 {
        return Some(("lan", 1));
    }
    if octets[0] == 172 && (16..=31).contains(&octets[1]) {
        return Some(("lan", 2));
    }
    Some(("wan", 5))
}

fn classify_ipv6(ip: Ipv6Addr) -> Option<(&'static str, u8)> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return classify_ipv4(mapped);
    }
    let segs = ip.segments();
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return None;
    }
    // Link-local fe80::/10
    if (segs[0] & 0xffc0) == 0xfe80 {
        return None;
    }
    // RFC 3849 documentation 2001:db8::/32
    if segs[0] == 0x2001 && segs[1] == 0x0db8 {
        return None;
    }
    // Unique local fc00::/7 or global unicast 2000::/3
    if (segs[0] & 0xfe00) == 0xfc00 || (segs[0] & 0xe000) == 0x2000 {
        return Some(("ipv6", 4));
    }
    None
}

pub fn classify_candidate_ip(ip: IpAddr) -> Option<(&'static str, u8)> {
    match ip.to_canonical() {
        IpAddr::V4(v4) => classify_ipv4(v4),
        IpAddr::V6(v6) => classify_ipv6(v6),
    }
}

fn probe_outbound_ip_v4() -> Option<IpAddr> {
    let sock = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0))).ok()?;
    sock.connect(SocketAddr::from((Ipv4Addr::new(198, 51, 100, 1), 80)))
        .ok()?;
    Some(sock.local_addr().ok()?.ip().to_canonical())
}

fn probe_outbound_ip_v6() -> Option<IpAddr> {
    let sock = UdpSocket::bind(SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0))).ok()?;
    let target = Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, 0, 1);
    sock.connect(SocketAddr::from((target, 80))).ok()?;
    Some(sock.local_addr().ok()?.ip().to_canonical())
}

#[cfg(target_os = "linux")]
fn collect_linux_proc_ips(out: &mut Vec<IpAddr>) {
    if let Ok(fib) = std::fs::read_to_string("/proc/net/fib_trie") {
        let mut prev_ip: Option<Ipv4Addr> = None;
        for line in fib.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("|-- ") {
                prev_ip = rest
                    .split_whitespace()
                    .next()
                    .and_then(|tok| tok.parse::<Ipv4Addr>().ok());
            } else if trimmed.starts_with("/32 host LOCAL")
                && let Some(ip) = prev_ip.take()
            {
                out.push(IpAddr::V4(ip));
            }
        }
    }

    if let Ok(inet6) = std::fs::read_to_string("/proc/net/if_inet6") {
        for line in inet6.lines() {
            let Some(hex_ip) = line.split_whitespace().next() else {
                continue;
            };
            if hex_ip.len() != 32 {
                continue;
            }
            if let Ok(raw) = u128::from_str_radix(hex_ip, 16) {
                out.push(IpAddr::V6(Ipv6Addr::from(raw)));
            }
        }
    }
}

/// Discovers non-loopback local network interface IP addresses sorted by LAN preference.
pub fn discover_local_network_ips() -> Vec<(IpAddr, &'static str)> {
    let mut raw_ips = Vec::new();
    if let Some(v4) = probe_outbound_ip_v4() {
        raw_ips.push(v4);
    }
    if let Some(v6) = probe_outbound_ip_v6() {
        raw_ips.push(v6);
    }
    #[cfg(target_os = "linux")]
    collect_linux_proc_ips(&mut raw_ips);

    let mut seen = HashSet::new();
    let mut classified = Vec::new();
    for ip in raw_ips {
        let canonical = ip.to_canonical();
        if !seen.insert(canonical) {
            continue;
        }
        if let Some((kind, rank)) = classify_candidate_ip(canonical) {
            classified.push((canonical, kind, rank));
        }
    }

    classified.sort_by(|a, b| {
        a.2.cmp(&b.2)
            .then_with(|| a.0.to_string().cmp(&b.0.to_string()))
    });
    classified.truncate(16);
    classified
        .into_iter()
        .map(|(ip, kind, _)| (ip, kind))
        .collect()
}

pub fn format_origin_url(scheme: &str, host: &str, port: Option<u16>) -> String {
    let default_port = if scheme.eq_ignore_ascii_case("https") {
        443
    } else {
        80
    };
    let formatted_host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    match port {
        Some(p) if p != default_port => format!("{scheme}://{formatted_host}:{p}"),
        _ => format!("{scheme}://{formatted_host}"),
    }
}

fn is_loopback_host_str(host: &str) -> bool {
    let clean = host.trim().trim_start_matches('[').trim_end_matches(']');
    if clean.eq_ignore_ascii_case("localhost") {
        return true;
    }
    clean
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

/// Builds ordered candidate base URLs for multi-address client racing and QR device pairing.
pub fn build_candidate_urls(
    scheme: &str,
    request_host_port: Option<(&str, Option<u16>)>,
    discovered_ips: &[(IpAddr, &'static str)],
) -> Vec<HostAddressCandidateDto> {
    let normalized_scheme = if scheme.eq_ignore_ascii_case("https") {
        "https"
    } else {
        "http"
    };
    let mut out = Vec::new();
    let mut seen_urls = HashSet::new();

    if let Some((req_host, req_port)) = request_host_port {
        let trimmed_host = req_host.trim();
        if !trimmed_host.is_empty() && !is_loopback_host_str(trimmed_host) {
            let clean_ip_str = trimmed_host.trim_start_matches('[').trim_end_matches(']');
            let kind = clean_ip_str
                .parse::<IpAddr>()
                .ok()
                .and_then(|ip| classify_candidate_ip(ip).map(|(k, _)| k))
                .unwrap_or("origin");
            let url = format_origin_url(normalized_scheme, trimmed_host, req_port);
            if seen_urls.insert(url.clone()) {
                out.push(HostAddressCandidateDto {
                    url,
                    kind: kind.to_string(),
                });
            }
        }
    }

    // Only synthesize direct `http://<local-ip>:<port>` candidates when serving plain HTTP
    // (or when a loopback HTTP port is known), avoiding broken `https://192.168.x.x` certs
    // when behind a domain TLS reverse proxy.
    if normalized_scheme == "http" {
        let port = request_host_port.and_then(|(_, p)| p);
        for &(ip, kind) in discovered_ips {
            let host_str = ip.to_string();
            let url = format_origin_url("http", &host_str, port);
            if seen_urls.insert(url.clone()) {
                out.push(HostAddressCandidateDto {
                    url,
                    kind: kind.to_string(),
                });
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_candidate_ip_distinguishes_lan_tailscale_ipv6_and_rejects_loopback_or_doc() {
        assert_eq!(
            classify_candidate_ip("192.168.1.42".parse().unwrap()),
            Some(("lan", 0))
        );
        assert_eq!(
            classify_candidate_ip("10.0.0.8".parse().unwrap()),
            Some(("lan", 1))
        );
        assert_eq!(
            classify_candidate_ip("100.101.102.103".parse().unwrap()),
            Some(("tailscale", 3))
        );
        assert_eq!(
            classify_candidate_ip("fd7a:115c:a1e0::1".parse().unwrap()),
            Some(("ipv6", 4))
        );
        assert_eq!(classify_candidate_ip("127.0.0.1".parse().unwrap()), None);
        assert_eq!(classify_candidate_ip("169.254.10.2".parse().unwrap()), None);
        assert_eq!(classify_candidate_ip("198.51.100.1".parse().unwrap()), None);
        assert_eq!(classify_candidate_ip("fe80::1".parse().unwrap()), None);
    }

    #[test]
    fn build_candidate_urls_replaces_loopback_with_lan_and_preserves_https_domain() {
        let discovered = vec![
            ("192.168.1.50".parse().unwrap(), "lan"),
            ("100.90.1.2".parse().unwrap(), "tailscale"),
            ("fd00::abcd".parse().unwrap(), "ipv6"),
        ];

        let from_localhost =
            build_candidate_urls("http", Some(("localhost", Some(3000))), &discovered);
        assert_eq!(from_localhost.len(), 3);
        assert_eq!(from_localhost[0].url, "http://192.168.1.50:3000");
        assert_eq!(from_localhost[0].kind, "lan");
        assert_eq!(from_localhost[1].url, "http://100.90.1.2:3000");
        assert_eq!(from_localhost[1].kind, "tailscale");
        assert_eq!(from_localhost[2].url, "http://[fd00::abcd]:3000");
        assert_eq!(from_localhost[2].kind, "ipv6");

        let from_https_proxy =
            build_candidate_urls("https", Some(("media.example.com", None)), &discovered);
        assert_eq!(from_https_proxy.len(), 1);
        assert_eq!(from_https_proxy[0].url, "https://media.example.com");
        assert_eq!(from_https_proxy[0].kind, "origin");
    }
}
