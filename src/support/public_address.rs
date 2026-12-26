use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use laravel::http::client::reqwest::dns::{Addrs, Name, Resolve, Resolving};
use laravel::http::client::reqwest::redirect::Policy;
use laravel::http::client::reqwest::{ClientBuilder, Url};
const MAX_REDIRECTS: usize = 5;

#[derive(Debug, thiserror::Error)]
#[error("internal addresses are refused")]
pub struct InternalAddress;

/// Whether the address is on the public internet: not loopback, private, link-local,
/// multicast or any other special-purpose range, in either IP version.
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

/// Whether a feed may be requested from this URL, judging by the URL alone:
/// `http` or `https`, and no internal IP address written as the host.
pub fn allows(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && match url.host_str().map(|host| host.trim_matches(['[', ']'])) {
            Some(host) => host.parse::<IpAddr>().map_or(true, is_public),
            None => false,
        }
}

/// Makes the transport refuse internal addresses wherever a request can end up:
/// every name is resolved here and connects only to the public addresses it has,
/// and each redirect is checked again.
pub fn guard(transport: ClientBuilder) -> ClientBuilder {
    transport
        .no_proxy()
        .dns_resolver(Arc::new(PublicResolver))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() > MAX_REDIRECTS {
                attempt.error("too many redirects")
            } else if allows(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error(InternalAddress)
            }
        }))
}

pub fn is_refusal(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut current = Some(error);
    while let Some(error) = current {
        if error.is::<InternalAddress>() {
            return true;
        }
        current = error.source();
    }

    false
}

struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addresses: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|address| is_public(address.ip()))
                .collect();

            if addresses.is_empty() {
                return Err(InternalAddress.into());
            }

            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [first, second, third, _] = address.octets();

    !(first == 0
        || address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_multicast()
        || address.is_documentation()
        || first >= 240
        || (first == 100 && (64..128).contains(&second))
        || (first == 192 && second == 0 && third == 0)
        || (first == 198 && (18..20).contains(&second)))
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let segments = address.segments();

    if let Some(mapped) = address.to_ipv4_mapped() {
        return is_public_v4(mapped);
    }

    // NAT64 carries an IPv4 address in its last 32 bits
    if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        let [high, low] = [segments[6], segments[7]];
        return is_public_v4(Ipv4Addr::from((u32::from(high) << 16) | u32::from(low)));
    }

    let is_ipv4_compatible = segments[..6] == [0; 6];
    let is_local_nat64 = segments[..3] == [0x64, 0xff9b, 1];
    let is_unique_local = segments[0] & 0xfe00 == 0xfc00;
    let is_link_local = segments[0] & 0xffc0 == 0xfe80;
    let is_documentation = segments[..2] == [0x2001, 0xdb8];

    !(is_ipv4_compatible
        || is_local_nat64
        || is_unique_local
        || is_link_local
        || is_documentation
        || address.is_multicast())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_addresses_are_not_public() {
        for address in [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "192.168.1.1",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "64:ff9b:1::1",
            "fc00::1",
            "fd00:ec2::254",
            "fe80::1",
            "ff02::1",
        ] {
            assert!(!is_public(address.parse().unwrap()), "{address} should be refused");
        }
    }

    #[test]
    fn internet_addresses_are_public() {
        for address in [
            "1.1.1.1",
            "140.82.121.4",
            "172.32.0.1",
            "2606:4700::1111",
            "::ffff:1.1.1.1",
            "64:ff9b::101:101",
        ] {
            assert!(is_public(address.parse().unwrap()), "{address} should be allowed");
        }
    }

    #[test]
    fn urls_naming_an_internal_address_are_refused() {
        for url in [
            "http://127.0.0.1/feed.xml",
            "http://[::1]:8000/feed.xml",
            "https://192.168.1.10/feed",
            "ftp://example.com/feed.xml",
            "file:///etc/passwd",
        ] {
            assert!(!allows(&Url::parse(url).unwrap()), "{url} should be refused");
        }

        assert!(allows(&Url::parse("https://feed.laravel-news.com/").unwrap()));
        assert!(allows(&Url::parse("http://1.1.1.1/feed.xml").unwrap()));
    }
}
