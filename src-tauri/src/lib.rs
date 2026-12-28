mod agent;
mod analysis;
mod commands;
mod data;
mod process;
mod scans;
mod tools;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            match data::get_connection(app.handle()) {
                Ok(conn) => match app.path().resource_dir() {
                    Ok(resource_dir) => {
                        let data_dir = resource_dir.join("data");
                        data::feeds::seed_static_feeds(&conn, &data_dir);
                    }
                    Err(error) => {
                        eprintln!("Failed to resolve Heimdall resource directory: {}", error);
                    }
                },
                Err(error) => {
                    eprintln!("Failed to initialize Heimdall database: {}", error);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::tools::detect_tools,
            commands::tools::install_tool,
            commands::tools::discover_tool,
            commands::tools::run_security_tool,
            commands::scans::start_scan,
            commands::scans::get_scan,
            commands::scans::list_scans,
            commands::agent::agent_reason,
            commands::agent::agent_execute,
            commands::agent::run_assessment_loop,
            commands::analysis::analyze_project,
            commands::data::get_settings,
            commands::data::save_settings,
            commands::data::sync_nvd_data
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
