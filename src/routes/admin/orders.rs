//! Admin orders route - Order management.
//! 
//! Handles order listing and order detail pages.

use crate::models::*;
use crate::render_template;
use crate::services::admin_order_service::AdminOrderService;
use axum::{
    extract::{Path, State, Query},
    http::HeaderMap,
    response::{Html, IntoResponse, Redirect},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize, Default)]
pub struct OrderFilters {
    pub page: Option<u32>,
    pub search: Option<String>,
}

const ITEMS_PER_PAGE: u32 = 30;

pub async fn list_orders(
    State(state): State<Arc<AppState>>,
    Query(filters): Query<OrderFilters>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let page = filters.page.unwrap_or(1).max(1);
    let search = filters.search.as_deref().unwrap_or("").trim();
    let offset = (page - 1) * ITEMS_PER_PAGE;

    let service = AdminOrderService::new(state.db.clone());
    let total_count = service.get_orders_total(if search.is_empty() { None } else { Some(search) }).await.unwrap_or(0);
    let total_pages = if total_count == 0 { 1 } else { (total_count + ITEMS_PER_PAGE - 1) / ITEMS_PER_PAGE };
    
    let orders = service.get_orders(ITEMS_PER_PAGE, offset, if search.is_empty() { None } else { Some(search) }).await.unwrap_or_default();

    let order_count = orders.len();

    let mut base_params = vec![];
    if !search.is_empty() {
        base_params.push(format!("search={}", search));
    }
    let base_url = if base_params.is_empty() {
        "/ghost/commerce/orders".to_string()
    } else {
        format!("/ghost/commerce/orders?{}", base_params.join("&"))
    };

    let prev_url = if page > 1 {
        let mut params = base_params.clone();
        params.push(format!("page={}", page - 1));
        Some(format!("/ghost/commerce/orders?{}", params.join("&")))
    } else {
        None
    };

    let next_url = if page < total_pages {
        let mut params = base_params.clone();
        params.push(format!("page={}", page + 1));
        Some(format!("/ghost/commerce/orders?{}", params.join("&")))
    } else {
        None
    };

    let page_numbers: Vec<serde_json::Value> = (1..=total_pages).map(|p| {
        let mut params = base_params.clone();
        params.push(format!("page={}", p));
        let url = format!("/ghost/commerce/orders?{}", params.join("&"));
        json!({
            "number": p,
            "url": url,
            "is_current": p == page
        })
    }).collect();

    let data = json!({
        "orders": orders,
        "order_count": order_count,
        "search": search,
        "page": page,
        "total_pages": total_pages,
        "total_count": total_count,
        "has_prev": page > 1,
        "has_next": page < total_pages,
        "prev_url": prev_url,
        "next_url": next_url,
        "page_numbers": page_numbers,
        "base_url": base_url,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/orders/list"
    } else {
        "admin/templates/commerce/orders/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn edit_order(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let order = service.get_order(&id).await.unwrap_or(None);
    let items = service.get_order_items(&id).await.unwrap_or_default();
    let addresses = service.get_order_addresses(&id).await.unwrap_or_default();

    let shipping_address = addresses.iter().find(|a| a.r#type == "shipping");
    let billing_address = addresses.iter().find(|a| a.r#type == "billing");

    let items: Vec<serde_json::Value> = items.into_iter().map(|item| {
        let product = item.product.clone().unwrap_or(json!({}));
        let variant = item.variant.clone().unwrap_or(json!({}));
        json!({
            "id": item.id,
            "products_id": item.products_id,
            "variants_id": item.variants_id,
            "quantity": item.quantity,
            "unit_price": item.unit_price,
            "final_price": item.final_price,
            "original_price": item.original_price,
            "product": product,
            "variant": variant,
        })
    }).collect();

    let data = json!({
        "order": order,
        "items": items,
        "shipping_address": shipping_address,
        "billing_address": billing_address,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/orders/edit"
    } else {
        "admin/templates/commerce/orders/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

#[derive(Deserialize)]
pub struct AddressQuery {
    pub r#type: String,
}

pub async fn get_edit_address_modal(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<AddressQuery>,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let addresses = service.get_order_addresses(&id).await.unwrap_or_default();
    let address = addresses.into_iter().find(|a| a.r#type == query.r#type);

    let data = json!({
        "order_id": id,
        "type": query.r#type,
        "address": address,
    });

    let rendered = render_template(&state, "admin/templates/commerce/orders/address_modal", data, None, None, None).await;
    Html(rendered)
}

#[derive(Deserialize)]
pub struct SaveAddressInput {
    pub r#type: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub company: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub zip: Option<String>,
}

pub async fn save_address(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::Form(input): axum::Form<SaveAddressInput>,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let _ = service.update_order_address(
        &id,
        &input.r#type,
        input.first_name,
        input.last_name,
        input.company,
        input.address1,
        input.address2,
        input.city,
        input.state,
        input.country,
        input.zip,
    ).await;

    Redirect::to(&format!("/ghost/commerce/orders/{}", id))
}

pub async fn fulfill_order(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let _ = service.fulfill_order(&id).await;
    
    // Also trigger POD fulfillment if applicable (Printify/Printful)
    if let Err(e) = crate::services::fulfillment::fulfill_order(&state, &id).await {
        tracing::error!("Admin manual fulfillment failed to trigger POD for order {}: {:?}", id, e);
    }

    Redirect::to(&format!("/ghost/commerce/orders/{}", id))
}

pub async fn cancel_order(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let order = service.get_order(&id).await.unwrap_or(None);

    if let Some(order) = order {
        if let Some(pi_id) = order.stripe_payment_intent {
            // Try to cancel in Stripe
            let _ = crate::services::checkout_stripe_service::cancel_payment(&state, &pi_id).await;
        }
        let _ = service.cancel_order(&id).await;
    }

    Redirect::to(&format!("/ghost/commerce/orders/{}", id))
}

pub async fn refund_order(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminOrderService::new(state.db.clone());
    let order = service.get_order(&id).await.unwrap_or(None);
    
    if let Some(order) = order {
        let total_price = order.total_price.unwrap_or(0);
        let already_refunded = order.total_refunded_amount.unwrap_or(0);
        let remaining = total_price.saturating_sub(already_refunded);

        // Guard against double-refunding an already fully refunded order
        if remaining <= 0 || order.financial_status.as_deref() == Some("refunded") {
            tracing::warn!(order_id = %id, total_price, already_refunded, "Skipping refund: order already fully refunded");
            return Redirect::to(&format!("/ghost/commerce/orders/{}", id));
        }

        if let Some(pi_id) = order.stripe_payment_intent {
            // Refund only the remaining refundable balance in Stripe
            match crate::services::checkout_stripe_service::refund_payment(&state, &pi_id, Some(remaining as i64)).await {
                Ok(refunded_amount) => {
                    let _ = service.refund_order(&id, refunded_amount as i32).await;
                }
                Err(e) => {
                    eprintln!("Error refunding stripe payment: {}", e);
                }
            }
        } else {
            // No stripe payment, just mark remaining balance as refunded in DB
            let _ = service.refund_order(&id, remaining).await;
        }
    }
    
    Redirect::to(&format!("/ghost/commerce/orders/{}", id))
}
