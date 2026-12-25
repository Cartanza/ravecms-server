//! Checkout Stripe service.
//!
//! Handles Stripe payment integration for checkout.

use crate::models::*;
use crate::services::stripe_api;

pub async fn is_stripe_enabled(state: &AppState) -> bool {
    let p_key = state
        .settings
        .get_string("stripe_publishable_key")
        .await
        .unwrap_or(None)
        .or_else(|| std::env::var("stripe_publishable_key").ok())
        .or_else(|| std::env::var("STRIPE_PUBLISHABLE_KEY").ok());

    let s_key = state
        .settings
        .get_string("stripe_secret_key")
        .await
        .unwrap_or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok());

    if let (Some(pk), Some(sk)) = (p_key, s_key) {
        if !pk.is_empty() && !sk.is_empty() {
            return true;
        }
    }
    false
}

pub async fn get_or_create_payment_intent(
    state: &AppState,
    order: &mut FullOrder,
    affiliate_code: Option<String>,
) -> Option<(String, String)> {
    let secret_key = state
        .settings
        .get_string("stripe_secret_key")
        .await
        .unwrap_or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok())
        .unwrap_or_default();

    let mut stripe_client_secret = String::new();
    let mut stripe_payment_intent_id = String::new();

    let expected_amount = order.total_price as i64;

    if let Some(existing_id) = &order.stripe_payment_intent {
        if let Ok(pi) = stripe_api::get(&secret_key, &format!("/payment_intents/{}", existing_id)).await {
            let pi_amount = pi["amount"].as_i64().unwrap_or(0);
            if pi_amount != expected_amount && expected_amount > 0 {
                let params = vec![("amount".to_string(), expected_amount.to_string())];
                match stripe_api::post(&secret_key, &format!("/payment_intents/{}", existing_id), &params).await {
                    Ok(updated_pi) => {
                        stripe_client_secret = updated_pi["client_secret"].as_str().unwrap_or_default().to_string();
                        stripe_payment_intent_id = updated_pi["id"].as_str().unwrap_or_default().to_string();
                    }
                    Err(e) => {
                        tracing::warn!(error = ?e, "Failed to update existing PaymentIntent amount; creating new one");
                    }
                }
            } else if pi_amount == expected_amount {
                stripe_client_secret = pi["client_secret"].as_str().unwrap_or_default().to_string();
                stripe_payment_intent_id = pi["id"].as_str().unwrap_or_default().to_string();
            }
        }
    }

    if stripe_client_secret.is_empty() {
        let amount = order.total_price as i64;
        let currency_code = order
            .currency
            .get("iso_code")
            .and_then(|v| v.as_str())
            .unwrap_or("usd")
            .to_lowercase();

        let mut params = vec![
            ("amount".to_string(), amount.to_string()),
            ("currency".to_string(), currency_code),
            ("payment_method_types[0]".to_string(), "card".to_string()),
            ("metadata[order_id]".to_string(), order.id.clone()),
        ];
        if let Some(code) = affiliate_code {
            params.push(("metadata[affiliate_code]".to_string(), code));
        }

        match stripe_api::post(&secret_key, "/payment_intents", &params).await {
            Ok(pi) => {
                stripe_client_secret = pi["client_secret"].as_str().unwrap_or_default().to_string();
                stripe_payment_intent_id = pi["id"].as_str().unwrap_or_default().to_string();
            }
            Err(_) => {
                return None;
            }
        }
    }

    if !stripe_client_secret.is_empty() {
        order.stripe_client_secret = Some(stripe_client_secret.clone());
        order.stripe_payment_intent = Some(stripe_payment_intent_id.clone());
        order.financial_status = "created".into();

        let _ = sqlx::query!("UPDATE cartanza_orders SET stripe_client_secret = ?, stripe_payment_intent = ?, financial_status = 'created' WHERE id = ?", stripe_client_secret, stripe_payment_intent_id, order.id).execute(&state.db).await;
        
        Some((stripe_client_secret, stripe_payment_intent_id))
    } else {
        None
    }
}

pub async fn refund_payment(state: &AppState, payment_intent_id: &str, amount: Option<i64>) -> anyhow::Result<i64> {
    let secret_key = state
        .settings
        .get_string("stripe_secret_key")
        .await
        .unwrap_or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok())
        .unwrap_or_default();

    let mut params = vec![("payment_intent".to_string(), payment_intent_id.to_string())];
    if let Some(amt) = amount {
        params.push(("amount".to_string(), amt.to_string()));
    }

    let refund = stripe_api::post(&secret_key, "/refunds", &params)
        .await
        .map_err(|e| anyhow::anyhow!("{}", e))?;

    Ok(refund["amount"].as_i64().unwrap_or(0))
}

pub async fn cancel_payment(state: &AppState, payment_intent_id: &str) -> anyhow::Result<()> {
    let secret_key = state
        .settings
        .get_string("stripe_secret_key")
        .await
        .unwrap_or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok())
        .unwrap_or_default();

    stripe_api::post(&secret_key, &format!("/payment_intents/{}/cancel", payment_intent_id), &[])
        .await
        .map_err(|e| anyhow::anyhow!("{}", e))?;
    Ok(())
}
