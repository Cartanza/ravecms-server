//! Checkout Stripe service.
//!
//! Handles Stripe payment integration for checkout.

use crate::models::*;
use std::str::FromStr;
use stripe::{Client, Currency, CreatePaymentIntent, PaymentIntent, PaymentIntentId};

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
    let client = Client::new(secret_key);

    let mut stripe_client_secret = String::new();
    let mut stripe_payment_intent_id = String::new();

    if let Some(existing_id) = &order.stripe_payment_intent {
        if let Ok(id) = PaymentIntentId::from_str(existing_id) {
            match PaymentIntent::retrieve(&client, &id, &[]).await {
                Ok(pi) => {
                    stripe_client_secret = pi.client_secret.unwrap_or_default();
                    stripe_payment_intent_id = pi.id.as_str().to_string();
                }
                Err(_) => {}
            }
        }
    }

    if stripe_client_secret.is_empty() {
        let amount = order.total_price as i64;
        let currency_code = order
            .currency
            .get("iso_code")
            .and_then(|v| v.as_str())
            .unwrap_or("USD");
        let currency =
            std::str::FromStr::from_str(currency_code).unwrap_or(Currency::USD);

        let mut create_params = CreatePaymentIntent::new(amount, currency);
        create_params.payment_method_types = Some(vec!["card".to_string()]);
        let mut metadata = std::collections::HashMap::new();
        metadata.insert("order_id".to_string(), order.id.clone());
        if let Some(code) = affiliate_code {
            metadata.insert("affiliate_code".to_string(), code);
        }
        create_params.metadata = Some(metadata);

        match PaymentIntent::create(&client, create_params).await {
            Ok(pi) => {
                stripe_client_secret = pi.client_secret.unwrap_or_default();
                stripe_payment_intent_id = pi.id.as_str().to_string();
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
    let client = Client::new(secret_key);

    let id = PaymentIntentId::from_str(payment_intent_id)?;
    let pi = PaymentIntent::retrieve(&client, &id, &["latest_charge"]).await?;

    if let Some(charge_id) = pi.latest_charge {
        let charge_id_str = match charge_id {
            stripe::Expandable::Id(id) => id.to_string(),
            stripe::Expandable::Object(c) => c.id.to_string(),
        };

        let mut refund_params = stripe::CreateRefund::default();
        refund_params.charge = Some(stripe::ChargeId::from_str(&charge_id_str)?);
        if let Some(amt) = amount {
            refund_params.amount = Some(amt);
        }

        let refund = stripe::Refund::create(&client, refund_params).await?;
        return Ok(refund.amount as i64);
    }

    Err(anyhow::anyhow!("No charge found for payment intent"))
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
    let client = Client::new(secret_key);

    let id = PaymentIntentId::from_str(payment_intent_id)?;
    let cancel_params = stripe::CancelPaymentIntent::default();
    // Default reason is usually fine, or we can specify .cancellation_reason = Some(stripe::PaymentIntentCancellationReason::RequestedByCustomer);
    
    PaymentIntent::cancel(&client, &id, cancel_params).await?;
    Ok(())
}
