//! Content API: Tiers endpoint.
//! 
//! Read-only endpoint for retrieving membership/subscription tiers.
//! Ghost-compatible tier representation with pricing.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /tiers` - List all active tiers

use crate::api::common::{build_ghost_response, GhostParams};
use crate::models::AppState;
use axum::{
    extract::{Query, State},
    Json,
};
use chrono::NaiveDateTime;
use serde_json::Value;
use std::sync::Arc;

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct TierRaw {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub slug: String,
    pub active: i8,
    pub r#type: String,
    pub welcome_page_url: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
    pub visibility: String,
    pub trial_days: u32,
    pub monthly_price: Option<u32>,
    pub yearly_price: Option<u32>,
    pub currency: Option<String>,
}

#[derive(serde::Serialize)]
pub struct Tier {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub slug: String,
    pub active: bool,
    pub r#type: String,
    pub welcome_page_url: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
    pub visibility: String,
    pub benefits: Vec<String>,
    pub trial_days: u32,
    pub monthly_price: Option<u32>,
    pub yearly_price: Option<u32>,
    pub currency: Option<String>,
}

pub async fn browse_tiers(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let (tiers_raw, total) = tokio::join!(
        async {
            sqlx::query_as::<_, TierRaw>(
                "SELECT id, name, description, slug, active, type, welcome_page_url, created_at, updated_at, visibility, trial_days, monthly_price, yearly_price, currency FROM products WHERE active = 1 ORDER BY created_at ASC LIMIT ? OFFSET ?",
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default()
        },
        async {
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM products WHERE active = 1")
                .fetch_one(&state.db)
                .await
                .unwrap_or(0) as u32
        }
    );

    // Batch-fetch benefits for all returned tiers in 1 query (eliminates N+1)
    let mut benefits_map: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    if !tiers_raw.is_empty() {
        let placeholders = vec!["?"; tiers_raw.len()].join(",");
        let sql = format!(
            "SELECT pb.product_id, b.name \
             FROM benefits b \
             JOIN products_benefits pb ON b.id = pb.benefit_id \
             WHERE pb.product_id IN ({}) \
             ORDER BY pb.sort_order ASC",
            placeholders
        );
        let mut q = sqlx::query_as::<_, (String, String)>(&sql);
        for t in &tiers_raw {
            q = q.bind(&t.id);
        }
        if let Ok(rows) = q.fetch_all(&state.db).await {
            for (product_id, benefit_name) in rows {
                benefits_map.entry(product_id).or_default().push(benefit_name);
            }
        }
    }

    let tiers: Vec<Tier> = tiers_raw
        .into_iter()
        .map(|t| {
            let benefits = benefits_map.remove(&t.id).unwrap_or_default();
            Tier {
                id: t.id,
                name: t.name,
                description: t.description,
                slug: t.slug,
                active: t.active != 0,
                r#type: t.r#type,
                welcome_page_url: t.welcome_page_url,
                created_at: t.created_at,
                updated_at: t.updated_at,
                visibility: t.visibility,
                benefits,
                trial_days: t.trial_days,
                monthly_price: t.monthly_price,
                yearly_price: t.yearly_price,
                currency: t.currency,
            }
        })
        .collect();

    Json(build_ghost_response("tiers", tiers, total, &params))
}
