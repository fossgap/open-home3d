//! Public supplier pages and cited product swatches use an isolated HTTP
//! client. Resolve the name once and pin every address for this one request.
//! Never reuse a connection, proxy, cookies or authorization from the model.
use home_model::Result;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

const PRIVATE: &str = "Use a public HTTPS product or price link.";

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !(a == 0
                || a >= 224
                || v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_documentation()
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && (b == 18 || b == 19))
                || (a == 192 && b == 0 && c == 0)
                || (a == 192 && b == 88 && c == 99))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            // Global unicast only. Exclude translation, documentation and
            // tunnelling prefixes, including IPv4-mapped addresses.
            (0x2000..=0x3fff).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}

pub(crate) async fn get(
    url: reqwest::Url,
    local_port: Option<u16>,
    failed: &'static str,
) -> Result<reqwest::RequestBuilder> {
    let host = url.host_str().ok_or(PRIVATE)?;
    let port = url.port_or_known_default().ok_or(PRIVATE)?;
    // An explicitly configured loopback feed also permits deterministic
    // offline tests. A project can never grant access to this port.
    let local = host == "127.0.0.1" && Some(port) == local_port && port != 0;
    if !local && (url.scheme() != "https" || port != 443) {
        return Err(PRIVATE.into());
    }
    let addresses: Vec<SocketAddr> = if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
    {
        vec![SocketAddr::new(ip, port)]
    } else {
        tokio::net::lookup_host((host, port))
            .await
            .map_err(|_| failed)?
            .collect()
    };
    if addresses.is_empty() || (!local && !addresses.iter().all(|a| public(a.ip()))) {
        return Err(PRIVATE.into());
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(12))
        .user_agent(concat!("Open-Home-3D/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| failed)?;
    Ok(client.get(url))
}

/// Attribute scanner for the short script and meta start tags only. A
/// malformed attribute cannot consume content outside its own tag.
pub(crate) fn attribute<'a>(mut tag: &'a str, wanted: &str) -> Option<&'a str> {
    while !tag.is_empty() {
        tag = tag.trim_start();
        let k = tag
            .find(|c: char| c.is_ascii_whitespace() || c == '=')
            .unwrap_or(tag.len());
        let name = &tag[..k];
        tag = tag[k..].trim_start();
        let Some(value) = tag.strip_prefix('=') else {
            continue;
        };
        tag = value.trim_start();
        let end;
        let result;
        if let Some(ch @ ('\'' | '"')) = tag.chars().next() {
            tag = &tag[1..];
            end = tag.find(ch)?;
            result = &tag[..end];
            tag = &tag[end + 1..];
        } else {
            end = tag.find(char::is_whitespace).unwrap_or(tag.len());
            result = &tag[..end];
            tag = &tag[end..];
        }
        if name.eq_ignore_ascii_case(wanted) {
            return Some(result);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_non_public_addresses() {
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "10.0.0.1",
            "169.254.169.254",
            "172.16.0.3",
            "192.168.9.9",
            "100.64.0.1",
            "::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "fe80::a",
            "2001:db8::1",
            "2002:7f00:1::1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
    }
}
