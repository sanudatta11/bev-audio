#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tauri::command]
async fn execute(
    args: Vec<String>,
    progress: tauri::ipc::Channel<(usize, usize)>,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        be6_cli::desktop(args, |done, total| {
            let _ = progress.send((done, total));
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn browse(kind: String) -> Option<String> {
    let dialog = rfd::FileDialog::new();
    match kind.as_str() {
        "folder" => dialog.pick_folder(),
        "file" => dialog
            .add_filter("Playlists and manifests", &["json", "m3u", "m3u8"])
            .pick_file(),
        "save" => dialog.set_file_name("playlist.json").save_file(),
        _ => None,
    }
    .map(|path| path.to_string_lossy().into_owned())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![execute, browse])
        .run(tauri::generate_context!())
        .expect("error while running BE 6 USB Music desktop app");
}
