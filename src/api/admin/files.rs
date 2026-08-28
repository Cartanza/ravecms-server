//! Admin API: File upload for digital products.
//! 
//! Handles secure file uploads for digital products.
//! 
//! # Endpoints
//! - `POST /files/upload` - Upload any digital file

use axum::{
    routing::post,
    Router,
    response::{Json, IntoResponse},
    extract::{State, DefaultBodyLimit},
    http::StatusCode,
};
use axum_extra::extract::multipart::Multipart;
use serde_json::json;
use crate::models::AppState;
use std::sync::Arc;
use std::path::PathBuf;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/files/upload", post(upload_file))
        .layer(DefaultBodyLimit::max(100 * 1024 * 1024)) // Support up to 100MB
}

async fn upload_file(
    State(_state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let mut files_info = Vec::new();
    let mut errors = Vec::new();
    let mut uploaded_fields = Vec::new();

    // 1. Collect fields
    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("undefined_field").to_string();

        if name != "file" && name != "upload" {
            errors.push(format!("Ignored field with name '{}'", name));
            continue;
        }

        let filename = field.file_name().unwrap_or("upload.bin").to_string();
        let content_type = field.content_type().map(|s| s.to_string());
        let data = match field.bytes().await {
            Ok(d) => d.to_vec(),
            Err(e) => {
                tracing::error!("Failed to read file bytes: {}", e);
                errors.push(format!("Failed to read file bytes: {}", e));
                continue;
            }
        };

        uploaded_fields.push((filename, content_type, data));
    }

    // 2. Process and save
    let files_dir = PathBuf::from("content").join("files");
    if let Err(e) = tokio::fs::create_dir_all(&files_dir).await {
        tracing::error!("Failed to create content/files directory: {}", e);
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "errors": [format!("Failed to create storage directory: {}", e)] }))
        ).into_response();
    }

    for (filename, content_type, data) in uploaded_fields {
        let clean_filename = filename.chars()
            .filter(|c| c.is_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
            .collect::<String>();
        
        let unique_filename = format!("{}-{}", uuid::Uuid::new_v4(), clean_filename);
        let file_path = files_dir.join(&unique_filename);

        if let Err(e) = tokio::fs::write(&file_path, &data).await {
            tracing::error!("Failed to write file to disk: {}", e);
            errors.push(format!("Failed to write file '{}' to disk: {}", filename, e));
            continue;
        }

        // Return path relative to content
        let relative_path = format!("content/files/{}", unique_filename);

        files_info.push(json!({
            "url": relative_path,
            "title": filename,
            "type": content_type.unwrap_or_else(|| "application/octet-stream".to_string()),
            "size": data.len(),
        }));
    }

    Json(json!({ "files": files_info, "errors": errors })).into_response()
}
