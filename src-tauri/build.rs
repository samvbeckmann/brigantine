fn main() {
    let mut windows = tauri_build::WindowsAttributes::new();
    // Dev builds get a purple ring, to tell their windows from the installed app's.
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        windows = windows.window_icon_path("icons/dev/icon.ico");
    }
    println!("cargo:rerun-if-changed=icons/dev");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("failed to run the Tauri build script");
}
