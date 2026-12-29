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
            commands::scans::run_parallel_scan,
            commands::scans::get_scan,
            commands::scans::list_scans,
            commands::scans::delete_scan,
            commands::agent::agent_reason,
            commands::agent::agent_execute,
            commands::agent::save_generated_script,
            commands::agent::run_assessment_loop,
            commands::agent::propose_verification_checks,
            commands::agent::run_verification_check,
            commands::analysis::analyze_project,
            commands::analysis::analyze_codebase,
            commands::analysis::analyze_git_repo,
            commands::data::get_settings,
            commands::data::save_settings,
            commands::data::sync_nvd_data,
            commands::data::list_projects,
            commands::data::get_project,
            commands::data::save_project,
            commands::data::delete_project,
            commands::data::list_targets,
            commands::data::get_target,
            commands::data::save_target,
            commands::data::delete_target,
            commands::data::list_findings,
            commands::data::get_finding,
            commands::data::save_finding,
            commands::data::delete_finding,
            commands::data::analyze_scan_cves,
            commands::data::map_cve_details,
            commands::data::map_finding_intelligence,
            commands::data::search_cve_database,
            commands::data::get_dashboard_summary,
            commands::data::list_reports,
            commands::data::generate_report,
            commands::data::read_report_content,
            commands::data::open_report_file,
            commands::data::delete_report,
            commands::data::list_custom_tools,
            commands::data::save_custom_tool,
            commands::data::delete_custom_tool,
            commands::data::list_local_models,
            commands::data::test_llm_connection,
            commands::data::get_default_workspace_dir,
            commands::data::open_workspace_dir,
            commands::data::pick_workspace_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
