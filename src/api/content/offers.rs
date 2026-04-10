//! Content API: Offers endpoint.
//! 
//! Read-only endpoint for retrieving active subscription offers.
//! Returns discount offers tied to membership tiers.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /offers` - List active offers
//! - `GET /offers/{id}` - Get offer by ID

use crate::api::api_models::{GhostOffer, GhostOfferTier, OfferRaw};
use crate::api::common::{build_ghost_response, GhostParams};
use crate::models::AppState;
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn browse_offers(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let raw_offers = sqlx::query_as!(
        OfferRaw,
        r#"
        SELECT 
            o.id, o.name, o.code, o.portal_title, o.portal_description,
            o.discount_type, o.discount_amount, o.currency, o.interval,
            o.duration, o.duration_in_months,
            p.id as tier_id, p.name as tier_name,
            o.active
        FROM offers o
        JOIN products p ON o.product_id = p.id
        WHERE o.active = 1
        ORDER BY o.created_at DESC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let total = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM offers WHERE active = 1"
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0) as u32;

    let offers: Vec<GhostOffer> = raw_offers
        .into_iter()
        .map(|r| GhostOffer {
            id: r.id,
            name: r.name,
            display_title: r.portal_title.unwrap_or_default(),
            display_description: r.portal_description.unwrap_or_default(),
            r#type: r.discount_type,
            cadence: r.r#interval,
            amount: r.discount_amount as i32,
            duration: r.duration,
            duration_in_months: r.duration_in_months,
            currency_restriction: r.currency.is_some(),
            currency: r.currency,
            status: if r.active != 0 { "active".to_string() } else { "inactive".to_string() },
            tier: GhostOfferTier {
                id: r.tier_id.unwrap_or_default(),
                name: r.tier_name.unwrap_or_default(),
            },
        })
        .collect();

    Json(build_ghost_response("offers", offers, total, &params))
}

pub async fn read_offer_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(_params): Query<GhostParams>,
) -> Json<Value> {
    let clean_id = id.trim_start_matches("offer-");
    let raw_offer = sqlx::query_as!(
        OfferRaw,
        r#"
        SELECT 
            o.id, o.name, o.code, o.portal_title, o.portal_description,
            o.discount_type, o.discount_amount, o.currency, o.interval,
            o.duration, o.duration_in_months,
            p.id as tier_id, p.name as tier_name,
            o.active
        FROM offers o
        LEFT JOIN products p ON o.product_id = p.id
        WHERE (o.id = ? OR o.id LIKE ?)
        LIMIT 1
        "#,
        clean_id,
        format!("{}%", clean_id)
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    match raw_offer {
        Some(r) => {
            let offer = GhostOffer {
                id: r.id,
                name: r.name,
                display_title: r.portal_title.unwrap_or_default(),
                display_description: r.portal_description.unwrap_or_default(),
                r#type: r.discount_type,
                cadence: r.r#interval,
                amount: r.discount_amount as i32,
                duration: r.duration,
                duration_in_months: r.duration_in_months,
                currency_restriction: r.currency.is_some(),
                currency: r.currency,
                status: if r.active != 0 { "active".to_string() } else { "inactive".to_string() },
                tier: GhostOfferTier {
                    id: r.tier_id.unwrap_or_default(),
                    name: r.tier_name.unwrap_or_default(),
                },
            };
            Json(json!({ "offers": vec![offer] }))
        }
        None => Json(json!({ "offers": [] })),
    }
}
