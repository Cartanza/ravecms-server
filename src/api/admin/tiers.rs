//! Admin API: Tiers (membership) management.
//! 
//! CRUD operations for subscription/membership tiers.
//! Includes Stripe synchronization for payment integration.
//! 
//! # Endpoints
//! - `GET /tiers` - List tiers
//! - `POST /tiers` - Create tier
//! - `GET /tiers/{id}` - Get tier
//! - `PUT /tiers/{id}` - Update tier

use axum::{
    routing::{get, post, put},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    Extension,
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::stripe_sync;
use std::sync::Arc;
use serde::Deserialize;
use uuid::Uuid;
use crate::api::admin::middleware::AdminAuthContext;

use chrono::Utc;
use axum::http::StatusCode;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/tiers", get(browse_tiers))
        .route("/tiers/", get(browse_tiers))
        .route("/tiers", post(add_tier))
        .route("/tiers/", post(add_tier))
        .route("/tiers/{id}", get(read_tier))
        .route("/tiers/{id}/", get(read_tier))
        .route("/tiers/{id}", put(edit_tier))
        .route("/tiers/{id}/", put(edit_tier))
        .route("/currencies", get(list_currencies))
        .route("/currencies/", get(list_currencies))
}

async fn list_currencies(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let currencies = sqlx::query_as::<_, crate::models::CartanzaCurrency>("SELECT ANY_VALUE(id) as id, ANY_VALUE(name) as name, ANY_VALUE(symbol) as symbol, iso_code, ANY_VALUE(active) as active, ANY_VALUE(created_at) as created_at FROM cartanza_currencies GROUP BY iso_code ORDER BY iso_code ASC")
        .fetch_all(&state.db)
        .await;

    match currencies {
        Ok(currencies) => Json(json!({ "currencies": currencies })),
        Err(e) => {
            tracing::error!(error = %e, "Failed to fetch currencies");
            Json(json!({ "currencies": [] }))
        },
    }
}

#[derive(Deserialize)]
struct BrowseTiersQuery {
    active: Option<i8>,
}

async fn browse_tiers(
    State(state): State<Arc<AppState>>,
    Query(query): Query<BrowseTiersQuery>,
) -> impl IntoResponse {
    let sql = if let Some(active) = query.active {
        format!("SELECT id, name, slug, active, welcome_page_url, visibility, trial_days, description, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id, NULL as expiry_at FROM products WHERE active = {}", active)
    } else {
        "SELECT id, name, slug, active, welcome_page_url, visibility, trial_days, description, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id, NULL as expiry_at FROM products".to_string()
    };

    let mut tiers = sqlx::query_as::<_, crate::models::Tier>(&sql)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

    for tier in &mut tiers {
        if let Some(benefits) = fetch_benefits_for_tier(&state, &tier.id).await {
            tier.benefits = Some(benefits);
        }
    }

    Json(json!({ "tiers": tiers }))
}

async fn fetch_benefits_for_tier(state: &Arc<AppState>, tier_id: &str) -> Option<Vec<String>> {
    let result = sqlx::query_scalar::<_, String>(
        "SELECT b.name FROM benefits b INNER JOIN products_benefits pb ON b.id = pb.benefit_id WHERE pb.product_id = ? ORDER BY pb.sort_order ASC"
    )
    .bind(tier_id)
    .fetch_all(&state.db)
    .await;

    match result {
        Ok(b) if b.is_empty() => None,
        Ok(b) => Some(b),
        Err(_) => None,
    }
}

async fn sync_benefits(executor: &mut sqlx::MySqlConnection, tier_id: &str, benefits: &Vec<String>) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM products_benefits WHERE product_id = ?")
        .bind(tier_id)
        .execute(&mut *executor)
        .await?;

    let now = Utc::now().naive_utc();
    for (i, benefit_name) in benefits.iter().enumerate() {
        let slug = benefit_name.to_lowercase().replace(" ", "-");
        let existing = sqlx::query_scalar::<_, String>("SELECT id FROM benefits WHERE slug = ?")
            .bind(&slug)
            .fetch_optional(&mut *executor)
            .await?;

        let benefit_id = match existing {
            Some(id) => id,
            None => {
                let new_id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
                sqlx::query(
                    "INSERT INTO benefits (id, name, slug, created_at, updated_at) VALUES (?, ?, ?, ?, ?)"
                )
                .bind(&new_id).bind(benefit_name).bind(&slug).bind(now).bind(now)
                .execute(&mut *executor)
                .await?;
                new_id
            }
        };

        let pb_id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
        sqlx::query(
            "INSERT INTO products_benefits (id, product_id, benefit_id, sort_order) VALUES (?, ?, ?, ?)"
        )
        .bind(&pb_id).bind(tier_id).bind(&benefit_id).bind(i as u32)
        .execute(&mut *executor)
        .await?;
    }
    
    Ok(())
}


