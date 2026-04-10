//! Admin affiliates route - Affiliate program management.
//! 
//! Handles affiliate listing and management pages.

use crate::models::*;
use crate::render_template;
use crate::services::affiliate_service::{AffiliateInput, AffiliateService, AffiliateDetails};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

#[derive(serde::Deserialize, Clone, Debug)]
pub struct AffiliateFormData {
    pub member_id: String,
    pub affiliate_code: String,
    pub commission_rate: i32,
    pub status: Option<String>,
    pub payment_method: String,
}

#[derive(serde::Deserialize, Clone, Debug)]
pub struct PayoutFormData {
    pub amount: f64,
    pub payment_method: String,
    pub notes: Option<String>,
}

pub async fn list_affiliates(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    let affiliates = match affiliate_service.get_affiliates(100).await {
        Ok(a) => a,
        Err(e) => {
            eprintln!("DEBUG: list_affiliates error: {}", e);
            vec![]
        }
    };

    let affiliate_count = affiliates.len();

    eprintln!("DEBUG: list_affiliates: affiliates found: {}, affiliates: {:#?}", affiliate_count, affiliates);

    let data = json!({
        "affiliates": affiliates,
        "affiliate_count": affiliate_count,
    });

    eprintln!("DEBUG: list_affiliates: JSON data being sent to template: {:#?}", data);

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/affiliates/list"
    } else {
        "admin/templates/commerce/affiliates/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn new_affiliate(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let data = json!({
        "affiliate": serde_json::Value::Null,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/affiliates/edit"
    } else {
        "admin/templates/commerce/affiliates/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn create_affiliate(
    State(state): State<Arc<AppState>>,
    axum::extract::Form(form): axum::extract::Form<AffiliateFormData>,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    let input = AffiliateInput {
        member_id: Some(form.member_id),
        affiliate_code: Some(form.affiliate_code),
        commission_rate: Some(form.commission_rate),
        status: form.status,
        payment_method: Some(form.payment_method),
        payment_details: None,
    };

    let result = affiliate_service.create_affiliate(input).await;

    match result {
        Ok(id) => {
            let mut h = HeaderMap::new();
            h.insert("hx-request", "true".parse().unwrap());
            let mut response = edit_affiliate(State(state), Path(id.clone()), h).await.into_response();
            response.headers_mut().insert("HX-Push-Url", format!("/ghost/commerce/affiliates/{}/edit", id).parse().unwrap());
            response.headers_mut().insert("HX-Trigger", "affiliateUpdated".parse().unwrap());
            response
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to create affiliate: {}", e),
        )
            .into_response(),
    }
}

pub async fn edit_affiliate(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    let affiliate = match affiliate_service.get_affiliate_by_id(&id).await {
        Ok(a) => a,
        Err(e) => {
            eprintln!("DEBUG: edit_affiliate: id={}, error: {}", id, e);
            None
        }
    };

    let affiliate_details = if let Some(a) = affiliate {
        let stats = affiliate_service.get_affiliate_stats(&id).await.unwrap_or_default();
        let payouts = affiliate_service.get_payout_history(&id).await.unwrap_or_default();
        Some(AffiliateDetails {
            affiliate: a,
            stats,
            payouts,
        })
    } else {
        None
    };

    let data = json!({
        "affiliate": affiliate_details,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/affiliates/edit"
    } else {
        "admin/templates/commerce/affiliates/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn update_affiliate(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<AffiliateFormData>,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    let result = affiliate_service.update_affiliate_route(
        &id,
        form.member_id,
        form.affiliate_code,
        form.commission_rate,
        form.status,
        form.payment_method,
    ).await;

    match result {
        Ok(_) => {
            let mut h = HeaderMap::new();
            h.insert("hx-request", "true".parse().unwrap());
            let mut response = edit_affiliate(State(state), Path(id), h).await.into_response();
            response.headers_mut().insert("HX-Trigger", "affiliateUpdated".parse().unwrap());
            response
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to update affiliate: {}", e),
        )
            .into_response(),
    }
}

pub async fn create_payout(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<PayoutFormData>,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    
    let amount_cents = (form.amount * 100.0).round() as i32;
    let result = affiliate_service.create_payout(&id, amount_cents, &form.payment_method, form.notes).await;

    match result {
        Ok(_) => {
            let mut h = HeaderMap::new();
            h.insert("hx-request", "true".parse().unwrap());
            let mut response = edit_affiliate(State(state), Path(id), h).await.into_response();
            response.headers_mut().insert("HX-Trigger", "payoutCreated".parse().unwrap());
            response
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to create payout: {}", e),
        )
            .into_response(),
    }
}

pub async fn delete_payout(
    State(state): State<Arc<AppState>>,
    Path((affiliate_id, payout_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let affiliate_service = AffiliateService::new(state.db.clone());
    let result = affiliate_service.delete_payout(&payout_id).await;

    match result {
        Ok(_) => {
            let mut h = HeaderMap::new();
            h.insert("hx-request", "true".parse().unwrap());
            edit_affiliate(State(state), Path(affiliate_id), h).await.into_response()
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to delete payout: {}", e),
        )
            .into_response(),
    }
}
