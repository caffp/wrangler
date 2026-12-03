pub mod commands;
pub mod db;
pub mod error;
pub mod models;
pub mod providers;
pub mod wow;

use std::path::PathBuf;

use db::Database;
use providers::Aggregator;

pub struct AppState {
    pub db: Database,
    pub aggregator: Aggregator,
    pub data_dir: String,
}

fn resolve_data_dir() -> PathBuf {
    dirs::data_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Wrangler")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let data_dir = resolve_data_dir();
    let db_path = data_dir.join("wrangler.db");
    let db = Database::open(&db_path).expect("failed to initialize Wrangler SQLite database");

    let state = AppState {
        db,
        aggregator: Aggregator::new(),
        data_dir: data_dir.to_string_lossy().to_string(),
    };

    // NOTE: Wrangler intentionally starts NO background timers and makes ZERO
    // automatic network requests on launch. All update checks are user-initiated.
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::list_installations,
            commands::detect_installations,
            commands::add_installation,
            commands::remove_installation,
            commands::set_download_target_path,
            commands::set_active_target,
            commands::list_addons,
            commands::scan_installation,
            commands::update_addon_flags,
            commands::uninstall_addon,
            commands::get_addon_folder_path,
            commands::check_updates,
            commands::search_addons,
            commands::install_addon,
            commands::install_from_url,
            commands::update_addon,
            commands::update_all_addons,
            commands::list_notes,
            commands::save_note,
            commands::delete_note,
            commands::get_settings,
            commands::save_settings,
            commands::get_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Wrangler");
}
