//! Admin discounts route - Discount code management.
//! 
//! Handles discount/promotion code listing and editor pages.

use crate::models::*;
use crate::render_template;
use crate::services::discount_service::{DiscountInput, DiscountService};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

#[derive(serde::Deserialize, Clone, Debug)]
pub struct DiscountFormData {
    pub code: String,
    pub title: String,
    pub discount_type: String,
    pub amount: i32,
    pub limit_value: Option<i32>,
    #[serde(default)]
    pub automatic: i8,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
}

pub async fn list_discounts(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let discount_service = DiscountService::new(state.db.clone());
    
    let discounts = match discount_service.get_discounts(100).await {
        Ok(d) => d,
        Err(e) => {
            eprintln!("DEBUG: list_discounts error: {}", e);
            vec![]
        }
    };

    let discount_count = discounts.len();

    let data = json!({
        "discounts": discounts,
        "discount_count": discount_count,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/discounts/list"
    } else {
        "admin/templates/commerce/discounts/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn new_discount(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let data = json!({
        "discount": serde_json::Value::Null,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/discounts/edit"
    } else {
        "admin/templates/commerce/discounts/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn create_discount(
    State(state): State<Arc<AppState>>,
    axum::extract::Form(form): axum::extract::Form<DiscountFormData>,
) -> impl IntoResponse {
    let discount_service = DiscountService::new(state.db.clone());
    
    let input = DiscountInput {
        code: form.code,
        title: form.title,
        discount_type: form.discount_type,
        amount: form.amount,
        limit_value: form.limit_value,
        automatic: form.automatic as i32,
        starts_at: form.starts_at,
        ends_at: form.ends_at,
    };

    let result = discount_service.create_discount(input).await;

    match result {
        Ok(_) => (
            StatusCode::SEE_OTHER,
            "/admin/commerce/discounts".to_string(),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to create discount: {}", e),
        )
            .into_response(),
    }
}

pub async fn edit_discount(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let discount_service = DiscountService::new(state.db.clone());
    
    let discount = match discount_service.get_discount_by_id(&id).await {
        Ok(d) => d,
        Err(e) => {
            eprintln!("DEBUG: edit_discount error: {}", e);
            None
        }
    };

    let data = json!({
        "discount": discount,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/discounts/edit"
    } else {
        "admin/templates/commerce/discounts/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn update_discount(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<DiscountFormData>,
) -> impl IntoResponse {
    let discount_service = DiscountService::new(state.db.clone());
    
    let input = DiscountInput {
        code: form.code,
        title: form.title,
        discount_type: form.discount_type,
        amount: form.amount,
        limit_value: form.limit_value,
        automatic: form.automatic as i32,
        starts_at: form.starts_at,
        ends_at: form.ends_at,
    };

    let result = discount_service.update_discount(&id, input).await;

    match result {
        Ok(_) => {
            let mut h = HeaderMap::new();
            h.insert("hx-request", "true".parse().unwrap());
            let mut response = edit_discount(State(state), Path(id), h).await.into_response();
            response.headers_mut().insert("HX-Trigger", "discountUpdated".parse().unwrap());
            response
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to update discount: {}", e),
        )
            .into_response(),
    }
}

pub async fn delete_discount(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let discount_service = DiscountService::new(state.db.clone());

    match discount_service.delete_discount(&id).await {
        Ok(deleted) => {
            let mut headers = HeaderMap::new();
            if deleted {
                headers.insert("HX-Redirect", "/ghost/commerce/discounts".parse().unwrap());
            } else {
                headers.insert("HX-Redirect", format!("/ghost/commerce/discounts/{}", id).parse().unwrap());
            }
            (StatusCode::NO_CONTENT, headers).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to delete discount: {}", e),
        ).into_response(),
    }
}

