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
            match judge(attempt.previous(), attempt.url(), Site::Any) {
                Verdict::Follow => attempt.follow(),
                Verdict::TooMany => attempt.error("too many redirects"),
                Verdict::Refused => attempt.error(InternalAddress),
            }
        }))
}

#[derive(Debug, thiserror::Error)]
#[error("a request carrying credentials is not redirected to another site")]
pub struct RedirectedElsewhere;

/// `guard` for a request that carries credentials: a redirect is followed only within the
/// site the credentials were given for, so another site never receives them.
pub fn guard_within_site(transport: ClientBuilder) -> ClientBuilder {
    guard(transport).redirect(Policy::custom(|attempt| {
        match judge(attempt.previous(), attempt.url(), Site::Same) {
            Verdict::Follow => attempt.follow(),
            Verdict::TooMany => attempt.error("too many redirects"),
            Verdict::Refused => attempt.error(RedirectedElsewhere),
        }
    }))
}

#[derive(Clone, Copy)]
enum Site {
    Any,
    Same,
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Follow,
    TooMany,
    Refused,
}

/// What to do with a redirect to `next`, after the requests in `previous` (the first is the address asked for).
fn judge(previous: &[Url], next: &Url, site: Site) -> Verdict {
    let stays = match site {
        Site::Any => true,
        Site::Same => previous.first().is_some_and(|asked| is_same_site(asked, next)),
    };

    if previous.len() > MAX_REDIRECTS {
        Verdict::TooMany
    } else if stays && allows(next) {
        Verdict::Follow
    } else {
        Verdict::Refused
    }
}

fn is_same_site(asked: &Url, next: &Url) -> bool {
    asked.scheme() == next.scheme()
        && asked.host_str() == next.host_str()
        && asked.port_or_known_default() == next.port_or_known_default()
}

pub fn is_redirect_elsewhere(error: &(dyn std::error::Error + 'static)) -> bool {
    caused_by::<RedirectedElsewhere>(error)
}

pub fn is_refusal(error: &(dyn std::error::Error + 'static)) -> bool {
    caused_by::<InternalAddress>(error)
}

fn caused_by<Cause: std::error::Error + 'static>(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut current = Some(error);
    while let Some(error) = current {
        if error.is::<Cause>() {
            return true;
        }
        // An I/O error hides the error it wraps from `source`
        let wrapped_by_io = error
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .map(|wrapped| wrapped as &(dyn std::error::Error + 'static));
        current = wrapped_by_io.or_else(|| error.source());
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
        || (first == 192 && second == 88 && third == 99)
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
    let is_site_local = segments[0] & 0xffc0 == 0xfec0;
    let is_documentation = segments[..2] == [0x2001, 0xdb8];
    // 6to4 and Teredo tunnel to an IPv4 address this check never sees
    let is_tunnel = segments[0] == 0x2002 || segments[..2] == [0x2001, 0];

    !(is_ipv4_compatible
        || is_site_local
        || is_tunnel
        || is_local_nat64
        || is_unique_local
        || is_link_local
        || is_documentation
        || address.is_multicast())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(address: &str) -> Url {
        Url::parse(address).unwrap()
    }

    #[test]
    fn a_redirect_to_a_public_address_is_followed() {
        let previous = [url("https://example.com/feed")];

        assert_eq!(
            judge(&previous, &url("https://other.example.org/feed"), Site::Any),
            Verdict::Follow
        );
        assert_eq!(
            judge(&previous, &url("http://example.com/feed"), Site::Any),
            Verdict::Follow
        );
    }

    #[test]
    fn a_redirect_to_an_internal_address_is_refused() {
        let previous = [url("https://example.com/feed")];

        for next in [
            "http://127.0.0.1/admin",
            "http://169.254.169.254/latest",
            "http://[::1]/",
            "ftp://example.com/feed",
        ] {
            assert_eq!(judge(&previous, &url(next), Site::Any), Verdict::Refused, "{next}");
            assert_eq!(judge(&previous, &url(next), Site::Same), Verdict::Refused, "{next}");
        }
    }

    #[test]
    fn redirects_stop_after_the_limit() {
        let previous = vec![url("https://example.com/feed"); MAX_REDIRECTS + 1];
        let next = url("https://example.com/next");

        assert_eq!(judge(&previous[..MAX_REDIRECTS], &next, Site::Any), Verdict::Follow);
        assert_eq!(judge(&previous, &next, Site::Any), Verdict::TooMany);
        assert_eq!(judge(&previous, &next, Site::Same), Verdict::TooMany);
    }

    #[test]
    fn a_request_with_credentials_is_redirected_only_within_its_site() {
        let previous = [url("https://example.com/feed"), url("https://example.com/moved")];

        assert_eq!(
            judge(&previous, &url("https://example.com/final"), Site::Same),
            Verdict::Follow
        );
        assert_eq!(
            judge(&previous, &url("https://example.com:443/final"), Site::Same),
            Verdict::Follow
        );
        for next in [
            "https://other.example.org/feed",
            "https://feeds.example.com/feed",
            "http://example.com/feed",
            "https://example.com:8443/feed",
        ] {
            assert_eq!(judge(&previous, &url(next), Site::Same), Verdict::Refused, "{next}");
        }
        assert_eq!(
            judge(&[], &url("https://example.com/feed"), Site::Same),
            Verdict::Refused
        );
    }

    #[test]
    fn the_site_is_the_one_first_asked_for_not_the_last_hop() {
        let previous = [url("https://example.com/feed"), url("https://example.com/moved")];

        assert_eq!(
            judge(&previous[1..], &url("https://example.com/final"), Site::Same),
            Verdict::Follow
        );
        assert_eq!(
            judge(
                &[url("https://a.example.com/"), url("https://b.example.com/")],
                &url("https://b.example.com/x"),
                Site::Same
            ),
            Verdict::Refused
        );
    }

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
            "192.88.99.1",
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
            "fec0::1",
            "2002:7f00:1::1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2",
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

    #[test]
    fn a_refusal_is_recognized_under_other_errors() {
        let wrapped = std::io::Error::other(InternalAddress);
        let unrelated = std::io::Error::other("connection reset");

        assert!(is_refusal(&InternalAddress));
        assert!(is_refusal(&wrapped));
        assert!(!is_refusal(&unrelated));
    }

    #[tokio::test]
    async fn a_name_that_resolves_to_this_machine_is_refused() {
        let resolved = PublicResolver.resolve("localhost".parse().unwrap()).await;

        assert!(resolved.is_err_and(|error| is_refusal(error.as_ref())));
    }

    #[test]
    fn a_site_is_a_scheme_a_host_and_a_port() {
        let asked = Url::parse("https://example.com/feed.xml").unwrap();
        let same = |next: &str| is_same_site(&asked, &Url::parse(next).unwrap());

        assert!(same("https://example.com/moved.xml"));
        assert!(same("https://example.com:443/moved.xml"));
        assert!(!same("http://example.com/feed.xml"));
        assert!(!same("https://cdn.example.com/feed.xml"));
        assert!(!same("https://example.com:8443/feed.xml"));
        assert!(!same("https://example.org/feed.xml"));
    }

    #[test]
    fn a_redirect_elsewhere_is_recognized_under_other_errors() {
        let wrapped = std::io::Error::other(RedirectedElsewhere);

        assert!(is_redirect_elsewhere(&wrapped));
        assert!(!is_redirect_elsewhere(&InternalAddress));
        assert!(!is_refusal(&wrapped));
    }
}
