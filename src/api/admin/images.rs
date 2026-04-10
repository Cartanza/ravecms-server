//! Admin API: Image upload.
//! 
//! Handles file uploads for theme images and media library.
//! 
//! # Endpoints
//! - `POST /images/upload` - Upload image file

use axum::{
    routing::{post},
    Router,
    response::{Json, IntoResponse},
    extract::{State, DefaultBodyLimit},
};
use axum_extra::extract::multipart::Multipart;
use image::GenericImageView;
use serde_json::json;
use crate::models::AppState;
use std::sync::Arc;

const DEFAULT_MAX_WIDTH: u32 = 2000;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/images/upload", post(upload_image))
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024))
}

async fn upload_image(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let mut images: Vec<serde_json::Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut purpose: Option<String> = None;
    let mut uploaded_files: Vec<(String, String, Option<String>, Vec<u8>)> = Vec::new();

    // 1. Collect all fields and find the purpose
    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("undefined_field").to_string();
        
        if name == "purpose" {
            purpose = field.text().await.ok();
            continue;
        }

        if name != "file" && name != "image" && name != "upload" {
            errors.push(format!("Ignored field with name '{}'", name));
            continue;
        }

        let filename = field.file_name().unwrap_or("upload.png").to_string();
        let content_type = field.content_type().map(|s| s.to_string());
        let data = match field.bytes().await {
            Ok(d) => d.to_vec(),
            Err(e) => {
                tracing::error!("Failed to read file data: {}", e);
                errors.push(format!("Failed to read file data: {}", e));
                continue;
            }
        };

        uploaded_files.push((name, filename, content_type, data));
    }

    // 2. Process each file with validation
    for (_name, filename, content_type, data) in uploaded_files {
        let mut extension = std::path::Path::new(&filename)
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();

        if extension.is_empty() {
            if let Some(ref ct) = content_type {
                if ct == "image/jpeg" { extension = "jpg".to_string(); }
                if ct == "image/png" { extension = "png".to_string(); }
                if ct == "image/gif" { extension = "gif".to_string(); }
                if ct == "image/webp" { extension = "webp".to_string(); }
                if ct == "image/svg+xml" { extension = "svg".to_string(); }
                if ct == "image/x-icon" || ct == "image/vnd.microsoft.icon" { extension = "ico".to_string(); }
            }
        }

        if !is_allowed_extension(&extension) {
            tracing::warn!("Invalid file extension: {}", extension);
            errors.push(format!("Invalid file extension: {}", extension));
            continue;
        }

        if let Some(ref ct) = content_type {
            if !is_allowed_mime_type(ct, &extension) {
                tracing::warn!("Invalid MIME type: {}", ct);
                errors.push(format!("Invalid MIME type: {}", ct));
                continue;
            }
        }

        // --- Icon Validation ---
        if purpose.as_deref() == Some("icon") {
            // Maximum Size: .ico files < 200kB; other < 20MB
            let max_size = if extension == "ico" { 200 * 1024 } else { 20 * 1024 * 1024 };
            if data.len() > max_size {
                let limit_desc = if extension == "ico" { "200kB" } else { "20MB" };
                errors.push(format!("Publication icon too large. Max size is {} for .{} files.", limit_desc, extension));
                continue;
            }

            // Squareness and Minimum Dimensions (60x60px)
            if let Ok(img) = image::load_from_memory(&data) {
                let (w, h) = img.dimensions();
                if w != h {
                    errors.push("Publication icon must be square.".to_string());
                    continue;
                }
                if w < 60 || h < 60 {
                    errors.push("Publication icon must be at least 60x60px.".to_string());
                    continue;
                }
            } else if extension != "svg" {
                // If it's not an SVG and failed to decode, it's an error
                errors.push("Failed to decode image for validation.".to_string());
                continue;
            }
        }

        let clean_filename = filename.replace("_o", "");
        
        let result = state.image_storage.save_with_processing(
            &clean_filename, 
            &data, 
            DEFAULT_MAX_WIDTH,
        ).await;

        match result {
            Ok(save_result) => {
                images.push(json!({
                    "url": save_result.url,
                    "original": save_result.original_url,
                    "title": clean_filename,
                    "description": null,
                    "caption": null,
                    "alt": null,
                    "width": null,
                    "height": null,
                    "type": content_type.unwrap_or_else(|| "image/jpeg".to_string()),
                    "size": data.len(),
                    "updated_at": chrono::Utc::now().to_rfc3339(),
                    "created_at": chrono::Utc::now().to_rfc3339(),
                }));
            }
            Err(e) => {
                tracing::error!("Failed to save image: {}", e);
                errors.push(format!("Storage error: {}", e));
            }
        }
    }

    if images.is_empty() && !errors.is_empty() {
        Json(json!({ "images": images, "errors": errors }))
    } else {
        Json(json!({ "images": images, "errors": errors }))
    }
}

fn is_allowed_extension(ext: &str) -> bool {
    matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg" | "gif" | "png" | "svg" | "svgz" | "ico" | "webp")
}

fn is_allowed_mime_type(mime: &str, extension: &str) -> bool {
    let allowed_mimes = match extension {
        "jpg" | "jpeg" => vec!["image/jpeg"],
        "png" => vec!["image/png"],
        "gif" => vec!["image/gif"],
        "webp" => vec!["image/webp"],
        "svg" | "svgz" => vec!["image/svg+xml"],
        "ico" => vec!["image/x-icon", "image/vnd.microsoft.icon"],
        _ => vec![],
    };
    
    allowed_mimes.contains(&mime)
}
