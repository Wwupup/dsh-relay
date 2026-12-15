use std::{net::Ipv4Addr, sync::OnceLock};
use url::Url;

const FIXED: &str = include_str!("../../../gateway.txt");
static PIN: OnceLock<Ipv4Addr> = OnceLock::new();

// Universal builds accept only canonical public IPv4. Fixed builds remain
// usable for test networks. The pin is immutable until process exit.
fn public(ip: Ipv4Addr) -> bool {
    !matches!(
        ip.octets(),
        [0 | 10 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [172, 16..=31, ..]
            | [192, 168, ..]
            | [192, 0, 0 | 2, _]
            | [192, 88, 99, _]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

pub fn pin(ip: Ipv4Addr) -> bool {
    if !FIXED.is_empty() {
        return FIXED.parse() == Ok(ip);
    }
    public(ip) && *PIN.get_or_init(|| ip) == ip
}

pub fn allowed_remote(url: &Url) -> bool {
    let Some(url::Host::Ipv4(ip)) = url.host() else {
        return false;
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.port(), None | Some(9443..=9474))
        && (PIN.get() == Some(&ip) || url.host_str() == Some(FIXED))
}
#[cfg(any(target_env = "ohos", test))]
mod ohos;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ip_only() {
        let ip = if FIXED.is_empty() { "8.8.8.8" } else { FIXED };
        for special in [
            "0.0.0.0",
            "127.0.0.1",
            "169.254.169.254",
            "10.1.2.3",
            "100.64.1.1",
            "192.168.1.1",
            "192.0.2.111",
            "224.0.0.1",
        ] {
            assert!(!public(special.parse().unwrap()));
        }
        if FIXED.is_empty() {
            assert!(!allowed_remote(&Url::parse("https://8.8.8.8/").unwrap()));
        }
        assert!(pin(ip.parse().unwrap()));
        assert!(pin(ip.parse().unwrap()));
        let other = if ip == "1.1.1.1" {
            "1.0.0.1"
        } else {
            "1.1.1.1"
        };
        assert!(!pin(other.parse().unwrap()));
        assert!(!allowed_remote(
            &Url::parse(&format!("https://{other}/")).unwrap()
        ));
        for (s, ok) in [
            ("https://IP/", true),
            ("https://IP:9443/", true),
            ("https://IP:9474/", true),
            ("https://IP:9475/", false),
            ("https://IP.invalid", false),
            ("http://IP", false),
            ("https://u@IP/", false),
        ] {
            assert_eq!(
                allowed_remote(&Url::parse(&s.replace("IP", ip)).unwrap()),
                ok
            );
        }
    }
}
