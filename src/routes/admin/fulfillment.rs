use axum::{
    extract::{State, Path},
    response::IntoResponse,
    Json,
};
use axum_extra::extract::cookie::CookieJar;
use serde::Serialize;
use std::sync::Arc;
use crate::models::AppState;
use crate::services::fulfillment::product_sync::sync_pod_product;

#[derive(Debug, Serialize)]
pub struct SyncResult {
    pub success: bool,
    pub message: String,
    pub synced_count: usize,
}

pub async fn sync_all_products(
    State(state): State<Arc<AppState>>,
    _jar: CookieJar,
) -> impl IntoResponse {
    // 1. Verify admin session (simplified for now, usually handled by middleware)
    
    let mut total_synced = 0;
    let providers = state.fulfillment.all();

    for provider in providers {
        let mut page = 1;
        loop {
            match provider.list_products(page).await {
                Ok(products) => {
                    if products.is_empty() {
                        break;
                    }
                    for product in products {
                        if !product.visible {
                            continue;
                        }
                        if let Err(e) = sync_pod_product(&state.db, product, provider.kind()).await {
                            tracing::error!("Failed to sync product from {}: {:?}", provider.name(), e);
                        } else {
                            total_synced += 1;
                        }
                    }
                    page += 1;
                }
                Err(e) => {
                    tracing::error!("Failed to list products from {} page {}: {:?}", provider.name(), page, e);
                    break;
                }
            }
        }
    }

    Json(SyncResult {
        success: true,
        message: format!("Successfully synced {} products", total_synced),
        synced_count: total_synced,
    })
}

pub async fn sync_provider_products(
    State(state): State<Arc<AppState>>,
    Path(provider_name): Path<String>,
) -> impl IntoResponse {
    let provider = match state.fulfillment.get(&provider_name) {
        Some(p) => p,
        None => return (axum::http::StatusCode::NOT_FOUND, Json(SyncResult {
            success: false,
            message: "Provider not found".into(),
            synced_count: 0,
        })),
    };

    let mut total_synced = 0;
    let mut page = 1;
    let mut had_error = None;
    
    loop {
        match provider.list_products(page).await {
            Ok(products) => {
                if products.is_empty() {
                    break;
                }
                for product in products {
                    if !product.visible {
                        continue;
                    }
                    if let Err(e) = sync_pod_product(&state.db, product, provider.kind()).await {
                        tracing::error!("Failed to sync product from {}: {:?}", provider.name(), e);
                    } else {
                        total_synced += 1;
                    }
                }
                page += 1;
            }
            Err(e) => {
                had_error = Some(e);
                break;
            }
        }
    }

    if let Some(e) = had_error {
        if total_synced == 0 {
            return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(SyncResult {
                success: false,
                message: format!("Failed to list products: {:?}", e),
                synced_count: 0,
            }));
        } else {
            // Partial success: logged but returned successfully
            tracing::error!("Failed to list products from page {} onwards: {:?}", page, e);
        }
    }

    (axum::http::StatusCode::OK, Json(SyncResult {
        success: true,
        message: format!("Successfully synced {} products from {}", total_synced, provider.name()),
        synced_count: total_synced,
    }))
}

pub async fn register_provider_webhooks(
    State(state): State<Arc<AppState>>,
    Path(provider_name): Path<String>,
) -> impl IntoResponse {
    let provider = match state.fulfillment.get(&provider_name) {
        Some(p) => p,
        None => return (axum::http::StatusCode::NOT_FOUND, Json(SyncResult {
            success: false,
            message: "Provider not found".into(),
            synced_count: 0,
        })).into_response(),
    };

    // Determine base URL from environment or settings
    let mut base_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    
    // If site_url is localhost but GHOST_URL is set to something else, use GHOST_URL
    if base_url.contains("localhost") || base_url.contains("127.0.0.1") {
        if let Ok(env_url) = std::env::var("GHOST_URL") {
            if !env_url.contains("localhost") && !env_url.contains("127.0.0.1") {
                base_url = env_url;
            }
        }
    }

    base_url = base_url.trim_end_matches('/').to_string();
    let secret_key = format!("{}_webhook_secret", provider_name);
    let _ = sqlx::query(&format!(
        "DELETE FROM settings WHERE `key` = '{}'",
        secret_key
    ))
    .execute(&state.db)
    .await;
    // Reload settings cache so the webhook handler sees no secret
    let _ = state.settings.load_settings().await;
    tracing::info!("Cleared old {} — webhook handler will accept validation POST", secret_key);

    match provider.register_webhooks(&base_url).await {
        Ok(results) => {
            // Extract the secret from the results (format "topic: secret")
            if let Some(first_result) = results.first() {
                if let Some(secret) = first_result.split(": ").nth(1) {
                    let _ = sqlx::query(
                        &format!("INSERT INTO settings (`group`, `key`, value, type) VALUES ('{}', '{}', ?, 'string') ON DUPLICATE KEY UPDATE value = ?", provider_name, secret_key)
                    )
                    .bind(secret)
                    .bind(secret)
                    .execute(&state.db)
                    .await;
                    
                    // Reload settings cache
                    let _ = state.settings.load_settings().await;
                }
            }

            (axum::http::StatusCode::OK, Json(serde_json::json!({
                "success": true,
                "message": "Webhooks registration successful",
                "secret": results.first().and_then(|r| r.split(": ").nth(1)),
                "results": results
            }))).into_response()
        }
        Err(e) => {
            let err_str = format!("{:?}", e);
            if err_str.contains("9004") {
                // Webhook validation failed — usually because the URL is not publicly reachable.
                // The API token and shop ID were already saved. This is expected in local dev.
                tracing::warn!("Webhook registration failed with 9004 (URL not publicly reachable). Token and shop ID were saved.");
                return (axum::http::StatusCode::OK, Json(serde_json::json!({
                    "success": false,
                    "partial": true,
                    "message": "API token and shop saved. Webhook registration requires a publicly accessible HTTPS URL — please click Connect again after deploying to production."
                }))).into_response();
            }
            (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({
                "success": false,
                "message": format!("Failed to register webhooks: {}", err_str)
            }))).into_response()
        }
    }
}
pub async fn list_provider_accounts(
    State(state): State<Arc<AppState>>,
    Path(provider_name): Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let provider = match state.fulfillment.get(&provider_name) {
        Some(p) => p,
        None => return (axum::http::StatusCode::NOT_FOUND, Json(serde_json::json!({
            "success": false,
            "message": "Provider not found"
        }))).into_response(),
    };

    let token = payload.get("token").and_then(|v| v.as_str());
    
    let result = if let Some(t) = token {
        provider.list_accounts_with_token(t).await
    } else {
        provider.list_accounts().await
    };

    match result {
        Ok(accounts) => (axum::http::StatusCode::OK, Json(serde_json::json!({
            "success": true,
            "accounts": accounts
        }))).into_response(),
        Err(e) => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({
            "success": false,
            "message": format!("Failed to list accounts: {:?}", e)
        }))).into_response(),
    }
}

pub fn routes() -> axum::Router<Arc<AppState>> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/sync", get(sync_all_products))
        .route("/{provider}/sync", get(sync_provider_products))
        .route("/{provider}/register", post(register_provider_webhooks))
        .route("/{provider}/accounts", post(list_provider_accounts))
}
