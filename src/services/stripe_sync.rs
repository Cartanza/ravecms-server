//! Stripe synchronization service.
//! 
//! Two-way sync between Ghost tiers and Stripe products/prices:
//! - Creates Stripe products when tiers are added
//! - Updates Stripe prices when tier pricing changes
//! - Syncs product metadata and descriptions

use crate::models::{AppState, Tier, StripeProduct, StripePrice};
use crate::services::stripe_api;
use chrono::Utc;

pub async fn sync_tier_to_stripe(state: &AppState, tier: &Tier) -> Result<(), Box<dyn std::error::Error>> {
    let secret_key = state.settings.get_string("stripe_secret_key").await?.or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok());

    let secret_key = match secret_key {
        Some(k) if !k.is_empty() => k,
        _ => return Ok(()), // Stripe not configured, skip sync
    };

    // 1. Find or create Stripe Product
    let stripe_product_id = match get_stripe_product(state, &tier.id).await? {
        Some(sp) => {
            // Update product name if changed
            let params = vec![("name".to_string(), tier.name.clone())];
            stripe_api::post(&secret_key, &format!("/products/{}", sp.stripe_product_id), &params)
                .await
                .map_err(|e| -> Box<dyn std::error::Error> { e })?;
            sp.stripe_product_id
        },
        None => {
            let params = vec![
                ("name".to_string(), tier.name.clone()),
                ("metadata[product_id]".to_string(), tier.id.clone()),
            ];
            let sp = stripe_api::post(&secret_key, "/products", &params)
                .await
                .map_err(|e| -> Box<dyn std::error::Error> { e })?;
            let stripe_product_id = sp["id"]
                .as_str()
                .ok_or("Missing id in Stripe product response")?
                .to_string();

            let id = crate::models::generate_object_id();
            let now = Utc::now().naive_utc();
            sqlx::query!(
                "INSERT INTO stripe_products (id, product_id, stripe_product_id, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
                id, tier.id, stripe_product_id, now, now
            )
            .execute(&state.db)
            .await?;

            stripe_product_id
        }
    };

    // 2. Sync Monthly Price
    if let (Some(amount), Some(currency_code)) = (tier.monthly_price, &tier.currency) {
        sync_price(state, &secret_key, &tier.id, &stripe_product_id, amount, currency_code, "month", &tier.monthly_price_id).await?;
    }

    // 3. Sync Yearly Price
    if let (Some(amount), Some(currency_code)) = (tier.yearly_price, &tier.currency) {
        sync_price(state, &secret_key, &tier.id, &stripe_product_id, amount, currency_code, "year", &tier.yearly_price_id).await?;
    }

    Ok(())
}

async fn sync_price(
    state: &AppState,
    secret_key: &str,
    product_id: &str,
    stripe_product_id: &str,
    amount: u32,
    currency_code: &str,
    interval: &str,
    current_price_id: &Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    // Check if we need a new price
    let needs_new_price = match current_price_id {
        Some(pid) => {
            let existing = sqlx::query_as::<_, StripePrice>(
                "SELECT * FROM stripe_prices WHERE id = ?"
            )
            .bind(pid)
            .fetch_optional(&state.db)
            .await?;
            
            match existing {
                Some(p) => p.amount != amount as i32 || p.currency != currency_code || p.r#interval.as_deref() != Some(interval),
                None => true,
            }
        },
        None => true,
    };

    if needs_new_price {
        let nickname = if interval == "month" { "Monthly" } else { "Yearly" };
        let stripe_interval = if interval == "year" { "year" } else { "month" };
        let params = vec![
            ("currency".to_string(), currency_code.to_lowercase()),
            ("unit_amount".to_string(), amount.to_string()),
            ("product".to_string(), stripe_product_id.to_string()),
            ("recurring[interval]".to_string(), stripe_interval.to_string()),
            ("recurring[interval_count]".to_string(), "1".to_string()),
            ("nickname".to_string(), nickname.to_string()),
        ];

        let sp = stripe_api::post(secret_key, "/prices", &params)
            .await
            .map_err(|e| -> Box<dyn std::error::Error> { e })?;
        let stripe_price_id = sp["id"]
            .as_str()
            .ok_or("Missing id in Stripe price response")?
            .to_string();

        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();
        sqlx::query!(
            "INSERT INTO stripe_prices (id, stripe_price_id, stripe_product_id, active, nickname, amount, currency, type, `interval`, created_at, updated_at) VALUES (?, ?, ?, 1, ?, ?, ?, 'recurring', ?, ?, ?)",
            id, stripe_price_id, stripe_product_id, nickname, amount, currency_code, interval, now, now
        )
        .execute(&state.db)
        .await?;

        // Update product with new price ID
        let column = if interval == "month" { "monthly_price_id" } else { "yearly_price_id" };
        let query = format!("UPDATE products SET {} = ? WHERE id = ?", column);
        sqlx::query(&query)
            .bind(&id)
            .bind(product_id)
            .execute(&state.db)
            .await?;
    }

    Ok(())
}

async fn get_stripe_product(state: &AppState, product_id: &str) -> Result<Option<StripeProduct>, sqlx::Error> {
    sqlx::query_as::<_, StripeProduct>(
        "SELECT * FROM stripe_products WHERE product_id = ?"
    )
    .bind(product_id)
    .fetch_optional(&state.db)
    .await
}
