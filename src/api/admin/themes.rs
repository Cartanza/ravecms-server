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
