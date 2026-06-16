//! Member service - Business logic for member management.
//! Handles product reconciliation, subscription sync, and member status updates.

use crate::models::{AppState, Member};
use std::sync::Arc;
use std::collections::HashSet;
use serde_json::Value;
use sqlx::mysql::MySqlPool;

/// Reconciles product links for a member based on their active subscriptions.
/// Mirrors the logic in Ghost's MemberRepository.linkSubscription() product handling.
pub async fn link_member_product(state: &Arc<AppState>, member_id: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    eprintln!("[member_service] Reconciling products for member {}", member_id);

    // 1. Get all active subscriptions for the member
    let active_prices: Vec<String> = sqlx::query_scalar!(
        "SELECT s.stripe_price_id 
         FROM members_stripe_customers_subscriptions s
         INNER JOIN members_stripe_customers c ON s.customer_id = c.customer_id
         WHERE c.member_id = ? AND s.status IN ('active', 'trialing')",
        member_id
    )
    .fetch_all(&state.db)
    .await?;

    // 2. Map those prices to product IDs
    let mut active_product_ids = HashSet::new();
    for price_id in &active_prices {
        let product_id: Option<String> = sqlx::query_scalar(
            "SELECT sp.product_id 
             FROM stripe_prices p 
             JOIN stripe_products sp ON p.stripe_product_id = sp.stripe_product_id 
             WHERE p.stripe_price_id = ?"
        )
        .bind(price_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

        if let Some(pid) = product_id {
            active_product_ids.insert(pid);
        }
    }

    // 3. Find current products for the member (excluding comped ones with expiry_at)
    let current_product_links: Vec<String> = sqlx::query_scalar(
        "SELECT product_id FROM members_products WHERE member_id = ? AND expiry_at IS NULL"
    )
    .bind(member_id)
    .fetch_all(&state.db)
    .await?;

    let current_product_ids: HashSet<String> = current_product_links.into_iter().collect();

    // 4. Determine which products to add and which to remove
    let products_to_add: Vec<_> = active_product_ids.difference(&current_product_ids).cloned().collect();
    let products_to_remove: Vec<_> = current_product_ids.difference(&active_product_ids).cloned().collect();

    // 5. Execute changes and record events
    for product_id in &products_to_add {
        let id = crate::models::generate_object_id();
        sqlx::query(
            "INSERT INTO members_products (id, member_id, product_id, sort_order) VALUES (?, ?, ?, 0)"
        )
        .bind(&id)
        .bind(member_id)
        .bind(product_id)
        .execute(&state.db)
        .await?;

        // Record product event using the central service
        let _ = state.member_events_service.log_product_event(member_id, product_id, "added").await;

        eprintln!("[member_service] Added product link {} for member {}", product_id, member_id);
    }

    for product_id in &products_to_remove {
        sqlx::query(
            "DELETE FROM members_products WHERE member_id = ? AND product_id = ? AND expiry_at IS NULL"
        )
        .bind(member_id)
        .bind(product_id)
        .execute(&state.db)
        .await?;

        // Record product event using the central service
        let _ = state.member_events_service.log_product_event(member_id, product_id, "removed").await;

        eprintln!("[member_service] Removed product link {} for member {}", product_id, member_id);
    }

    Ok(())
}

/// Link or create a Cartanza customer record for a Ghost member.
pub async fn sync_cartanza_customer(
    state: &Arc<AppState>,
    member_id: &str,
    email: &str,
    name: Option<&str>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let existing = sqlx::query!(
        "SELECT id FROM cartanza_customers WHERE email = ? OR member_id = ?",
        email,
        member_id
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some(c) = existing {
        sqlx::query(
            "UPDATE cartanza_customers SET member_id = ?, updated_at = NOW() WHERE id = ?"
        )
        .bind(member_id)
        .bind(&c.id)
        .execute(&state.db)
        .await?;
    } else {
        let name_parts: Vec<&str> = name.unwrap_or("").split_whitespace().collect();
        let first_name = name_parts.first().cloned().unwrap_or("");
        let last_name = if name_parts.len() > 1 { name_parts[1..].join(" ") } else { "".to_string() };
        let customer_id = crate::models::generate_object_id();

        sqlx::query(
            "INSERT INTO cartanza_customers (id, member_id, email, first_name, last_name, status, created_at, updated_at, accepts_marketing, tax_exempt) 
             VALUES (?, ?, ?, ?, ?, 'active', NOW(), NOW(), 0, 0)"
        )
        .bind(&customer_id)
        .bind(member_id)
        .bind(email)
        .bind(first_name)
        .bind(&last_name)
        .execute(&state.db)
        .await?;
    }
    Ok(())
}

/// Sync a local subscription record from Stripe subscription data.
/// Updates ALL fields from the Stripe response to keep the DB in sync.
/// Mirrors the data mapping in Node.js linkSubscription().
pub async fn sync_subscription_from_stripe(
    state: &Arc<AppState>,
    stripe_sub: &Value,
    local_sub_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let status = stripe_sub["status"].as_str().unwrap_or("");
    let cancel_at_period_end = stripe_sub["cancel_at_period_end"].as_bool().unwrap_or(false);

    // Get price data from items
    let price_data = &stripe_sub["items"]["data"][0]["price"];
    let stripe_price_id = price_data["id"].as_str().unwrap_or("");
    let plan_nickname = price_data["nickname"].as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| price_data["recurring"]["interval"].as_str())
        .unwrap_or("");
    let plan_amount = price_data["unit_amount"].as_i64().unwrap_or(0) as i32;
    let plan_interval = price_data["recurring"]["interval"].as_str().unwrap_or("");
    let plan_currency = price_data["currency"].as_str().unwrap_or("");

    // Timestamps (Stripe returns unix seconds)
    let current_period_end = stripe_sub["current_period_end"].as_i64().unwrap_or(0);
    let start_date = stripe_sub["start_date"].as_i64().unwrap_or(0);
    let trial_start: Option<i64> = stripe_sub["trial_start"].as_i64();
    let trial_end: Option<i64> = stripe_sub["trial_end"].as_i64();

    // Cancellation reason from metadata
    let cancellation_reason = stripe_sub["metadata"]["cancellation_reason"]
        .as_str()
        .unwrap_or("");

    // Calculate MRR
    let mrr = calculate_mrr(plan_interval, plan_amount, status, cancel_at_period_end);

    // Convert optional trial timestamps to NaiveDateTime
    let trial_start_dt = trial_start.and_then(|ts| {
        chrono::DateTime::from_timestamp(ts, 0).map(|dt| dt.naive_utc())
    });
    let trial_end_dt = trial_end.and_then(|ts| {
        chrono::DateTime::from_timestamp(ts, 0).map(|dt| dt.naive_utc())
    });
    let period_end_dt = chrono::DateTime::from_timestamp(current_period_end, 0)
        .map(|dt| dt.naive_utc())
        .unwrap_or_else(|| chrono::Utc::now().naive_utc());
    let start_date_dt = chrono::DateTime::from_timestamp(start_date, 0)
        .map(|dt| dt.naive_utc())
        .unwrap_or_else(|| chrono::Utc::now().naive_utc());

    sqlx::query(
        "UPDATE members_stripe_customers_subscriptions SET 
         status = ?, cancel_at_period_end = ?, cancellation_reason = ?,
         stripe_price_id = ?, plan_id = ?,
         plan_nickname = ?, plan_amount = ?, plan_interval = ?, plan_currency = ?,
         current_period_end = ?, start_date = ?,
         trial_start_at = ?, trial_end_at = ?,
         mrr = ?,
         updated_at = NOW()
         WHERE id = ?"
    )
    .bind(status)
    .bind(if cancel_at_period_end { 1 } else { 0 })
    .bind(cancellation_reason)
    .bind(stripe_price_id)
    .bind(stripe_price_id) // plan_id = stripe_price_id
    .bind(plan_nickname)
    .bind(plan_amount)
    .bind(plan_interval)
    .bind(plan_currency)
    .bind(period_end_dt)
    .bind(start_date_dt)
    .bind(trial_start_dt)
    .bind(trial_end_dt)
    .bind(mrr)
    .bind(local_sub_id)
    .execute(&state.db)
    .await?;

    eprintln!("[member_service] Synced subscription {} from Stripe (status={}, price={})", local_sub_id, status, stripe_price_id);
    Ok(())
}

/// Update a member's status (free/paid/comped) based on their active subscriptions.
/// Records a members_status_events entry if the status changed.
pub async fn update_member_status(
    state: &Arc<AppState>,
    member_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Check if member has any active paid subscriptions
    let active_paid_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM members_stripe_customers_subscriptions s
         JOIN members_stripe_customers c ON s.customer_id = c.customer_id
         WHERE c.member_id = ? AND s.status IN ('active', 'trialing', 'past_due', 'unpaid')"
    )
    .bind(member_id)
    .fetch_one(&state.db)
    .await?;

    // Check if member has any comped products (products with expiry_at set)
    let comped_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM members_products 
         WHERE member_id = ? AND expiry_at IS NOT NULL"
    )
    .bind(member_id)
    .fetch_one(&state.db)
    .await?;

    let new_status = if active_paid_count > 0 {
        "paid"
    } else if comped_count > 0 {
        "comped"
    } else {
        "free"
    };

    // Get current status
    let current_status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM members WHERE id = ?"
    )
    .bind(member_id)
    .fetch_optional(&state.db)
    .await?;

    let current_status = current_status.unwrap_or_default();

    if current_status != new_status {
        sqlx::query("UPDATE members SET status = ? WHERE id = ?")
            .bind(new_status)
            .bind(member_id)
            .execute(&state.db)
            .await?;

        // Record status change event using the central service
        let _ = state.member_events_service.log_status_event(member_id, Some(&current_status), new_status).await;

        eprintln!("[member_service] Updated member {} status: {} -> {}", member_id, current_status, new_status);
    }

    Ok(())
}

