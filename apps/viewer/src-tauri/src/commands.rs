//! ewe Viewer's own Tauri commands (the shared ones are in ewe-app-core's `handler!`).

use ewe_viewer_core::files::{self, absolute};
use serde_json::Value;

pub use ewe_viewer_core::files::{FileStat, ImageInfo, RecentDoc};

use crate::comics;

/// Webview errors and warnings → stderr (`index.tsx` forwards them), so a headless run's
/// log says why a document did not open.
#[tauri::command]
pub fn debug_log(level: String, message: String) {
    eprintln!("ewe-viewer webview {level}: {message}");
}

// ── per-app data files ($XDG_DATA_HOME/ewe-viewer/<name>.json) ─────────────────

/// A JSON document kept under `$XDG_DATA_HOME/ewe-viewer/` (null when there is none).
#[tauri::command]
pub async fn store_read(name: String) -> Result<Option<Value>, String> {
    let file = files::data_file(&name)?;
    tauri::async_runtime::spawn_blocking(move || match std::fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).or(Ok(None)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Write the whole document atomically (temp file + rename, 0600).
#[tauri::command]
pub async fn store_write(name: String, value: Value) -> Result<(), String> {
    let file = files::data_file(&name)?;
    tauri::async_runtime::spawn_blocking(move || {
        files::write_private_atomic(
            &file,
            &serde_json::to_vec(&value).map_err(|e| e.to_string())?,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

// ── files ───────────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn file_stat(path: String) -> Result<FileStat, String> {
    Ok(files::stat(&absolute(&path)?))
}

/// The pictures in the file's folder, in natural order (for ←/→ stepping).
#[tauri::command]
pub async fn folder_images(path: String) -> Result<Vec<String>, String> {
    let file = absolute(&path)?;
    tauri::async_runtime::spawn_blocking(move || {
        files::folder_images(&file).map(|list| {
            list.into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn image_info(path: String) -> Result<ImageInfo, String> {
    let file = absolute(&path)?;
    tauri::async_runtime::spawn_blocking(move || files::image_info(&file))
        .await
        .map_err(|e| e.to_string())
}

/// Move a file to the Trash through GIO (so Files' Trash place and Undo see it).
#[tauri::command]
pub fn trash_file(path: String) -> Result<(), String> {
    let file = absolute(&path)?;
    files::trash(&file)
}

/// Open an http(s)/mailto URL with the default app (links in PDFs, Markdown, books).
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    files::open_external(&url)
}

/// Exactly what Nemo's "Set as Wallpaper" action runs: `ewe-conf` writes
/// `desktop.wallpapers.default` (the only writer of ewe.conf), then the Hyprland
/// wallpaper script redraws.
#[tauri::command]
pub async fn set_wallpaper(path: String) -> Result<(), String> {
    let file = absolute(&path)?;
    tauri::async_runtime::spawn_blocking(move || files::set_wallpaper(&file))
        .await
        .map_err(|e| e.to_string())?
}

/// Put a picture on the Wayland clipboard (`wl-copy` keeps serving it after we quit).
#[tauri::command]
pub async fn copy_image(path: String, mime: String) -> Result<(), String> {
    let file = absolute(&path)?;
    tauri::async_runtime::spawn_blocking(move || files::copy_image(&file, &mime))
        .await
        .map_err(|e| e.to_string())?
}

/// Write raw bytes (the body) to the path in the `path` header — "Save a copy" of a
/// filled form. Refuses relative paths.
#[tauri::command]
pub async fn save_bytes(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let path = request
        .headers()
        .get("path")
        .and_then(|v| v.to_str().ok())
        .ok_or("no path header")?;
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .map_err(|e| e.to_string())?
        .into_owned();
    let file = absolute(&path)?;
    let bytes = match request.body() {
        tauri::ipc::InvokeBody::Raw(b) => b.clone(),
        tauri::ipc::InvokeBody::Json(_) => return Err("expected bytes".into()),
    };
    tauri::async_runtime::spawn_blocking(move || files::save_bytes(&file, &bytes))
        .await
        .map_err(|e| e.to_string())?
}

// ── comics ──────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn comic_list(path: String) -> Result<comics::ComicListing, String> {
    let file = absolute(&path)?;
    tauri::async_runtime::spawn_blocking(move || comics::list(&file))
        .await
        .map_err(|e| e.to_string())?
}

/// One page's bytes (a raw IPC response, no base64).
#[tauri::command]
pub async fn comic_page(
    path: String,
    name: String,
    source: String,
) -> Result<tauri::ipc::Response, String> {
    let file = absolute(&path)?;
    let bytes = tauri::async_runtime::spawn_blocking(move || comics::page(&file, &name, &source))
        .await
        .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

// ── recent documents ────────────────────────────────────────────────────────────

/// Documents from `recently-used.xbel` that still exist and this app can show,
/// newest first, at most `limit`.
#[tauri::command]
pub async fn recent_documents(limit: Option<usize>) -> Result<Vec<RecentDoc>, String> {
    let limit = limit.unwrap_or(24).min(200);
    tauri::async_runtime::spawn_blocking(move || Ok(files::recent_documents(limit)))
        .await
        .map_err(|e| e.to_string())?
}
