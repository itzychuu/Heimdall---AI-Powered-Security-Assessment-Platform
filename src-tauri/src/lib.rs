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
            match data::get_threat_intel_connection(app.handle()) {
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

                    // Non-blocking background refresh for stale dynamic feeds (24h threshold).
                    let bg_app = app.handle().clone();
                    std::thread::spawn(move || {
                        let Ok(bg_conn) = data::get_threat_intel_connection(&bg_app) else {
                            return;
                        };
                        let now = data::nvd_sync::current_unix_secs();
                        let day = data::feeds::DAILY_REFRESH_SECS;

                        if data::feeds::is_source_stale(&bg_conn, data::feeds::SYNC_SOURCE_KEV, day, now) {
                            if let Err(e) = tauri::async_runtime::block_on(data::feeds::refresh_kev_live(&bg_conn)) {
                                eprintln!("bg_sync(kev): {}", e);
                            }
                        }
                        if data::feeds::is_source_stale(&bg_conn, data::epss_sync::SYNC_SOURCE_EPSS, day, now) {
                            if let Err(e) = tauri::async_runtime::block_on(data::epss_sync::full_sync(&bg_conn)) {
                                eprintln!("bg_sync(epss): {}", e);
                            }
                        }
                        if data::feeds::is_source_stale(&bg_conn, data::osv_sync::SYNC_SOURCE_OSV, day, now) {
                            if let Err(e) = tauri::async_runtime::block_on(data::osv_sync::full_sync(&bg_conn)) {
                                eprintln!("bg_sync(osv): {}", e);
                            }
                        }
                        if data::feeds::is_source_stale(&bg_conn, "nvd", day, now) {
                            if let Ok(settings) = commands::data::load_settings(&bg_app) {
                                if !settings.nvd_api_key.trim().is_empty() {
                                    if let Err(e) = tauri::async_runtime::block_on(
                                        data::nvd_sync::incremental_sync(settings.nvd_api_key.trim(), &bg_conn),
                                    ) {
                                        eprintln!("bg_sync(nvd): {}", e);
                                    }
                                }
                            }
                        }
                    });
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
            commands::agent::justify_static_candidate,
            commands::agent::run_assessment_loop,
            commands::agent::propose_verification_checks,
            commands::agent::run_verification_check,
            commands::analysis::analyze_project,
            commands::analysis::analyze_codebase,
            commands::analysis::analyze_git_repo,
            commands::data::get_settings,
            commands::data::save_settings,
            commands::data::sync_nvd_data,
            commands::data::get_sync_status,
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
