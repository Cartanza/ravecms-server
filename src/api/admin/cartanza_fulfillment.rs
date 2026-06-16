//! Admin API: Cartanza Fulfillment management.
//! 
//! Endpoints for managing POD providers, syncing products, and webhooks.

use axum::{
    routing::{get, post},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
    http::StatusCode,
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzafulfillment/providers", get(list_providers))
        .route("/cartanzafulfillment/sync/{provider}", post(sync_provider_products))
        .route("/cartanzafulfillment/register-webhooks/{provider}", post(register_provider_webhooks))
}

async fn list_providers(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let mut providers = Vec::new();
    for provider in state.fulfillment.all() {
        providers.push(json!({
            "id": provider.kind().as_str(),
            "name": provider.name(),
            "kind": provider.kind().as_str(),
        }));
    }
    Json(json!({ "providers": providers }))
}

async fn sync_provider_products(
    State(state): State<Arc<AppState>>,
    Path(provider_name): Path<String>,
) -> impl IntoResponse {
    let provider = match state.fulfillment.get(&provider_name) {
        Some(p) => p,
        None => return (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Provider not found"}] }))).into_response(),
    };

    tracing::info!("Starting manual product sync for provider: {}", provider_name);
    
    let mut synced_count = 0;
    let mut page = 1;
    let mut had_error = None;

    loop {
        match provider.list_products(page).await {
            Ok(products) => {
                if products.is_empty() {
                    break;
                }
                for pod_product in products {
                    if let Err(e) = crate::services::fulfillment::product_sync::sync_pod_product(
                        &state.db,
                        pod_product,
                        provider.kind()
                    ).await {
                        tracing::error!("Failed to sync product: {:?}", e);
                    } else {
                        synced_count += 1;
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
        if synced_count == 0 {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Provider error: {}", e)}] }))).into_response();
        } else {
            tracing::error!("Failed to list products from page {} onwards: {:?}", page, e);
        }
    }

    (StatusCode::OK, Json(json!({ "message": format!("Successfully synced {} products", synced_count) }))).into_response()
}

async fn register_provider_webhooks(
    State(state): State<Arc<AppState>>,
    Path(provider_name): Path<String>,
) -> impl IntoResponse {
    let provider = match state.fulfillment.get(&provider_name) {
        Some(p) => p,
        None => return (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Provider not found"}] }))).into_response(),
    };

    let base_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    
    match provider.register_webhooks(&base_url).await {
        Ok(secrets) => {
            Json(json!({ "message": "Webhooks registered successfully", "secrets": secrets })).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to register webhooks for provider {}: {:?}", provider_name, e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Webhook registration failed: {}", e)}] }))).into_response()
        }
    }
}
