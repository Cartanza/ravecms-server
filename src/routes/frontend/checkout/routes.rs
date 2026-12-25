//! Checkout routes.
//!
//! Route handlers for checkout flow.

use crate::models::*;
use crate::routes::cart::{clear_cart_cookie, get_cart_token};
use crate::routes::frontend::checkout::handlers::{
    handle_checkout_post, handle_checkout_view, CheckoutData, CheckoutQuery, CheckoutRequest,
};
use crate::routes::member::CurrentMember;
use crate::services::checkout_order_service::get_order;
use axum::{
    extract::{FromRequest, Path, Query, Request, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    Extension,
};
use serde_json::json;
use std::sync::Arc;

pub async fn checkout_redirect(headers: HeaderMap) -> impl IntoResponse {
    let token = get_cart_token(&headers);
    if let Some(t) = token {
        Redirect::temporary(&format!("/checkout/{}", t))
    } else {
        Redirect::temporary("/cart")
    }
}

pub async fn checkout_view(
    State(state): State<Arc<AppState>>,
    Path(cart_guid): Path<String>,
    Query(query): Query<CheckoutQuery>,
    preview: Option<Extension<PreviewData>>,
    member: Option<Extension<CurrentMember>>,
    affiliate: Option<Extension<crate::routes::frontend::affiliate_tracking::AffiliateContext>>,
) -> Response {
    handle_checkout_view(&state, &cart_guid, query, preview, member, affiliate).await
}

pub async fn checkout_post(
    State(state): State<Arc<AppState>>,
    Path(cart_guid): Path<String>,
    member: Option<Extension<CurrentMember>>,
    req: Request,
) -> Response {
    if !crate::validation::validate_uuid(&cart_guid) {
        return (StatusCode::BAD_REQUEST, "Invalid token format").into_response();
    }

    let (parts, body) = req.into_parts();
    let content_type = parts
        .headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");

    let payload: CheckoutRequest = if content_type.contains("application/json") {
        let req = Request::from_parts(parts, body);
        match axum::Json::<CheckoutRequest>::from_request(req, &state).await {
            Ok(axum::Json(p)) => p,
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    format!("Failed to deserialize JSON body: {}", e),
                )
                    .into_response()
            }
        }
    } else {
        let req = Request::from_parts(parts, body);
        match axum::Form::<std::collections::HashMap<String, String>>::from_request(req, &state)
            .await
        {
            Ok(axum::Form(map)) => {
                let step = map.get("step").cloned();

                let email = map.get("checkout[email]").cloned();
                let accepts_marketing = map.get("checkout[accepts_marketing]").cloned();
                let discount_code = map.get("checkout[discount_code]").cloned();
                let shipping_rate = map.get("checkout[shipping_rate]").cloned();

                let has_shipping_fields = map.keys().any(|k| k.contains("shipping_address"));

                let shipping_address = if has_shipping_fields {
                    Some(CartanzaAddress {
                        id: "".into(),
                        first_name: map.get("checkout[shipping_address][first_name]").cloned(),
                        last_name: map.get("checkout[shipping_address][last_name]").cloned(),
                        company: None,
                        address1: map.get("checkout[shipping_address][address1]").cloned(),
                        address2: map.get("checkout[shipping_address][address2]").cloned(),
                        city: map.get("checkout[shipping_address][city]").cloned(),
                        state: map.get("checkout[shipping_address][state]").cloned(),
                        zip: map.get("checkout[shipping_address][zip]").cloned(),
                        country: map.get("checkout[shipping_address][country]").cloned(),
                        phone: None,
                        r#default: 0,
                    })
                } else {
                    None
                };

                let previous_step = map.get("previous_step").cloned();

                CheckoutRequest {
                    step,
                    checkout: CheckoutData {
                        email,
                        accepts_marketing,
                        shipping_address,
                        discount_code,
                        shipping_rate,
                        previous_step,
                    },
                }
            }
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    format!("Failed to deserialize form body: {}", e),
                )
                    .into_response()
            }
        }
    };

    handle_checkout_post(&state, &cart_guid, member, payload).await
}

pub async fn order_view(
    State(state): State<Arc<AppState>>,
    Path(cart_guid): Path<String>,
) -> Response {
    if !crate::validation::validate_uuid(&cart_guid) {
        return Redirect::temporary("/cart").into_response();
    }

    let order_data = get_order(&state, &cart_guid).await;
    if order_data.is_none() {
        return crate::routes::render_error(&state, StatusCode::NOT_FOUND, "Order not found", None)
            .await;
    }

    let data = json!({
        "order": order_data.unwrap(),
        "form": {
            "clear_link": format!("/checkout/clear/{}", cart_guid),
            "action": format!("/checkout/{}", cart_guid)
        }
    });

    let rendered = crate::render_template(&state, "cartanza-checkout-order-payment", data, None, None, None).await;
    Html(rendered).into_response()
}

