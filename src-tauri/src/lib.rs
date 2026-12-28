mod agent;
mod analysis;
mod commands;
mod data;
mod process;
mod scans;
mod tools;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            if let Err(error) = data::get_connection(app.handle()) {
                eprintln!("Failed to initialize Heimdall database: {}", error);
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
