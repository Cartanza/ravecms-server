//! Admin API: Theme management.
//! 
//! CRUD operations for Ghost themes:
//! - Browse installed themes
//! - Upload new theme (zip)
//! - Activate theme
//! - Read theme settings/file
//! - Delete theme
//! 
//! # Endpoints
//! - `GET /themes` - List installed themes
//! - `POST /themes` - Upload new theme
//! - `GET /themes/{name}` - Get theme details
//! - `PUT /themes/{name}/activate` - Activate theme
//! - `DELETE /themes/{name}` - Delete theme

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;
use axum::http::StatusCode;
use crate::services::themes::theme_storage::ThemeStorage;
use crate::services::themes::loader::ThemeLoader;
use crate::services::themes::activate::ThemeActivator;
use serde::{Deserialize};
use axum_extra::extract::Multipart;
use axum::http::header;

#[derive(Deserialize)]
struct WriteFileRequest {
    file: WriteFileData,
}

#[derive(Deserialize)]
struct WriteFileData {
    path: String,
    content: String,
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/themes", get(browse_themes))
        .route("/themes/upload", post(upload_theme))
        .route("/themes/images/upload", post(upload_theme_image))
        .route("/themes/structure", get(scan_directory))
        .route("/themes/files/{*path}", get(read_file))
        .route("/themes/files/", post(write_file))
        .route("/themes/{name}/activate", put(activate_theme))
        .route("/themes/{name}", delete(destroy_theme))
        .route("/themes/{name}/download", get(download_theme))
}

