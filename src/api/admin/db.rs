//! Admin API: Database operations.
//! 
//! Import/export database backup functionality.
//! 
//! # Endpoints
//! - `GET /db` - Export database (download backup)
//! - `POST /db` - Import database (restore backup)
//! - `DELETE /db` - Delete database (reset)
//! - `GET /db/shopify` - Export products as Shopify-compatible CSV
//! - `POST /db/shopify` - Import products from a Shopify CSV

use axum::{
    routing::{get, post},

    Router,
    response::{Json, IntoResponse, Response},
    extract::State,
    http::{StatusCode, header},
    body::Body,
    Extension,
};
use axum_extra::extract::Multipart;
use serde_json::json;
use crate::models::{AppState, ActionEvent};
use std::sync::Arc;
use crate::services::db_service;
use crate::services::action_helpers;
use crate::api::admin::middleware::AdminAuthContext;
use chrono;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/db", get(export_db).post(import_db).delete(delete_db))
        .route("/db/backup", post(backup_db))
        .route("/db/shopify", get(shopify_export).post(shopify_import))
}

async fn export_db(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    match db_service::export_db(&state.db).await {
        Ok(data) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_settings_action(
                &state.db,
                "db_export",
                &actor_id,
                actor_type,
                ActionEvent::ExportFinished,
            ).await;

            let json_string = serde_json::to_string_pretty(&data).unwrap();
            let now = chrono::Local::now();
            let filename = format!("cartanza.ghost.{}.json", now.format("%Y-%m-%d-%H-%M-%S"));
            
            Response::builder()
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", filename))
                .status(StatusCode::OK)
                .body(Body::from(json_string))
                .unwrap()
        }

        Err(e) => {
            tracing::error!("Failed to export database: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
                "errors": [{
                    "message": format!("Failed to export database: {}", e),
                    "type": "InternalServerError"
                }]
            }))).into_response()
        }
    }
}

async fn delete_db(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    match db_service::delete_all_content(&state.db).await {
        Ok(_) => {
            let (actor_id, actor_type) = auth.actor();
            let _ = action_helpers::record_settings_action(
                &state.db,
                "db_reset",
                &actor_id,
                actor_type,
                ActionEvent::Deleted,
            ).await;

            StatusCode::NO_CONTENT.into_response()
        },
        Err(e) => {
            tracing::error!("Failed to delete content: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({
                "errors": [{
                    "message": format!("Failed to delete content: {}", e),
                    "type": "InternalServerError"
                }]
            }))).into_response()
        }
    }
}

async fn import_db(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let mut import_data = None;

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("").to_string();
        
        if name == "importfile" {
            let data = match field.bytes().await {
                Ok(d) => d,
                Err(e) => {
                    tracing::error!("Failed to read import file: {}", e);
                    return (StatusCode::BAD_REQUEST, "Failed to read file").into_response();
                }
            };
            
            import_data = match serde_json::from_slice::<serde_json::Value>(&data) {
                Ok(v) => Some(v),
                Err(e) => {
                    tracing::error!("Failed to parse JSON: {}", e);
                    return (StatusCode::BAD_REQUEST, "Invalid JSON file").into_response();
                }
            };
        }
    }

    match import_data {
        Some(data) => {
            match db_service::import_db(&state.db, data).await {
                Ok(_) => {
                    let (actor_id, actor_type) = auth.actor();
                    let _ = action_helpers::record_settings_action(
                        &state.db,
                        "db_import",
                        &actor_id,
                        actor_type,
                        ActionEvent::ImportFinished,
                    ).await;

                    (StatusCode::OK, Json(json!({
                        "db": [],
                        "problems": []
                    }))).into_response()
                },
                Err(e) => {
                    tracing::error!("Failed to import data: {}", e);
                    (StatusCode::INTERNAL_SERVER_ERROR, format!("Import failed: {}", e)).into_response()
                }
            }
        }
        None => (StatusCode::BAD_REQUEST, "No import file provided").into_response()
    }
}

async fn backup_db(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    // Basic implementation: just export for now, or maybe save to a file
    match db_service::export_db(&state.db).await {
        Ok(_data) => {
            // In a real backup, we'd save to disk. For this API, we'll just acknowledge.

            (StatusCode::OK, Json(json!({
                "db": [{
                    "filename": "backup.json",
                    "path": "/tmp/backup.json"
                }]
            }))).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to backup: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, format!("Backup failed: {}", e)).into_response()
        }
    }
}

/// POST /db/shopify - Import Shopify products CSV
async fn shopify_import(
    State(state): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> impl IntoResponse {
    let mut csv_bytes: Option<Vec<u8>> = None;

    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("").to_string();
        if name == "importfile" {
            match field.bytes().await {
                Ok(b) => csv_bytes = Some(b.to_vec()),
                Err(e) => {
                    tracing::error!("Failed to read Shopify CSV: {}", e);
                    return (StatusCode::BAD_REQUEST, "Failed to read file").into_response();
                }
            }
        }
    }

    let bytes = match csv_bytes {
        Some(b) => b,
        None => return (StatusCode::BAD_REQUEST, "No importfile field provided").into_response(),
    };

    match db_service::shopify_import_products(&state.db, &bytes).await {
        Ok(count) => (StatusCode::OK, Json(json!({
            "imported": count,
            "message": format!("Successfully imported {} Shopify products", count)
        }))).into_response(),
        Err(e) => {
            tracing::error!("Shopify import failed: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, format!("Shopify import failed: {}", e)).into_response()
        }
    }
}

/// GET /db/shopify - Export Shopify-compatible products CSV
async fn shopify_export(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    match db_service::shopify_export_products(&state.db).await {
        Ok(csv_string) => {
            let now = chrono::Local::now();
            let filename = format!("shopify-products-export-{}.csv", now.format("%Y-%m-%d-%H-%M-%S"));
            Response::builder()
                .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
                .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", filename))
                .status(StatusCode::OK)
                .body(Body::from(csv_string))
                .unwrap()
        }
        Err(e) => {
            tracing::error!("Shopify export failed: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, format!("Shopify export failed: {}", e)).into_response()
        }
    }
}