pub async fn checkout_clear(
    State(state): State<Arc<AppState>>,
    Path(cart_guid): Path<String>,
) -> Response {
    if !cfg!(debug_assertions) {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    }

    // --- Transaction: order status update + cart cleanup ---
    let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
        let mut tx = state.db.begin().await?;

        if let Some(order) = get_order(&state, &cart_guid).await {
            if order.financial_status == "created" {
                sqlx::query("UPDATE cartanza_orders SET financial_status = 'succeeded', updated_at = NOW() WHERE id = ?")
                    .bind(&order.id)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        sqlx::query("DELETE FROM cartanza_cart_items WHERE carts_id = (SELECT id FROM cartanza_carts WHERE token = ?)")
            .bind(&cart_guid)
            .execute(&mut *tx)
            .await?;

        sqlx::query("DELETE FROM cartanza_carts WHERE token = ?")
            .bind(&cart_guid)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;
        tracing::info!(cart_guid = %cart_guid, "Cart cleared and order finalized");
        Ok(())
    }.await;

    if let Err(e) = tx_result {
        tracing::error!(error = %e, cart_guid = %cart_guid, "Failed to clear cart");
    }
    // --- End transaction ---

    let mut response = (StatusCode::OK, "Cart cleared").into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        clear_cart_cookie().parse().unwrap(),
    );
    response
}

pub async fn download(
    State(state): State<Arc<AppState>>,
    Path((cart_guid, item_id)): Path<(String, String)>,
    request: Request,
) -> Response {
    if cart_guid.is_empty() {
        return (StatusCode::BAD_REQUEST, "Cart/Order ID is required").into_response();
    }
    if !crate::validation::validate_uuid(&cart_guid) {
        return (StatusCode::BAD_REQUEST, "Invalid cart/order ID format").into_response();
    }

    if item_id.is_empty() {
        return (StatusCode::BAD_REQUEST, "Item ID is required").into_response();
    }
    if item_id.len() > 100 {
        return (StatusCode::BAD_REQUEST, "Item ID too long").into_response();
    }

    if let Some(order) = get_order(&state, &cart_guid).await {
        // Require verified completed payment and non-cancelled status before allowing digital downloads
        let is_paid = matches!(
            order.financial_status.as_str(),
            "succeeded" | "paid"
        );
        if !is_paid || order.cancelled {
            return (
                StatusCode::FORBIDDEN,
                "Order payment has not been completed",
            )
                .into_response();
        }

        let matching_item = order
            .items
            .iter()
            .find(|i| i.get("id").and_then(|v| v.as_str()) == Some(item_id.as_str()));

        if let Some(item_val) = matching_item {
            let downloads = item_val
                .get("downloads")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let digital = item_val
                .get("digital")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            if digital == 1 && (downloads > 0 || downloads == -1) {
                let download_url = item_val
                    .get("variant")
                    .and_then(|v| v.get("download_url"))
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string());

                if let Some(url) = download_url {
                    // Atomically consume one download credit before serving (prevents TOCTOU race)
                    if downloads > 0 {
                        let dec = sqlx::query(
                            "UPDATE cartanza_order_items SET downloads = downloads - 1 WHERE id = ? AND downloads > 0"
                        )
                        .bind(&item_id)
                        .execute(&state.db)
                        .await;
                        match dec {
                            Ok(res) if res.rows_affected() == 1 => {}
                            _ => {
                                return (StatusCode::FORBIDDEN, "Download limit reached").into_response();
                            }
                        }
                    }

                    if url.starts_with("http://") || url.starts_with("https://") {
                        return Redirect::temporary(&url).into_response();
                    } else {
                        // Enforce canonical containment within content/files to prevent arbitrary file read
                        let files_root = match std::fs::canonicalize("./content/files") {
                            Ok(p) => p,
                            Err(_) => {
                                return (StatusCode::NOT_FOUND, "Digital file storage unavailable").into_response();
                            }
                        };
                        let candidate = std::path::PathBuf::from(&url);
                        let canon_target = match std::fs::canonicalize(&candidate) {
                            Ok(p) if p.starts_with(&files_root) && p.is_file() => p,
                            _ => {
                                return (StatusCode::NOT_FOUND, "Digital file not found on server").into_response();
                            }
                        };

                        let file_name = canon_target
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("download")
                            .replace('"', "");

                        let service = tower_http::services::ServeFile::new(&canon_target);
                        match tower::ServiceExt::oneshot(service, request).await {
                            Ok(res) => {
                                let mut response = res.into_response();
                                if let Ok(cd) = format!("attachment; filename=\"{}\"", file_name).parse() {
                                    response.headers_mut().insert(
                                        axum::http::header::CONTENT_DISPOSITION,
                                        cd,
                                    );
                                }
                                return response;
                            }
                            Err(e) => {
                                return (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to read file: {}", e)).into_response();
                            }
                        }
                    }
                } else {
                    return (StatusCode::NOT_FOUND, "Download URL not configured for variant").into_response();
                }
            } else {
                return (
                    StatusCode::FORBIDDEN,
                    "Download limit reached or not a digital product",
                )
                    .into_response();
            }
        }

        (StatusCode::NOT_FOUND, "Item not found in order").into_response()
    } else {
        (StatusCode::NOT_FOUND, "Order not found").into_response()
    }
}
