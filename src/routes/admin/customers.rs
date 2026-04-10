//! Admin customers route - Customer management.
//! 
//! Handles customer listing and detail pages.

use crate::models::*;
use crate::render_template;
use crate::services::customer_service::CustomerService;
use axum::{
    extract::{Path, State, Query},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde_json::json;
use serde::Deserialize;
use std::sync::Arc;

#[derive(serde::Deserialize, Clone, Debug)]
pub struct CustomerFormData {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub phone: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct CustomerFilters {
    pub page: Option<u32>,
    pub search: Option<String>,
}

const ITEMS_PER_PAGE: u32 = 30;

pub async fn list_customers(
    State(state): State<Arc<AppState>>,
    Query(filters): Query<CustomerFilters>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let page = filters.page.unwrap_or(1).max(1);
    let search = filters.search.as_deref().unwrap_or("").trim();
    let offset = (page - 1) * ITEMS_PER_PAGE;

    let customer_service = CustomerService::new(state.db.clone());
    let total_count = customer_service.get_customers_total(if search.is_empty() { None } else { Some(search) }).await.unwrap_or(0);
    let total_pages = if total_count == 0 { 1 } else { (total_count + ITEMS_PER_PAGE - 1) / ITEMS_PER_PAGE };
    
    let customers = match customer_service.get_customers(ITEMS_PER_PAGE, offset, if search.is_empty() { None } else { Some(search) }).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("DEBUG: list_customers error: {}", e);
            vec![]
        }
    };

    let customer_count = customers.len();

    let mut base_params = vec![];
    if !search.is_empty() {
        base_params.push(format!("search={}", search));
    }
    let base_url = if base_params.is_empty() {
        "/ghost/commerce/customers".to_string()
    } else {
        format!("/ghost/commerce/customers?{}", base_params.join("&"))
    };

    let prev_url = if page > 1 {
        let mut params = base_params.clone();
        params.push(format!("page={}", page - 1));
        Some(format!("/ghost/commerce/customers?{}", params.join("&")))
    } else {
        None
    };

    let next_url = if page < total_pages {
        let mut params = base_params.clone();
        params.push(format!("page={}", page + 1));
        Some(format!("/ghost/commerce/customers?{}", params.join("&")))
    } else {
        None
    };

    let page_numbers: Vec<serde_json::Value> = (1..=total_pages).map(|p| {
        let mut params = base_params.clone();
        params.push(format!("page={}", p));
        let url = format!("/ghost/commerce/customers?{}", params.join("&"));
        json!({
            "number": p,
            "url": url,
            "is_current": p == page
        })
    }).collect();

    let data = json!({
        "customers": customers,
        "customer_count": customer_count,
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
        "admin/templates/commerce/customers/list"
    } else {
        "admin/templates/commerce/customers/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn edit_customer(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let customer_service = CustomerService::new(state.db.clone());
    
    let data = match customer_service.get_customer_edit_data(&id).await {
        Ok(d) => json!({
            "customer": d.customer,
            "orders": d.orders,
            "addresses": d.addresses,
        }),
        Err(e) => {
            eprintln!("DEBUG: edit_customer error: {}", e);
            json!({
                "customer": serde_json::Value::Null as serde_json::Value,
                "orders": Vec::<crate::services::customer_service::AdminOrder>::new(),
                "addresses": Vec::<crate::services::customer_service::CustomerAddress>::new(),
            })
        }
    };

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/customers/edit"
    } else {
        "admin/templates/commerce/customers/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn update_customer(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<CustomerFormData>,
) -> impl IntoResponse {
    let customer_service = CustomerService::new(state.db.clone());
    
    let result = customer_service.update_customer(
        &id,
        form.first_name,
        form.last_name,
        form.phone,
    ).await;

    match result {
        Ok(_) => {
            let mut h = HeaderMap::new();
            h.insert("hx-request", "true".parse().unwrap());
            let mut response = edit_customer(State(state), Path(id), h).await.into_response();
            response.headers_mut().insert("HX-Trigger", "customerUpdated".parse().unwrap());
            response
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to update customer: {}", e),
        )
            .into_response(),
    }
}
