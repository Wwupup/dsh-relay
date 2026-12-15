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

// Called only by the local dashboard's Android WebMessageListener. No JNI
// objects or strings cross the boundary, just the four network-order octets.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_tech_wwupup_dshrelay_DeviceKey_pinGateway(
    _env: *mut std::ffi::c_void,
    _this: *mut std::ffi::c_void,
    address: i32,
) -> u8 {
    relay_mobile_core::pin((address as u32).into()) as u8
}
