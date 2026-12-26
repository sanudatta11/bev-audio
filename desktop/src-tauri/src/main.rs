#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use be6_core::drive::platform_backend;
use be6_core::inspect::detect_tools as core_detect_tools;
use be6_core::models::{DriveInfo, ToolStatus};

#[tauri::command]
fn detect_tools() -> ToolStatus {
    core_detect_tools()
}

#[tauri::command]
fn list_drives() -> Result<Vec<DriveInfo>, String> {
    platform_backend().list_drives().map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![detect_tools, list_drives])
        .run(tauri::generate_context!())
        .expect("error while running BE 6 USB Music desktop app");
}
