use url::Url;

pub const GATEWAY: &str = include_str!("../../../gateway.txt");

pub fn allowed_remote(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str() == Some(GATEWAY)
        && matches!(url.port(), None | Some(9443..=9474))
}
#[cfg(any(target_env = "ohos", test))]
mod ohos;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ip_only() {
        for (s, ok) in [
            ("https://IP/", true),
            ("https://IP:9443/", true),
            ("https://IP:9475/", false),
            ("https://IP.invalid", false),
            ("http://IP", false),
            ("https://u@IP/", false),
        ] {
            assert_eq!(
                allowed_remote(&Url::parse(&s.replace("IP", GATEWAY)).unwrap()),
                ok
            );
        }
    }
}
