//! Direct Stripe API helpers using reqwest.
//! Used for subscription management operations where async-stripe crate types
//! cause compatibility issues with our crate feature configuration.

use serde_json::Value;
use std::sync::LazyLock;
use std::time::Duration;

const STRIPE_API_BASE: &str = "https://api.stripe.com/v1";

/// Shared pooled HTTP client for all Stripe API requests (reuses TLS sessions & HTTP/2 connections)
static STRIPE_HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(8)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

/// Generic Stripe REST API POST call (form-encoded) using reqwest + rustls
pub async fn post(
    secret_key: &str,
    path: &str,
    params: &[(String, String)],
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let url = format!("{}{}", STRIPE_API_BASE, path);
    let resp = STRIPE_HTTP_CLIENT
        .post(&url)
        .basic_auth(secret_key, None::<&str>)
        .form(params)
        .send()
        .await?;

    let body: Value = resp.json().await?;
    if let Some(err) = body.get("error") {
        let msg = err["message"].as_str().unwrap_or("Unknown Stripe error");
        return Err(format!("Stripe API error: {}", msg).into());
    }
    Ok(body)
}

/// Generic Stripe REST API GET call using reqwest + rustls
pub async fn get(
    secret_key: &str,
    path: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let url = format!("{}{}", STRIPE_API_BASE, path);
    let resp = STRIPE_HTTP_CLIENT
        .get(&url)
        .basic_auth(secret_key, None::<&str>)
        .send()
        .await?;

    let body: Value = resp.json().await?;
    if let Some(err) = body.get("error") {
        let msg = err["message"].as_str().unwrap_or("Unknown Stripe error");
        return Err(format!("Stripe API error: {}", msg).into());
    }
    Ok(body)
}

/// Generic Stripe API POST (update) call
pub async fn update_subscription(
    secret_key: &str,
    subscription_id: &str,
    params: Vec<(&str, String)>,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let url = format!("{}/subscriptions/{}", STRIPE_API_BASE, subscription_id);
    let resp = STRIPE_HTTP_CLIENT
        .post(&url)
        .basic_auth(secret_key, None::<&str>)
        .form(&params)
        .send()
        .await?;

    let body: Value = resp.json().await?;

    if let Some(err) = body.get("error") {
        let msg = err["message"].as_str().unwrap_or("Unknown Stripe error");
        return Err(format!("Stripe API error: {}", msg).into());
    }
    Ok(body)
}

/// Retrieve a subscription from Stripe
pub async fn get_subscription(
    secret_key: &str,
    subscription_id: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let url = format!("{}/subscriptions/{}", STRIPE_API_BASE, subscription_id);
    let resp = STRIPE_HTTP_CLIENT
        .get(&url)
        .basic_auth(secret_key, None::<&str>)
        .send()
        .await?;

    let body: Value = resp.json().await?;
    if let Some(err) = body.get("error") {
        let msg = err["message"].as_str().unwrap_or("Unknown Stripe error");
        return Err(format!("Stripe API error: {}", msg).into());
    }
    Ok(body)
}

/// Retrieve a checkout session from Stripe
pub async fn get_checkout_session(
    secret_key: &str,
    session_id: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let url = format!("{}/checkout/sessions/{}", STRIPE_API_BASE, session_id);
    let resp = STRIPE_HTTP_CLIENT
        .get(&url)
        .basic_auth(secret_key, None::<&str>)
        .send()
        .await?;

    let body: Value = resp.json().await?;
    if let Some(err) = body.get("error") {
        let msg = err["message"].as_str().unwrap_or("Unknown Stripe error");
        return Err(format!("Stripe API error: {}", msg).into());
    }
    Ok(body)
}

/// Immediately cancel (delete) a subscription in Stripe
pub async fn cancel_subscription(
    secret_key: &str,
    subscription_id: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let url = format!("{}/subscriptions/{}", STRIPE_API_BASE, subscription_id);
    let resp = STRIPE_HTTP_CLIENT
        .delete(&url)
        .basic_auth(secret_key, None::<&str>)
        .send()
        .await?;

    let body: Value = resp.json().await?;
    if let Some(err) = body.get("error") {
        let msg = err["message"].as_str().unwrap_or("Unknown Stripe error");
        return Err(format!("Stripe API error: {}", msg).into());
    }
    Ok(body)
}

/// Cancel subscription at period end with reason stored in Stripe metadata.
/// Mirrors Node.js: cancelSubscriptionAtPeriodEnd(id, reason)
pub async fn cancel_at_period_end(
    secret_key: &str,
    subscription_id: &str,
    reason: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    update_subscription(secret_key, subscription_id, vec![
        ("cancel_at_period_end", "true".to_string()),
        ("metadata[cancellation_reason]", reason.to_string()),
    ]).await
}

/// Continue subscription at period end (un-cancel) and clear cancellation metadata.
/// Mirrors Node.js: continueSubscriptionAtPeriodEnd(id)
pub async fn continue_at_period_end(
    secret_key: &str,
    subscription_id: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    update_subscription(secret_key, subscription_id, vec![
        ("cancel_at_period_end", "false".to_string()),
        ("metadata[cancellation_reason]", "".to_string()),
    ]).await
}

/// Update subscription item price with proration.
/// Also resets cancel_at_period_end and clears cancellation metadata.
/// Mirrors Node.js: updateSubscriptionItemPrice(subscriptionId, id, price)
pub async fn update_item_price(
    secret_key: &str,
    subscription_id: &str,
    item_id: &str,
    new_price_id: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    update_subscription(secret_key, subscription_id, vec![
        ("items[0][id]", item_id.to_string()),
        ("items[0][price]", new_price_id.to_string()),
        ("proration_behavior", "always_invoice".to_string()),
        ("cancel_at_period_end", "false".to_string()),
        ("metadata[cancellation_reason]", "".to_string()),
    ]).await
}

/// Remove coupon from subscription.
/// Mirrors Node.js: removeCouponFromSubscription(id)
pub async fn remove_coupon(
    secret_key: &str,
    subscription_id: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    update_subscription(secret_key, subscription_id, vec![
        ("coupon", "".to_string()),
    ]).await
}

/// Cancel trial immediately by setting trial_end to 'now'.
/// Mirrors Node.js: cancelSubscriptionTrial(id)
pub async fn cancel_trial(
    secret_key: &str,
    subscription_id: &str,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    update_subscription(secret_key, subscription_id, vec![
        ("trial_end", "now".to_string()),
    ]).await
}
