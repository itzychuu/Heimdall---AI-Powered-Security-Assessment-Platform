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
                Ok(conn) => {
                    let mut data_dir = app.path().resource_dir().ok().map(|dir| dir.join("data"));
                    #[cfg(debug_assertions)]
                    if !data_dir.as_ref().is_some_and(|dir| dir.join("kev.json").is_file()) {
                        data_dir = Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data"));
                    }
                    match data_dir {
                        Some(dir) => {
                            data::feeds::seed_static_feeds(&conn, &dir);
                        }
                        None => {
                            eprintln!("Failed to resolve Heimdall resource directory.");
                        }
                    }
                }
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
