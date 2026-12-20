mod achievement_watch;
mod achievements;
mod artwork;
mod binary_vdf;
mod commands;
mod config;
mod desktop_entry;
mod desktop_file;
mod game;
mod journal_sessions;
mod kde_history;
mod launcher;
mod library_watch;
mod metadata;
mod milestones;
mod playtime;
mod process;
mod search_path;
mod session_watch;
mod sources;
mod state;
mod steam_cdn;
mod time;
mod tray;
mod unity_sessions;
mod vdf;
mod window_watch;

use config::ConfigStore;
use metadata::{MetadataStore, SteamLibraryCache};
use playtime::PlaytimeStore;
use state::AppState;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let paths = app.path();
            let cache_dir = paths.app_cache_dir()?;
            app.manage(AppState {
                home: paths.home_dir()?,
                config: Mutex::new(ConfigStore::new(
                    paths.app_config_dir()?.join("config.json"),
                )),
                games: Mutex::new(HashMap::new()),
                accents: Mutex::new(HashMap::new()),
                metadata: Mutex::new(MetadataStore::load(&cache_dir)),
                playtime: Mutex::new(PlaytimeStore::load(&paths.app_data_dir()?)),
                steam_library: SteamLibraryCache::new(&cache_dir),
                cache_dir: cache_dir.clone(),
                running: Mutex::new(HashMap::new()),
                journal: Mutex::new(Vec::new()),
                enriching: AtomicBool::new(false),
                webview_loaded: AtomicBool::new(false),
                applications_dir: paths.data_dir()?.join("applications"),
                taskbar_icons_dir: paths.app_data_dir()?.join("icons"),
                achievement_icons_dir: cache_dir.join("achievement-icons"),
            });
            tray::setup(app.handle())?;
            session_watch::start(app.handle().clone());
            library_watch::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::library::list_games,
            commands::library::launch_game,
            commands::library::set_game_hidden,
            commands::library::rename_game,
            commands::library::running_games,
            commands::library::stop_game,
            commands::library::uninstall_game,
            commands::achievements::achievement_overview,
            commands::manual::add_manual_game,
            commands::manual::remove_manual_game,
            commands::achievements::get_achievements,
            commands::settings::get_settings,
            commands::personal::get_collections,
            commands::activity::recent_sessions,
            commands::discover::discover_games,
            commands::discover::open_store_page,
            commands::personal::save_collections,
            commands::personal::add_playtime,
            commands::settings::save_settings,
            commands::settings::save_preferences,
            commands::settings::save_game_folders
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(tray::handle_run_event);
}