/// Calculate Monthly Recurring Revenue.
/// Mirrors Node.js getMRR().
pub fn calculate_mrr(interval: &str, amount: i32, status: &str, cancel_at_period_end: bool) -> i32 {
    if status == "trialing" || status == "incomplete" || status == "incomplete_expired" || status == "canceled" {
        return 0;
    }
    if cancel_at_period_end {
        return 0;
    }
    match interval {
        "year" => amount / 12,
        "month" => amount,
        "week" => amount * 4,
        "day" => amount * 30,
        _ => 0,
    }
}

pub struct AdminMemberService {
    db: MySqlPool,
}

impl AdminMemberService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_members(&self, limit: i32) -> Result<Vec<Member>, sqlx::Error> {
        sqlx::query_as::<_, Member>(
            "SELECT id, uuid, email, name, status, created_at FROM members ORDER BY created_at DESC LIMIT ?"
        )
        .bind(limit)
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_all_members(&self) -> Result<Vec<Member>, sqlx::Error> {
        sqlx::query_as::<_, Member>(
            "SELECT id, uuid, email, name, status, created_at FROM members"
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_member_by_id(&self, id: &str) -> Result<Option<Member>, sqlx::Error> {
        sqlx::query_as::<_, Member>(
            "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ?"
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_member_by_id_raw(&self, id: &str) -> Result<Option<Member>, sqlx::Error> {
        sqlx::query_as::<_, Member>(
            "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ?"
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await
    }

    pub async fn create_member(&self, name: Option<String>, email: String, status: String) -> Result<String, sqlx::Error> {
        let id = crate::models::generate_object_id();
        let uuid = uuid::Uuid::new_v4().to_string();

        sqlx::query!(
            r#"
            INSERT INTO members (id, uuid, name, email, status, created_at, created_by)
            VALUES (?, ?, ?, ?, ?, NOW(), '1')
            "#,
            id, uuid, name, email, status
        )
        .execute(&self.db)
        .await?;

        Ok(id)
    }

    pub async fn update_member(&self, id: &str, name: Option<String>, email: String, status: String) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            UPDATE members 
            SET name = ?, email = ?, status = ?
            WHERE id = ?
            "#,
            name, email, status, id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn delete_member(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM members WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }
}