async fn browse_themes(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    
    let loader = ThemeLoader::new();
    match loader.list_themes(&active_theme).await {
        Ok(themes) => Json(json!({ "themes": themes })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn scan_directory(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    let storage = ThemeStorage::new();
    
    match storage.scan_directory(&active_theme).await {
        Ok(structure) => Json(json!(structure)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn read_file(
    State(state): State<Arc<AppState>>,
    Path(path): Path<String>,
) -> impl IntoResponse {
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    let storage = ThemeStorage::new();
    
    // Check if the path ends with an image extension to serve raw bytes
    let ext = path.split('.').last().unwrap_or("").to_lowercase();
    let image_extensions = ["png", "jpg", "jpeg", "gif", "svg", "webp", "ico"];
    if image_extensions.contains(&ext.as_str()) {
        match storage.read_raw_file(&active_theme, &path).await {
            Ok(bytes) => {
                let content_type = match ext.as_str() {
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "gif" => "image/gif",
                    "svg" => "image/svg+xml",
                    "webp" => "image/webp",
                    "ico" => "image/x-icon",
                    _ => "application/octet-stream",
                };
                return (
                    [
                        (header::CONTENT_TYPE, content_type),
                    ],
                    bytes,
                ).into_response();
            }
            Err(e) => return (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
        }
    }

    match storage.read_file(&active_theme, &path).await {
        Ok(content_str) => {
            let size_val: u64 = content_str.len() as u64;
            let json_resp = json!({
                "content": content_str,
                "path": path,
                "size": size_val,
                "modified": chrono::Utc::now().to_rfc3339()
            });
            Json(json_resp).into_response()
        },
        Err(e) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn write_file(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<WriteFileRequest>,
) -> impl IntoResponse {
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    let storage = ThemeStorage::new();
    
    let content_to_write: String = payload.file.content;
    let path_to_write: String = payload.file.path;
    
    match storage.write_file(&active_theme, &path_to_write, &content_to_write).await {
        Ok(_) => {
            // Re-register templates if a .hbs file or config was changed
            if path_to_write.ends_with(".hbs") || path_to_write == "package.json" || path_to_write == "config.json" {
                if let Err(e) = crate::reload_theme_at(state.clone(), &active_theme).await {
                    eprintln!("Failed to reload theme after write: {}", e);
                }
            }

            let size_val: u64 = content_to_write.len() as u64;
            let json_resp = json!({
                "content": content_to_write,
                "path": path_to_write,
                "size": size_val,
                "modified": chrono::Utc::now().to_rfc3339()
            });
            Json(json_resp).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn upload_theme(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let mut zip_data = Vec::new();
    let mut filename = String::new();

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            filename = field.file_name().unwrap_or("theme.zip").to_string();
            zip_data = field.bytes().await.unwrap_or_default().to_vec();
        }
    }

    if zip_data.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No file uploaded"}] }))).into_response();
    }

    let storage = ThemeStorage::new();
    match storage.extract(zip_data, &filename).await {
        Ok(theme_name) => {
            let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
            let loader = ThemeLoader::new();
            let theme_info = loader.get_theme(&theme_name, &active_theme).await.unwrap_or(None);
            Json(json!({ "themes": [theme_info] })).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn activate_theme(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    let activator = ThemeActivator::new(state.db.clone());
    
    match activator.activate(&name).await {
        Ok(_) => {
            tracing::info!("Theme activated: {}, re-registering templates", name);
            
            if let Err(e) = crate::reload_theme_at(state.clone(), &name).await {
                eprintln!("Failed to reload theme: {}", e);
            }

            let loader = ThemeLoader::new();
            let theme_info_res = loader.get_theme(&name, &name).await;
            let theme_info: Option<crate::services::themes::loader::ThemeInfo> = theme_info_res.unwrap_or(None);
            Json(json!({ "themes": [theme_info] })).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn destroy_theme(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    if name.to_lowercase() == "source" {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Cannot delete the default theme 'Source'"}] }))).into_response();
    }
    
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    if name == active_theme {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Cannot delete the active theme"}] }))).into_response();
    }

    let storage = ThemeStorage::new();
    match storage.destroy(&name).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn download_theme(Path(name): Path<String>) -> impl IntoResponse {
    if name.is_empty()
        || name.len() > 100
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Invalid theme name"}] }))).into_response();
    }
    let storage = ThemeStorage::new();
    match storage.zip(&name).await {
        Ok(zip_bytes) => {
            let filename = format!("{}.zip", name);
            let cd = format!("attachment; filename=\"{}\"", filename);
            (
                [
                    (header::CONTENT_TYPE, "application/zip"),
                    (header::CONTENT_DISPOSITION, cd.as_str()),
                ],
                zip_bytes,
            ).into_response()
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
    }
}

async fn upload_theme_image(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let mut target_dir = String::new();
    let mut file_name = String::new();
    let mut file_data = Vec::new();

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("").to_string();
        if name == "directory" {
            target_dir = field.text().await.unwrap_or_default();
        } else if name == "file" {
            file_name = field.file_name().unwrap_or("").to_string();
            file_data = field.bytes().await.unwrap_or_default().to_vec();
        }
    }

    if file_data.is_empty() || file_name.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No file uploaded"}] }))).into_response();
    }

    // Security check: prevent path traversal in target_dir
    let target_rel = std::path::Path::new(&target_dir);
    if target_dir.contains('\0')
        || target_rel.is_absolute()
        || target_rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Invalid directory path"}] }))).into_response();
    }

    // Extract safe basename and enforce allowed raster image extensions (prevent traversal & stored XSS)
    let safe_file_name = match std::path::Path::new(&file_name).file_name().and_then(|s| s.to_str()) {
        Some(n) if !n.is_empty() && !n.contains("..") && !n.contains('/') && !n.contains('\\') && !n.contains('\0') => {
            n.to_string()
        }
        _ => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Invalid file name"}] }))).into_response();
        }
    };

    let ext = std::path::Path::new(&safe_file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp" | "ico" | "avif") {
        return (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(json!({ "errors": [{"message": "Unsupported image file extension"}] })),
        )
            .into_response();
    }

    if target_dir == "content/images" {
        // Save using standard image storage (with resizing and YYYY/MM path layout)
        match state.image_storage.save_with_processing(&safe_file_name, &file_data, 2000).await {
            Ok(save_result) => {
                Json(json!({
                    "url": save_result.url,
                    "path": format!("content/images/{}", save_result.relative_path),
                })).into_response()
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("{}", e)}] }))).into_response(),
        }
    } else if target_dir.starts_with("content/images/") {
        // Directly upload to target_dir after verifying canonical containment inside content/images
        let images_root = std::path::PathBuf::from("./content/images");
        if let Err(e) = tokio::fs::create_dir_all(&images_root).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to prepare images root: {}", e)}] }))).into_response();
        }
        let disk_path = std::path::PathBuf::from(".").join(target_rel);
        if let Err(e) = tokio::fs::create_dir_all(&disk_path).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to create directories: {}", e)}] }))).into_response();
        }
        let canon_root = match std::fs::canonicalize(&images_root) {
            Ok(p) => p,
            Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Storage path error"}] }))).into_response(),
        };
        let canon_dir = match std::fs::canonicalize(&disk_path) {
            Ok(p) => p,
            Err(_) => return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Invalid directory path"}] }))).into_response(),
        };
        if !canon_dir.starts_with(&canon_root) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Directory escapes content/images"}] }))).into_response();
        }

        let file_path = canon_dir.join(&safe_file_name);
        if let Err(e) = tokio::fs::write(&file_path, &file_data).await {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Failed to write file: {}", e)}] }))).into_response();
        }

        let url = format!("{}/{}/{}", state.image_storage.get_site_url(), target_dir.trim_end_matches('/'), safe_file_name);
        Json(json!({
            "url": url,
            "path": format!("{}/{}", target_dir.trim_end_matches('/'), safe_file_name),
        })).into_response()
    } else {
        (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Uploads only supported inside content/images"}] }))).into_response()
    }
}
