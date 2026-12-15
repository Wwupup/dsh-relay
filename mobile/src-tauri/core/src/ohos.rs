//! Private ABI for the ArkTS client. No Web/JS bridge or credentials.
use super::{allowed_remote, Url};

fn classify(raw: &str) -> u8 {
    // Reject ambiguous spellings before normalizing with the shared URL parser.
    if matches!(
        raw,
        "https://tauri.localhost/" | "https://tauri.localhost/index.html"
    ) {
        return 1;
    }
    if raw.contains(['\\', '\0', '\r', '\n', '\t']) || !raw.starts_with("https://") {
        return 0;
    }
    let Ok(url) = Url::parse(raw) else { return 0 };
    if !allowed_remote(&url) {
        return 0;
    }
    2
}

#[cfg(target_env = "ohos")]
#[no_mangle]
unsafe extern "C" fn relay_classify(data: *const u8, len: usize) -> u8 {
    // N-API owns the validated, bounded buffer for this synchronous call only.
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    std::str::from_utf8(bytes).map(classify).unwrap_or(0)
}

#[cfg(target_env = "ohos")]
#[no_mangle]
unsafe extern "C" fn relay_pin(data: *const u8, len: usize) -> u8 {
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|ip| ip.parse().ok())
        .is_some_and(super::pin) as u8
}

#[test]
fn origins() {
    assert_eq!(classify("https://tauri.localhost/"), 1);
    assert_eq!(classify("https://tauri.localhost.invalid/"), 0);
}
