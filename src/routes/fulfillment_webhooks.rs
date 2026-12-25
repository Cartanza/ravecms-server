use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use serde_json::Value;
use std::sync::Arc;
use crate::models::AppState;
use anyhow::{Result, anyhow};
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub async fn printful_webhook(
    method: axum::http::Method,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if method == axum::http::Method::GET {
        return (StatusCode::OK, "Printful Webhook Endpoint Active").into_response();
    }
    tracing::info!("Received Printful webhook request. Headers: {:?}, Body: {:?}", headers, String::from_utf8_lossy(&body));
    
    let signature = headers
        .get("x-printful-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let webhook_secret = state.settings.get_string("printful_webhook_secret").await.ok().flatten()
        .unwrap_or_else(|| std::env::var("PRINTFUL_WEBHOOK_SECRET").unwrap_or_default());
    
    // Printful validation: if secret is not set, we accept anything (usually for registration)
    if webhook_secret.is_empty() {
        tracing::info!("Printful webhook received but no secret configured yet — returning 200 for initial validation.");
        return StatusCode::OK.into_response();
    }

    if !verify_printful_signature(&body, signature, &webhook_secret) {
        tracing::warn!("Invalid Printful webhook signature: {}", signature);
        return (StatusCode::UNAUTHORIZED, "Invalid signature").into_response();
    }

    let payload: Value = match serde_json::from_slice(&body) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("Failed to parse Printful webhook payload: {:?}", e);
            return (StatusCode::BAD_REQUEST, "Invalid JSON").into_response();
        }
    };

    let event_type = payload.get("type").and_then(|t| t.as_str()).unwrap_or("");
    tracing::info!("Received Printful webhook: {}", event_type);

    match handle_printful_event(&state, &payload).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => {
            tracing::error!("Error handling Printful event {}: {:?}", event_type, e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn verify_printful_signature(payload: &[u8], signature: &str, secret: &str) -> bool {
    type HmacSha256 = Hmac<Sha256>;
    if secret.is_empty() || signature.is_empty() {
        return false;
    }
    let Ok(sig_bytes) = data_encoding::HEXLOWER_PERMISSIVE.decode(signature.as_bytes()) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(payload);
    mac.verify_slice(&sig_bytes).is_ok()
}

async fn handle_printful_event(state: &AppState, payload: &Value) -> Result<()> {
    let event_type = payload.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let data = payload.get("data").ok_or_else(|| anyhow!("Missing data field"))?;

    match event_type {
        "package_shipped" => {
            let order_data = data.get("order").ok_or_else(|| anyhow!("Missing order field in package_shipped"))?;
            let external_id = order_data.get("external_id").and_then(|id| id.as_str()).unwrap_or("");
            let provider_order_id = order_data.get("id").and_then(|id| id.as_i64()).map(|id| id.to_string()).unwrap_or_default();
            if external_id.is_empty() && provider_order_id.is_empty() {
                tracing::warn!("Printful package_shipped missing both external_id and order id; ignoring");
                return Ok(());
            }
            
            let shipment = data.get("shipment").ok_or_else(|| anyhow!("Missing shipment field"))?;
            let tracking_number = shipment.get("tracking_number").and_then(|n| n.as_str()).unwrap_or("");
            let carrier = shipment.get("carrier").and_then(|c| c.as_str()).unwrap_or("");
            
            tracing::info!("Printful order {} shipment created: tracking={}, carrier={}", external_id, tracking_number, carrier);

            sqlx::query!(
                "UPDATE cartanza_orders SET pod_status = 'shipped', fulfillment_status = 'fulfilled', updated_at = NOW() WHERE id = ? OR pod_external_order_id = ?",
                external_id, provider_order_id
            )
            .execute(&state.db)
            .await?;

            sqlx::query!(
                "UPDATE cartanza_order_items SET pod_line_item_status = 'shipped', pod_tracking_number = ?, pod_tracking_carrier = ? WHERE orders_id = ? OR orders_id = (SELECT id FROM cartanza_orders WHERE pod_external_order_id = ?)",
                tracking_number, carrier, external_id, provider_order_id
            )
            .execute(&state.db)
            .await?;

            let _ = crate::services::fulfillment::email_service::send_order_shipped_email(
                state,
                if !external_id.is_empty() { external_id } else { &provider_order_id },
                tracking_number,
                carrier
            ).await;
        },
        "order_canceled" | "order_failed" => {
            let order_data = data.get("order").ok_or_else(|| anyhow!("Missing order field"))?;
            let external_id = order_data.get("external_id").and_then(|id| id.as_str()).unwrap_or("");
            let provider_order_id = order_data.get("id").and_then(|id| id.as_i64()).map(|id| id.to_string()).unwrap_or_default();
            if external_id.is_empty() && provider_order_id.is_empty() {
                tracing::warn!("Printful {} missing both external_id and order id; ignoring", event_type);
                return Ok(());
            }
            
            tracing::warn!("Printful order {} {}: notifying staff", external_id, event_type);
            
            sqlx::query!(
                "UPDATE cartanza_orders SET pod_status = 'canceled', updated_at = NOW() WHERE id = ? OR pod_external_order_id = ?",
                external_id, provider_order_id
            )
            .execute(&state.db)
            .await?;

            crate::services::staff_notifications::notify_fulfillment_error(
                state,
                external_id,
                &format!("Printful order {} {}. Please check Printful dashboard.", provider_order_id, event_type)
            ).await;
        },
        _ => {
            tracing::debug!("Unhandled Printful event: {}", event_type);
        }
    }

    Ok(())
}

pub async fn printify_webhook(
    method: axum::http::Method,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if method == axum::http::Method::GET {
        return (StatusCode::OK, "Printify Webhook Endpoint Active").into_response();
    }
    tracing::info!("Received Printify webhook request. Headers: {:?}, Body: {:?}", headers, String::from_utf8_lossy(&body));
    let signature = headers
        .get("x-printify-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let webhook_secret = state.settings.get_string("printify_webhook_secret").await.ok().flatten()
        .unwrap_or_else(|| std::env::var("PRINTIFY_WEBHOOK_SECRET").unwrap_or_default());
    
    if webhook_secret.is_empty() {
        // No secret configured yet — this is likely Printify's initial validation POST
        // during webhook registration. Return 200 so the registration can complete.
        tracing::info!("Printify webhook received but no secret configured yet — returning 200 for initial validation. Body: {}", String::from_utf8_lossy(&body));
        return StatusCode::OK.into_response();
    }

    if signature == "test" {
        tracing::info!("Received Printify test signature, returning 200");
        return StatusCode::OK.into_response();
    }

    if !verify_printify_signature(&body, signature, &webhook_secret) {
        let body_str = String::from_utf8_lossy(&body);
        tracing::warn!("Invalid Printify webhook signature: {}. Body: {}", signature, body_str);
        return (StatusCode::UNAUTHORIZED, "Invalid signature").into_response();
    }

    let payload: Value = match serde_json::from_slice(&body) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("Failed to parse Printify webhook payload: {:?}", e);
            return (StatusCode::BAD_REQUEST, "Invalid JSON").into_response();
        }
    };

    let event_type = payload.get("type").and_then(|t| t.as_str()).unwrap_or("");
    tracing::info!("Received Printify webhook: {}", event_type);

    match handle_printify_event(&state, &payload).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => {
            tracing::error!("Error handling Printify event {}: {:?}", event_type, e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn verify_printify_signature(payload: &[u8], signature: &str, secret: &str) -> bool {
    // Printify uses HMAC-SHA256 with "sha256=<hex>" format
    type HmacSha256 = Hmac<Sha256>;
    if secret.is_empty() {
        return false;
    }
    let Some(hex_sig) = signature.strip_prefix("sha256=") else {
        return false;
    };
    let Ok(sig_bytes) = data_encoding::HEXLOWER_PERMISSIVE.decode(hex_sig.as_bytes()) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(payload);
    mac.verify_slice(&sig_bytes).is_ok()
}

async fn handle_printify_event(state: &AppState, payload: &Value) -> Result<()> {
    let event_type = payload.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let data = payload.get("data").ok_or_else(|| anyhow!("Missing data field"))?;

    match event_type {
        "order:created" => {
            let external_id = data.get("external_id").and_then(|id| id.as_str()).unwrap_or("");
            let provider_order_id = data.get("id").and_then(|id| id.as_str()).unwrap_or("");
            tracing::info!("Printify order created: external_id={}, provider_id={}", external_id, provider_order_id);
        },
        "order:updated" => {
            let external_id = data.get("external_id").and_then(|id| id.as_str()).unwrap_or("");
            let provider_order_id = data.get("id").and_then(|id| id.as_str()).unwrap_or("");
            let status = data.get("status").and_then(|s| s.as_str()).unwrap_or("");
            if external_id.is_empty() && provider_order_id.is_empty() {
                tracing::warn!("Printify order:updated missing both external_id and id; ignoring");
                return Ok(());
            }
            
            tracing::info!("Printify order updated: external_id={}, status={}", external_id, status);

            // Map Printify statuses to our internal statuses
            let pod_status = match status {
                "canceled" | "cancel-pending" => "canceled",
                "on-hold" => "on_hold",
                "in-production" => "in_production",
                "partially-shipped" => "partially_shipped",
                "shipped" => "shipped",
                _ => status,
            };

            sqlx::query!(
                "UPDATE cartanza_orders SET pod_status = ?, updated_at = NOW() WHERE id = ? OR pod_external_order_id = ?",
                pod_status, external_id, provider_order_id
            )
            .execute(&state.db)
            .await?;

            if pod_status == "canceled" {
                tracing::warn!("POD order {} was canceled by provider", external_id);
                crate::services::staff_notifications::notify_fulfillment_error(
                    state,
                    external_id,
                    &format!("POD order was canceled by provider ({}). Please check provider dashboard for details.", provider_order_id)
                ).await;
            }
        },
        "order:shipment:created" => {
            let external_id = data.get("external_id").and_then(|id| id.as_str()).unwrap_or("");
            let provider_order_id = data.get("id").and_then(|id| id.as_str()).unwrap_or("");
            if external_id.is_empty() && provider_order_id.is_empty() {
                tracing::warn!("Printify order:shipment:created missing both external_id and id; ignoring");
                return Ok(());
            }
            
            // Extract tracking info
            let shipments = data.get("shipments").and_then(|s| s.as_array());
            if let Some(shipments) = shipments {
                if let Some(shipment) = shipments.first() {
                    let tracking_number = shipment.get("tracking_number").and_then(|n| n.as_str()).unwrap_or("");
                    let carrier = shipment.get("carrier").and_then(|c| c.as_str()).unwrap_or("");
                    
                    tracing::info!("Order {} shipment created: tracking={}, carrier={}", external_id, tracking_number, carrier);

                    // Update order status
                    sqlx::query!(
                        "UPDATE cartanza_orders SET pod_status = 'shipped', fulfillment_status = 'fulfilled', updated_at = NOW() WHERE id = ? OR pod_external_order_id = ?",
                        external_id, provider_order_id
                    )
                    .execute(&state.db)
                    .await?;

                    // Update tracking info on all items in this order
                    sqlx::query!(
                        "UPDATE cartanza_order_items SET pod_line_item_status = 'shipped', pod_tracking_number = ?, pod_tracking_carrier = ? WHERE orders_id = ? OR orders_id = (SELECT id FROM cartanza_orders WHERE pod_external_order_id = ?)",
                        tracking_number, carrier, external_id, provider_order_id
                    )
                    .execute(&state.db)
                    .await?;

                    // Send shipping email to customer
                    if let Err(e) = crate::services::fulfillment::email_service::send_order_shipped_email(
                        state,
                        if !external_id.is_empty() { external_id } else { provider_order_id },
                        tracking_number,
                        carrier
                    ).await {
                        tracing::error!("Failed to send shipping email for order {}: {:?}", external_id, e);
                    }
                }
            }
        },
        "order:shipment:delivered" => {
            let external_id = data.get("external_id").and_then(|id| id.as_str()).unwrap_or("");
            let provider_order_id = data.get("id").and_then(|id| id.as_str()).unwrap_or("");
            if external_id.is_empty() && provider_order_id.is_empty() {
                tracing::warn!("Printify order:shipment:delivered missing both external_id and id; ignoring");
                return Ok(());
            }
            tracing::info!("Order {} delivered", external_id);

            sqlx::query!(
                "UPDATE cartanza_orders SET pod_status = 'delivered', updated_at = NOW() WHERE id = ? OR pod_external_order_id = ?",
                external_id, provider_order_id
            )
            .execute(&state.db)
            .await?;
        },
        "product:created" | "product:updated" => {
            let external_id = data.get("id").and_then(|id| id.as_str()).unwrap_or("");
            tracing::info!("Printify product {} {}: syncing...", external_id, event_type);
            
            let pod_product: crate::services::fulfillment::printify::client::PrintifyProduct = serde_json::from_value(data.clone())?;
            
            if !pod_product.is_published_or_publishing() {
                sqlx::query!(
                    "UPDATE cartanza_products SET published_at = NULL WHERE pod_external_product_id = ? AND pod_provider = 'printify'",
                    external_id
                )
                .execute(&state.db)
                .await?;
                tracing::info!("Printify product {} is not published or publishing, unpublished from store", external_id);
            } else {
                let pod_product_mapped = pod_product.into_pod_product();
                if !pod_product_mapped.visible {
                    sqlx::query!(
                        "UPDATE cartanza_products SET published_at = NULL WHERE pod_external_product_id = ? AND pod_provider = 'printify'",
                        external_id
                    )
                    .execute(&state.db)
                    .await?;
                    tracing::info!("Printify product {} is not visible, unpublished from store", external_id);
                } else {
                    crate::services::fulfillment::product_sync::sync_pod_product(
                        &state.db,
                        pod_product_mapped,
                        crate::services::fulfillment::ProviderKind::Printify
                    ).await?;
                    tracing::info!("Printify product {} synced successfully", external_id);
                }
            }
        },
        "product:deleted" => {
            let external_id = data.get("id").and_then(|id| id.as_str()).unwrap_or("");
            tracing::info!("Printify product deleted: external_id={}. Unpublishing from store.", external_id);
            
            sqlx::query!(
                "UPDATE cartanza_products SET published_at = NULL WHERE pod_external_product_id = ? AND pod_provider = 'printify'",
                external_id
            )
            .execute(&state.db)
            .await?;
        },
        _ => {
            tracing::debug!("Unhandled Printify event: {}", event_type);
        }
    }

    Ok(())
}
