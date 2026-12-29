pub mod cve_mapper;
pub mod feeds;
pub mod nvd_sync;
pub mod reports;
pub mod store;
pub mod workspace;

use std::fs;
use std::path::PathBuf;

use rusqlite::Connection;
use tauri::{AppHandle, Manager};

const DB_FILE: &str = "heimdall.db";

pub fn db_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let app_data_dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|error| {
            format!(
                "Failed to resolve Heimdall application data directory: {}",
                error
            )
        })?;

    fs::create_dir_all(&app_data_dir).map_err(|error| {
        format!(
            "Failed to create Heimdall application data directory: {}",
            error
        )
    })?;

    Ok(app_data_dir.join(DB_FILE))
}

pub fn get_connection(app_handle: &AppHandle) -> Result<Connection, String> {
    let path = db_path(app_handle)?;
    let conn = Connection::open(&path).map_err(|error| {
        format!(
            "Failed to open Heimdall database '{}': {}",
            path.display(),
            error
        )
    })?;

    store::init_schema(&conn)?;

    Ok(conn)
}