async fn read_tier(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let tier = sqlx::query_as::<_, crate::models::Tier>("SELECT id, name, slug, active, welcome_page_url, visibility, trial_days, description, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id, NULL as expiry_at FROM products WHERE id = ? OR slug = ?")
        .bind(&id)
        .bind(&id)
        .fetch_optional(&state.db)
        .await;

    match tier {
        Ok(Some(mut t)) => {
            if let Some(benefits) = fetch_benefits_for_tier(&state, &t.id).await {
                t.benefits = Some(benefits);
            }
            Json(json!({ "tiers": [t] })).into_response()
        },
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Tier not found"}] }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

#[derive(Deserialize)]
struct TierInput {
    name: String,
    slug: Option<String>,
    description: Option<String>,
    welcome_page_url: Option<String>,
    active: Option<i8>,
    visibility: Option<String>,
    trial_days: Option<u32>,
    r#type: Option<String>,
    currency: Option<String>,
    monthly_price: Option<u32>,
    yearly_price: Option<u32>,
    monthly_price_id: Option<String>,
    yearly_price_id: Option<String>,
    benefits: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct TierPayload {
    tiers: Vec<TierInput>,
}

async fn add_tier(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<TierPayload>,
) -> impl IntoResponse {
    if payload.tiers.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.tiers[0];
    let id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
    let now = Utc::now().naive_utc();
    let slug = input.slug.clone().unwrap_or_else(|| input.name.to_lowercase().replace(" ", "-"));
    let active = input.active.unwrap_or(1);
    let visibility = input.visibility.clone().unwrap_or_else(|| "none".to_string());
    let trial_days = input.trial_days.unwrap_or(0);
    let r#type = input.r#type.clone().unwrap_or_else(|| "paid".to_string());

    // --- Transaction: product insert + benefits sync ---
    let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
        let mut tx = state.db.begin().await?;

        sqlx::query(
            "INSERT INTO products (id, name, slug, description, welcome_page_url, active, visibility, trial_days, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&id).bind(&input.name).bind(&slug).bind(&input.description).bind(&input.welcome_page_url)
        .bind(active).bind(&visibility).bind(trial_days).bind(&r#type).bind(&input.currency)
        .bind(input.monthly_price).bind(input.yearly_price).bind(now).bind(now)
        .bind(&input.monthly_price_id).bind(&input.yearly_price_id)
        .execute(&mut *tx)
        .await?;

        if let Some(ref benefits) = input.benefits {
            sync_benefits(&mut *tx, &id, benefits).await?;
        }

        tx.commit().await?;
        
        let (actor_id, actor_type) = auth.actor();
        let _ = crate::services::action_helpers::record_tier_action(
            &state.db,
            &id,
            &actor_id,
            actor_type,
            crate::models::ActionEvent::Added,
            Some(&input.name),
        ).await;

        tracing::info!(tier_id = %id, tier_name = %input.name, "Tier created with benefits");
        Ok(())
    }.await;

    if let Err(e) = tx_result {
        tracing::error!(error = %e, "Failed to create tier");
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response();
    }
    // --- End transaction ---

    let tier = sqlx::query_as::<_, crate::models::Tier>("SELECT id, name, slug, active, welcome_page_url, visibility, trial_days, description, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id, NULL as expiry_at FROM products WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.db)
        .await;
    
    match tier {
        Ok(mut t) => {
            if let Some(b) = fetch_benefits_for_tier(&state, &t.id).await {
                t.benefits = Some(b);
            }
            // Sync with Stripe (best-effort, outside tx)
            if let Err(e) = stripe_sync::sync_tier_to_stripe(&state, &t).await {
                tracing::warn!(error = %e, tier_id = %t.id, "Stripe sync failed for new tier");
            }
            (StatusCode::CREATED, Json(json!({ "tiers": [t] }))).into_response()
        },
        Err(e) => {
            tracing::error!(error = %e, tier_id = %id, "Failed to fetch tier after creation");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created tier"}] }))).into_response()
        },
    }
}

async fn edit_tier(
    Extension(auth): Extension<AdminAuthContext>,
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<TierPayload>,
) -> impl IntoResponse {
    if payload.tiers.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.tiers[0];
    
    // Fetch existing tier to handle partial updates and check "Free" status (read-only, outside tx)
    let existing = sqlx::query_as::<_, crate::models::Tier>("SELECT id, name, slug, active, welcome_page_url, visibility, trial_days, description, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id, NULL as expiry_at FROM products WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await;

    let existing = match existing {
        Ok(Some(t)) => t,
        Ok(None) => return (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Tier not found"}] }))).into_response(),
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    };

    // Prevent archiving Free tier
    if input.active == Some(0) && (existing.name.to_lowercase() == "free" || existing.r#type == "free") {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "Free tier cannot be archived"}] }))).into_response();
    }

    let now = Utc::now().naive_utc();
    let name = &input.name;
    let description = input.description.as_ref().or(existing.description.as_ref());
    let welcome_page_url = input.welcome_page_url.as_ref().or(existing.welcome_page_url.as_ref());
    let active = input.active.unwrap_or(existing.active);
    let visibility = input.visibility.as_ref().unwrap_or(&existing.visibility);
    let trial_days = input.trial_days.unwrap_or(existing.trial_days);
    let r#type = input.r#type.as_ref().unwrap_or(&existing.r#type);
    let currency = input.currency.as_ref().or(existing.currency.as_ref());
    let monthly_price = input.monthly_price.or(existing.monthly_price);
    let yearly_price = input.yearly_price.or(existing.yearly_price);
    let monthly_price_id = input.monthly_price_id.as_ref().or(existing.monthly_price_id.as_ref());
    let yearly_price_id = input.yearly_price_id.as_ref().or(existing.yearly_price_id.as_ref());

    // --- Transaction: product update + benefits sync ---
    let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
        let mut tx = state.db.begin().await?;

        sqlx::query(
            "UPDATE products SET name = ?, description = ?, welcome_page_url = ?, active = ?, visibility = ?, trial_days = ?, type = ?, currency = ?, monthly_price = ?, yearly_price = ?, updated_at = ?, monthly_price_id = ?, yearly_price_id = ? WHERE id = ?"
        )
        .bind(name).bind(description).bind(welcome_page_url).bind(active).bind(visibility)
        .bind(trial_days).bind(r#type).bind(currency).bind(monthly_price).bind(yearly_price)
        .bind(now).bind(monthly_price_id).bind(yearly_price_id).bind(&id)
        .execute(&mut *tx)
        .await?;

        if let Some(ref benefits) = input.benefits {
            sync_benefits(&mut *tx, &id, benefits).await?;
        }

        tx.commit().await?;

        let (actor_id, actor_type) = auth.actor();
        let _ = crate::services::action_helpers::record_tier_action(
            &state.db,
            &id,
            &actor_id,
            actor_type,
            crate::models::ActionEvent::Edited,
            Some(name),
        ).await;

        tracing::info!(tier_id = %id, tier_name = %name, "Tier updated with benefits");
        Ok(())
    }.await;

    if let Err(e) = tx_result {
        tracing::error!(error = %e, tier_id = %id, "Failed to update tier");
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response();
    }
    // --- End transaction ---

    let tier = sqlx::query_as::<_, crate::models::Tier>("SELECT id, name, slug, active, welcome_page_url, visibility, trial_days, description, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id, NULL as expiry_at FROM products WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.db)
        .await;
    
    match tier {
        Ok(mut t) => {
            if let Some(b) = fetch_benefits_for_tier(&state, &t.id).await {
                t.benefits = Some(b);
            }
            // Sync with Stripe (best-effort, outside tx)
            if let Err(e) = stripe_sync::sync_tier_to_stripe(&state, &t).await {
                tracing::warn!(error = %e, tier_id = %t.id, "Stripe sync failed for updated tier");
            }
            Json(json!({ "tiers": [t] })).into_response()
        },
        Err(e) => {
            tracing::error!(error = %e, tier_id = %id, "Failed to fetch tier after update");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch updated tier"}] }))).into_response()
        },
    }
}
