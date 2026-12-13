pub mod checks;
pub mod commands;
pub mod crawler;
pub mod error;
pub mod events;
pub mod models;
pub mod orchestrator;
pub mod report;
pub mod state;
pub mod utils;

use state::AppState;
use tauri::Manager;
use tracing_subscriber::EnvFilter;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            if let (Some(window), Some(icon)) = (
                app.get_webview_window("main"),
                app.default_window_icon(),
            ) {
                let _ = window.set_icon(icon.clone());
            }
            Ok(())
        })
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::ping_backend,
            commands::start_scan,
            commands::cancel_scan,
            commands::get_report,
            commands::export_report,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            eprintln!("error while running Alpha SEO application: {err}");
            std::process::exit(1);
        });
}
