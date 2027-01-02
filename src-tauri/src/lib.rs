mod ap;
mod commands;
mod pack;
mod update;
mod ut;
mod webtracker;

use std::sync::Mutex;

use brigantine_ap::DataPackageCache;
use brigantine_core::{AppPaths, Profile, ProfileStore};
use tauri::Manager;

/// Process-wide state shared by all commands.
pub struct AppState {
    pub store: ProfileStore,
    pub profile: Mutex<Profile>,
    pub ap: ap::ApManager,
    pub packs: pack::PackManager,
    pub ut: ut::UtManager,
    pub web: std::sync::Arc<webtracker::WebTrackerCache>,
}

/// `--profile=NAME` or `--profile NAME` from the command line.
fn requested_profile() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(name) = arg.strip_prefix("--profile=") {
            return Some(name.to_owned());
        }
        if arg == "--profile" {
            return args.next();
        }
    }
    None
}

pub fn window_title(profile: &str) -> String {
    format!("Brigantine — {profile}")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = AppPaths::from_system().expect("no per-user config directory on this system");
    let store = ProfileStore::new(paths.profiles_dir());
    let profile = store
        .open_startup(requested_profile().as_deref())
        .unwrap_or_else(|e| panic!("could not open profile in {}: {e}", store.root().display()));
    let title = window_title(profile.name());
    let uuid = paths.client_uuid().unwrap_or_else(|e| {
        panic!(
            "could not create client id in {}: {e}",
            paths.config_root.display()
        )
    });
    let ap = ap::ApManager::new(DataPackageCache::new(paths.datapackage_dir()), uuid);
    let packs = pack::PackManager::new(paths.packs_dir());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::FoundUpdate::default())
        .manage(AppState {
            store,
            profile: Mutex::new(profile),
            ap,
            packs,
            ut: ut::UtManager::new(),
            web: Default::default(),
        })
        .register_asynchronous_uri_scheme_protocol("pack", pack::protocol)
        .setup(move |app| {
            ap::start_pump(app.handle().clone(), &app.state::<AppState>());
            pack::start_host(app.handle().clone(), &app.state::<AppState>());
            ut::start_worker(app.handle().clone(), &app.state::<AppState>());
            ap::auto_connect(app.handle().clone());
            // Made here, not from the config alone, so the right-click menu's
            // Paste can read the clipboard without a permission question.
            let config = app.config().app.windows.first().expect("tauri.conf.json has the main window");
            let window = tauri::WebviewWindowBuilder::from_config(app.handle(), config)?
                .title(&title)
                .enable_clipboard_access();
            // A purple ring, as build.rs gives the program file.
            #[cfg(debug_assertions)]
            let window = window.icon(tauri::include_image!("icons/dev/icon.png"))?;
            window.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_session,
            commands::save_settings,
            commands::load_layout,
            commands::save_layout,
            commands::reset_layout,
            commands::create_profile,
            commands::switch_profile,
            commands::delete_profile,
            ap::ap_snapshot,
            ap::ap_set_me,
            ap::ap_connect,
            ap::ap_disconnect,
            ap::ap_reconnect,
            ap::ap_set_server,
            ap::ap_remove,
            ap::ap_say,
            ap::ap_update_hint,
            ap::ap_observe,
            pack::pack_library,
            pack::pack_import,
            pack::pack_open,
            pack::pack_current,
            pack::pack_close,
            pack::pack_bind,
            pack::pack_log,
            pack::pack_set_logic,
            pack::pack_section_locations,
            pack::pack_explain,
            pack::pack_location_levels,
            webtracker::web_tracker,
            update::update_version,
            update::update_check,
            update::update_install,
            ut::ut_explain,
            ut::ut_opens,
            ut::ut_position,
            ut::ut_snapshot,
            ut::ut_install_bridge,
            ut::ut_start,
            ut::ut_stop,
            ut::ut_refresh,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
