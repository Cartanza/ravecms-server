//! Stripe synchronization service.
//! 
//! Two-way sync between Ghost tiers and Stripe products/prices:
//! - Creates Stripe products when tiers are added
//! - Updates Stripe prices when tier pricing changes
//! - Syncs product metadata and descriptions

use crate::models::{AppState, Tier, StripeProduct, StripePrice};
use stripe::{Client, ProductId, CreateProduct, CreatePrice, Currency, UpdateProduct, Metadata, IdOrCreate, CreatePriceRecurringInterval};
use std::str::FromStr;
use uuid::Uuid;
use chrono::Utc;

pub async fn sync_tier_to_stripe(state: &AppState, tier: &Tier) -> Result<(), Box<dyn std::error::Error>> {
    let secret_key = state.settings.get_string("stripe_secret_key").await?.or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok());

    let secret_key = match secret_key {
        Some(k) if !k.is_empty() => k,
        _ => return Ok(()), // Stripe not configured, skip sync
    };

    let client = Client::new(secret_key);

    // 1. Find or create Stripe Product
    let stripe_product_id = match get_stripe_product(state, &tier.id).await? {
        Some(sp) => {
            // Update product name if changed
            let mut update = UpdateProduct::new();
            update.name = Some(&tier.name);
            let id = ProductId::from_str(&sp.stripe_product_id)?;
            stripe::Product::update(&client, &id, update).await?;
            sp.stripe_product_id
        },
        None => {
            let mut create_params = CreateProduct::new(&tier.name);
            let mut metadata = Metadata::new();
            metadata.insert("product_id".to_string(), tier.id.clone());
            create_params.metadata = Some(metadata);
            
            let sp = stripe::Product::create(&client, create_params).await?;
            let stripe_product_id = sp.id.as_str().to_string();
            
            let id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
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
        sync_price(state, &client, &tier.id, &stripe_product_id, amount, currency_code, "month", &tier.monthly_price_id).await?;
    }

    // 3. Sync Yearly Price
    if let (Some(amount), Some(currency_code)) = (tier.yearly_price, &tier.currency) {
        sync_price(state, &client, &tier.id, &stripe_product_id, amount, currency_code, "year", &tier.yearly_price_id).await?;
    }

    Ok(())
}

async fn sync_price(
    state: &AppState,
    client: &Client,
    product_id: &str,
    stripe_product_id: &str,
    amount: u32,
    currency_code: &str,
    interval: &str,
    current_price_id: &Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let currency = currency_code.parse::<Currency>().unwrap_or(Currency::USD);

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
        let mut create_params = CreatePrice::new(currency);
        create_params.unit_amount = Some(amount as i64);
        let pid = ProductId::from_str(stripe_product_id)?;
        create_params.product = Some(IdOrCreate::Id(&pid));
        
        let mut recurring = stripe::CreatePriceRecurring::default();
        recurring.interval = match interval {
            "month" => CreatePriceRecurringInterval::Month,
            "year" => CreatePriceRecurringInterval::Year,
            _ => CreatePriceRecurringInterval::Month,
        };
        recurring.interval_count = Some(1);
        create_params.recurring = Some(recurring);
        create_params.nickname = Some(if interval == "month" { "Monthly" } else { "Yearly" });

        let sp = stripe::Price::create(client, create_params).await?;
        let stripe_price_id = sp.id.as_str().to_string();
        
        let id = Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
        let now = Utc::now().naive_utc();
        sqlx::query!(
            "INSERT INTO stripe_prices (id, stripe_price_id, stripe_product_id, active, nickname, amount, currency, type, `interval`, created_at, updated_at) VALUES (?, ?, ?, 1, ?, ?, ?, 'recurring', ?, ?, ?)",
            id, stripe_price_id, stripe_product_id, if interval == "month" { "Monthly" } else { "Yearly" }, amount, currency_code, interval, now, now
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
