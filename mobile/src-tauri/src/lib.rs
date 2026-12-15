use relay_mobile_core::allowed_remote;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let navigation = tauri::plugin::Builder::<tauri::Wry>::new("relay-navigation")
        .on_navigation(|_, url| {
            matches!(
                url.as_str(),
                "https://tauri.localhost/" | "https://tauri.localhost/index.html"
            ) || allowed_remote(url)
        })
        .build();
    tauri::Builder::default()
        .plugin(navigation)
        .run(tauri::generate_context!())
        .expect("DSH Relay failed to start");
}
