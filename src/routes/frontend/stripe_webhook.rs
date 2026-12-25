//! Stripe webhook route - Payment events.
//! 
//! Handles Stripe webhook events for subscription management:
//! - Payment succeeded/failed
//! - Subscription created/updated/cancelled
//! - Invoice events

use crate::models::*;
use axum::{
    body::Bytes,
    extract::State as AxumState,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use serde_json::{json, Value};
use std::sync::Arc;
use tracing;
use crate::services::fulfillment::fulfill_order;

pub async fn stripe_webhook(
    AxumState(state): AxumState<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let _signature = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let webhook_secret = state.settings.get_string("members_stripe_webhook_secret").await
        .ok()
        .flatten()
        .unwrap_or_else(|| std::env::var("members_stripe_webhook_secret").unwrap_or_default());

    if webhook_secret.is_empty() {
        tracing::error!("Stripe webhook secret not configured - key 'members_stripe_webhook_secret' not found in settings");
        return (StatusCode::BAD_REQUEST, "Webhook secret not configured").into_response();
    }

    let payload = match std::str::from_utf8(&body) {
        Ok(p) => p,
        Err(_) => return (StatusCode::BAD_REQUEST, "Invalid payload").into_response(),
    };

    // Verify signature BEFORE parsing JSON (prevents unauthenticated JSON parsing DoS)
    let sig = match headers.get("stripe-signature") {
        Some(s) => s.to_str().unwrap_or(""),
        None => "",
    };

    if !verify_signature(payload, sig, &webhook_secret) {
        tracing::warn!("Webhook signature verification failed");
        return (StatusCode::BAD_REQUEST, "Invalid signature").into_response();
    }

    let event: Value = match serde_json::from_str(payload) {
        Ok(e) => e,
        Err(e) => {
            tracing::error!(error = %e, "Failed to parse webhook payload");
            return (StatusCode::BAD_REQUEST, "Invalid JSON").into_response();
        }
    };

    let result = handle_stripe_event(&state, event).await;

    match result {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Error handling stripe event");
            (StatusCode::INTERNAL_SERVER_ERROR, "Error processing event").into_response()
        }
    }
}

fn verify_signature(payload: &str, signature: &str, secret: &str) -> bool {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    type HmacSha256 = Hmac<Sha256>;

    if secret.is_empty() || signature.is_empty() {
        return false;
    }

    let timestamp_str = match signature
        .split(',')
        .find(|p| p.starts_with("t="))
        .and_then(|p| p.get(2..))
    {
        Some(t) if !t.is_empty() => t,
        _ => return false,
    };

    // Enforce 5-minute replay tolerance window on Stripe timestamp
    let timestamp: i64 = match timestamp_str.parse() {
        Ok(t) => t,
        Err(_) => return false,
    };
    let now = chrono::Utc::now().timestamp();
    if (now - timestamp).abs() > 300 {
        tracing::warn!("Stripe webhook timestamp outside 300s tolerance window");
        return false;
    }

    let signed_payload = format!("{}.{}", timestamp_str, payload);

    // Check all v1= signatures using constant-time MAC verification (supports key rotation)
    for part in signature.split(',') {
        if let Some(hex_sig) = part.strip_prefix("v1=") {
            if let Ok(sig_bytes) = data_encoding::HEXLOWER_PERMISSIVE.decode(hex_sig.as_bytes()) {
                let mut mac = match HmacSha256::new_from_slice(secret.as_bytes()) {
                    Ok(m) => m,
                    Err(_) => return false,
                };
                mac.update(signed_payload.as_bytes());
                if mac.verify_slice(&sig_bytes).is_ok() {
                    return true;
                }
            }
        }
    }

    false
}

async fn handle_stripe_event(state: &Arc<AppState>, event: Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let event_type = event.get("type")
        .and_then(|t| t.as_str())
        .unwrap_or("");

    let data = event.get("data")
        .and_then(|d| d.get("object"))
        .cloned()
        .unwrap_or(json!({}));

    tracing::info!("Handling Stripe event: type={}, data={}", event_type, data);

    match event_type {
        "payment_intent.succeeded" => {
            handle_payment_intent_succeeded(state, &data).await?;
        },
        "payment_intent.canceled" => {
            handle_payment_intent_canceled(state, &data).await?;
        },
        "payment_intent.payment_failed" => {
            handle_payment_intent_failed(state, &data).await?;
        },
        "charge.succeeded" => {
            handle_charge_succeeded(state, &data).await?;
        },
        "charge.refunded" => {
            handle_charge_refunded(state, &data).await?;
        },
        "customer.subscription.created" => {
            tracing::info!("Received customer.subscription.created event");
            handle_subscription_created(state, &data).await?;
            handle_subscription_event(state, &data).await?;
        },
        "customer.subscription.updated" => {
            tracing::info!("Received customer.subscription.updated event");
            handle_subscription_event(state, &data).await?;
        },
        "customer.subscription.deleted" => {
            handle_subscription_deleted(state, &data).await?;
            handle_subscription_event(state, &data).await?;
        },
        "invoice.payment_succeeded" => {
            handle_invoice_payment_succeeded(state, &data).await?;
        },
        "payment_intent.created" => {
            handle_payment_intent_created(state, &data).await?;
        },
        "checkout.session.completed" => {
            tracing::info!("Received checkout.session.completed event");
            handle_checkout_session_completed(state, &data).await?;
        },
        "payment_method.attached" 
        | "customer.created" 
        | "customer.updated" 
        | "checkout.session.expired"
        | "invoice.created"
        | "invoice.finalized"
        | "invoice.updated"
        | "invoice.paid"
        | "invoice_payment.paid" => {
            // These event types are received but don't require explicit handling yet
            tracing::debug!(event_type, "Received event type, no handling needed");
        },
        _ => {
            tracing::warn!(event_type, "Unhandled event type");
        }
    }
    Ok(())
}

async fn handle_payment_intent_succeeded(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let order_id = data.get("metadata")
        .and_then(|m| m.get("order_id"))
        .and_then(|o| o.as_str())
        .unwrap_or("")
        .to_string();

    if order_id.is_empty() {
        return Ok(());
    }

    // Verify paid amount matches expected order total before marking succeeded
    let paid_amount = data.get("amount_received")
        .or_else(|| data.get("amount"))
        .and_then(|a| a.as_i64())
        .unwrap_or(0);
    let expected_total: Option<(i64,)> = sqlx::query_as("SELECT total_price FROM cartanza_orders WHERE id = ?")
        .bind(&order_id)
        .fetch_optional(&state.db)
        .await?;
    match expected_total {
        Some((expected,)) if paid_amount >= expected && expected >= 0 => {}
        Some((expected,)) => {
            tracing::error!(
                order_id = %order_id,
                paid_amount,
                expected_total = expected,
                "Stripe payment_intent.succeeded amount mismatch; refusing to mark order succeeded"
            );
            return Ok(());
        }
        None => return Ok(()),
    }

    let update_res = sqlx::query(
        "UPDATE cartanza_orders SET financial_status = 'succeeded', updated_at = NOW() WHERE id = ? AND COALESCE(financial_status, '') != 'succeeded'"
    )
    .bind(&order_id)
    .execute(&state.db)
    .await?;

    // Atomically increment discount usage count exactly once when the order transitions to succeeded
    if update_res.rows_affected() == 1 {
        let _ = sqlx::query(
            "UPDATE cartanza_discounts SET uses = uses + 1 \
             WHERE code IN (SELECT title FROM cartanza_order_discount_applications WHERE orders_id = ? AND type = 'discount_code')"
        )
        .bind(&order_id)
        .execute(&state.db)
        .await;
    }

    // Note: POD fulfillment is triggered in handle_charge_succeeded to ensure 
    // all payment and billing info is fully recorded first.

    let order = get_order_with_relations(state, &order_id).await;
    
    if let Some(order_data) = order {
        if let Some(ref customer) = order_data.customer {
            let customer_email = customer.email.as_ref().map(|e| e.as_str()).unwrap_or("");
            
            let order_json = build_order_json(&order_data);
            
            let customer_data = json!({
                "name": customer.name.clone().unwrap_or_default(),
                "email": customer_email,
            });

            let mut email_data = get_email_site_data(state).await;
            if let Some(obj) = email_data.as_object_mut() {
                obj.insert("order".to_string(), order_json);
                obj.insert("customer".to_string(), customer_data);
            }

            let hbs = state.hbs.read().await;
            
            if let Ok(html) = hbs.render("emails/order_confirmation", &email_data) {
                let subject = "Thank you for your purchase!";
                let _ = state.mailer.send_email(customer_email, &subject, &html).await;
            }

            let support_email = email_data.get("supportAddress").and_then(|s| s.as_str()).filter(|s| !s.is_empty());
            if let Some(support) = support_email {
                if let Ok(html) = hbs.render("emails/order_new", &email_data) {
                    let subject = "You have received a new order!";
                    let _ = state.mailer.send_email(support, subject, &html).await;
                }
            }
        }
    }

    Ok(())
}



async fn handle_payment_intent_canceled(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let order_id = data.get("metadata")
        .and_then(|m| m.get("order_id"))
        .and_then(|o| o.as_str())
        .unwrap_or("")
        .to_string();

    if order_id.is_empty() {
        return Ok(());
    }

    // Extract total_refunded_amount from charges data (mirrors Node.js behavior)
    let total_refunded = data.get("charges")
        .and_then(|c| c.get("data"))
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .and_then(|charge| charge.get("amount_refunded"))
        .and_then(|a| a.as_i64())
        .unwrap_or(0);

    sqlx::query("UPDATE cartanza_orders SET financial_status = 'canceled', total_refunded_amount = ?, updated_at = NOW() WHERE id = ?")
        .bind(total_refunded)
        .bind(&order_id)
        .execute(&state.db)
        .await?;

    let order = get_order_with_relations(state, &order_id).await;
    
    if let Some(order_data) = order {
        if let Some(ref customer) = order_data.customer {
            let customer_email = customer.email.as_ref().map(|e| e.as_str()).unwrap_or("");
            
            let order_json = build_order_json(&order_data);
            
            let customer_data = json!({
                "name": customer.name.clone().unwrap_or_default(),
                "email": customer_email,
            });

            let mut email_data = get_email_site_data(state).await;
            if let Some(obj) = email_data.as_object_mut() {
                obj.insert("order".to_string(), order_json);
                obj.insert("customer".to_string(), customer_data);
            }

            let hbs = state.hbs.read().await;
            
            if let Ok(html) = hbs.render("emails/order_cancelled", &email_data) {
                let subject = "Your order has been canceled";
                let _ = send_email(state, customer_email, subject, &html).await;
            }
        }
    }

    Ok(())
}



async fn handle_payment_intent_failed(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let order_id = data.get("metadata")
        .and_then(|m| m.get("order_id"))
        .and_then(|o| o.as_str())
        .unwrap_or("")
        .to_string();

    if order_id.is_empty() {
        return Ok(());
    }

    sqlx::query("UPDATE cartanza_orders SET financial_status = 'payment_failed', updated_at = NOW() WHERE id = ?")
        .bind(&order_id)
        .execute(&state.db)
        .await?;

    Ok(())
}

async fn handle_charge_succeeded(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let order_id = data.get("metadata")
        .and_then(|m| m.get("order_id"))
        .and_then(|o| o.as_str())
        .unwrap_or("")
        .to_string();
    
    if order_id.is_empty() {
        return Ok(());
    }

    tracing::info!(order_id = %order_id, "Recording charge for order");

    let empty_json = json!({});
    let billing_details = data.get("billing_details").unwrap_or(&empty_json);
    let name = billing_details.get("name")
        .and_then(|n| n.as_str())
        .unwrap_or("");
    let (first_name, last_name) = split_name(name);
    
    let empty_json = json!({});
    let address = billing_details.get("address").unwrap_or(&empty_json);
    let address1 = address.get("line1").and_then(|a| a.as_str()).unwrap_or("");
    let address2 = address.get("line2").and_then(|a| a.as_str()).unwrap_or("");
    let city = address.get("city").and_then(|a| a.as_str()).unwrap_or("");
    let state_code = address.get("state").and_then(|a| a.as_str()).unwrap_or("");
    let country = address.get("country").and_then(|a| a.as_str()).unwrap_or("");
    let postal_code = address.get("postal_code").and_then(|a| a.as_str()).unwrap_or("");

    let charge_id = data.get("id").and_then(|i| i.as_str()).unwrap_or("");
    let amount = data.get("amount").and_then(|a| a.as_i64()).unwrap_or(0);
    let amount_refunded = data.get("amount_refunded").and_then(|a| a.as_i64()).unwrap_or(0);
    let currency = data.get("currency").and_then(|c| c.as_str()).unwrap_or("");

    // Verify charged amount matches expected order total before recording payment or triggering fulfillment
    let expected_total: Option<(i64,)> = sqlx::query_as("SELECT total_price FROM cartanza_orders WHERE id = ?")
        .bind(&order_id)
        .fetch_optional(&state.db)
        .await?;
    match expected_total {
        Some((expected,)) if amount >= expected && expected >= 0 => {}
        Some((expected,)) => {
            tracing::error!(
                order_id = %order_id,
                charge_amount = amount,
                expected_total = expected,
                "Stripe charge.succeeded amount mismatch; refusing to mark order succeeded"
            );
            return Ok(());
        }
        None => return Ok(()),
    }

    // --- Transaction: billing address + order charges update ---
    let mut tx = state.db.begin().await.map_err(|e| {
        tracing::error!(error = %e, order_id = %order_id, "Failed to start transaction for charge");
        e
    })?;

    sqlx::query(
        "INSERT INTO cartanza_order_addresses (id, orders_id, first_name, last_name, address1, address2, city, state, country, zip, type, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'billing', NOW())"
    )
    .bind(crate::models::generate_object_id())
    .bind(&order_id)
    .bind(&first_name)
    .bind(&last_name)
    .bind(&address1)
    .bind(&address2)
    .bind(&city)
    .bind(&state_code)
    .bind(&country)
    .bind(&postal_code)
    .execute(&mut *tx)
    .await
    .map_err(|e| {
        tracing::error!(error = %e, order_id = %order_id, "Failed to insert billing address");
        e
    })?;

    tracing::info!(order_id = %order_id, "Billing address saved");

    let charge_json = json!({
        "id": charge_id,
        "amount": amount,
        "amount_refunded": amount_refunded,
        "currency": currency,
        "status": "succeeded",
    });

    sqlx::query("UPDATE cartanza_orders SET charges = ?, total_refunded_amount = ?, financial_status = 'succeeded', updated_at = NOW() WHERE id = ?")
        .bind(charge_json.to_string())
        .bind(amount_refunded)
        .bind(&order_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, order_id = %order_id, "Failed to update order charges");
            e
        })?;

    tx.commit().await.map_err(|e| {
        tracing::error!(error = %e, order_id = %order_id, "Failed to commit charge transaction");
        e
    })?;

    tracing::info!(order_id = %order_id, charge_id = %charge_id, amount = amount, "Charge recorded successfully");
    
    // Trigger POD Fulfillment
    if let Err(e) = fulfill_order(state, &order_id).await {
        tracing::error!("Failed to trigger POD fulfillment for order {}: {:?}", order_id, e);
    }

    // Handle affiliate conversion during charge recording
    let affiliate_code = data.get("metadata")
        .and_then(|m| m.get("affiliate_code"))
        .and_then(|a| a.as_str())
        .unwrap_or("");

    if !affiliate_code.is_empty() {
        if let Some(order_data) = get_order_with_relations(state, &order_id).await {
            tracing::info!(order_id, affiliate_code, amount = order_data.subtotal_price, "Recording affiliate conversion for charge");
            handle_affiliate_conversion(state, None, Some(&order_id), affiliate_code, order_data.subtotal_price).await;
        } else {
            tracing::warn!(order_id, "Order not found for affiliate conversion during charge lookup");
        }
    }
    // --- End transaction ---

    // Log payment event (outside tx — event logging is best-effort)
    let member_row = sqlx::query!(
        "SELECT m.id FROM members m
         JOIN cartanza_customers c ON m.id = c.member_id
         JOIN cartanza_orders o ON c.id = o.customers_id
         WHERE o.id = ?",
        order_id
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some(m) = member_row {
        let _ = state.member_events_service.log_payment_event(&m.id, amount as i32, currency, "stripe").await;
    }

    Ok(())
}

async fn handle_charge_refunded(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let order_id = data.get("metadata")
        .and_then(|m| m.get("order_id"))
        .and_then(|o| o.as_str())
        .unwrap_or("")
        .to_string();
    
    if order_id.is_empty() {
        return Ok(());
    }

    let charge_id = data.get("id").and_then(|i| i.as_str()).unwrap_or("");
    let amount = data.get("amount").and_then(|a| a.as_i64()).unwrap_or(0);
    let amount_refunded = data.get("amount_refunded").and_then(|a| a.as_i64()).unwrap_or(0);
    let currency = data.get("currency").and_then(|c| c.as_str()).unwrap_or("");

    let charge_json = json!({
        "id": charge_id,
        "amount": amount,
        "amount_refunded": amount_refunded,
        "currency": currency,
        "status": "refunded",
    });

    sqlx::query("UPDATE cartanza_orders SET charges = ?, total_refunded_amount = ?, updated_at = NOW() WHERE id = ?")
        .bind(charge_json.to_string())
        .bind(amount_refunded)
        .bind(&order_id)
        .execute(&state.db)
        .await?;

    // --- POD Cancellation Integration (Phase 5) ---
    // Check if this is a POD order and attempt to cancel it
    let pod_order = sqlx::query!(
        "SELECT pod_provider, pod_external_order_id, pod_status FROM cartanza_orders WHERE id = ?",
        order_id
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some(row) = pod_order {
        if let (Some(provider_name), Some(external_id)) = (row.pod_provider, row.pod_external_order_id) {
            // Only attempt cancellation if not already shipped or delivered
            let current_status = row.pod_status.unwrap_or_default();
            if current_status != "shipped" && current_status != "delivered" {
                if let Some(provider) = state.fulfillment.get(&provider_name) {
                    tracing::info!(order_id, provider_name, external_id, "Attempting to cancel POD order due to refund");
                    match provider.cancel_order(&external_id).await {
                        Ok(true) => {
                            tracing::info!(order_id, "Successfully canceled POD order on provider side");
                            sqlx::query!(
                                "UPDATE cartanza_orders SET pod_status = 'canceled', updated_at = NOW() WHERE id = ?",
                                order_id
                            )
                            .execute(&state.db)
                            .await?;
                        },
                        Ok(false) => {
                            tracing::warn!(order_id, "Provider refused to cancel order (it may already be in production)");
                            // Notify staff that manual intervention is needed
                            crate::services::staff_notifications::notify_fulfillment_error(
                                state,
                                &order_id,
                                "Refund issued but POD order could not be canceled (already in production or shipped). Manual intervention required."
                            ).await;
                        },
                        Err(e) => {
                            tracing::error!(order_id, error = %e, "Failed to call provider cancel_order");
                            crate::services::staff_notifications::notify_fulfillment_error(
                                state,
                                &order_id,
                                &format!("Refund issued but POD cancellation failed: {}", e)
                            ).await;
                        }
                    }
                }
            } else {
                tracing::info!(order_id, current_status, "Order cannot be canceled because it is already {}", current_status);
            }
        }
    }

    let order = get_order_with_relations(state, &order_id).await;
    
    if let Some(order_data) = order {
        if let Some(ref customer) = order_data.customer {
            let customer_email = customer.email.as_ref().map(|e| e.as_str()).unwrap_or("");
            
            let order_json = build_order_json(&order_data);
            
            let customer_data = json!({
                "name": customer.name.clone().unwrap_or_default(),
                "email": customer_email,
            });

            let mut email_data = get_email_site_data(state).await;
            if let Some(obj) = email_data.as_object_mut() {
                obj.insert("order".to_string(), order_json);
                obj.insert("customer".to_string(), customer_data);
            }

            let hbs = state.hbs.read().await;
            
            if let Ok(html) = hbs.render("emails/order_refunded", &email_data) {
                let subject = "Items in your order have been refunded";
                let _ = send_email(state, customer_email, subject, &html).await;
            }
        }
    }

    Ok(())
}



async fn handle_affiliate_conversion(
    state: &Arc<AppState>, 
    member_id: Option<&str>,
    order_id: Option<&str>, 
    affiliate_code: &str, 
    order_amount: f64
) {
    let affiliate = sqlx::query_as::<_, (String, String, String, i32)>(
        "SELECT id, affiliate_code, status, commission_rate FROM cartanza_affiliates WHERE affiliate_code = ? AND status = 'active'"
    )
    .bind(affiliate_code)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    if let Some((affiliate_id, _, _, commission_rate)) = affiliate {
        let commission_amount_cents = (commission_rate as f64 * order_amount).round() as i32;
        
        let _ = sqlx::query(
            "INSERT INTO cartanza_affiliate_conversions (id, affiliates_id, orders_id, member_id, commission_amount, status, created_at) VALUES (?, ?, ?, ?, ?, 'approved', NOW())"
        )
        .bind(crate::models::generate_object_id())
        .bind(&affiliate_id)
        .bind(order_id)
        .bind(member_id)
        .bind(commission_amount_cents)
        .execute(&state.db)
        .await;
        
        tracing::info!(affiliate_id, affiliate_code, order_id, member_id, commission_amount_cents, "Affiliate conversion recorded");
    } else {
        tracing::warn!(affiliate_code, "Active affiliate not found for conversion");
    }
}

async fn handle_subscription_created(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let customer_id = data.get("customer").and_then(|c| c.as_str()).unwrap_or("");
    let default_plan = json!({});
    let plan = data.get("plan").unwrap_or(&default_plan);
    let amount = plan.get("amount").and_then(|a| a.as_i64()).unwrap_or(0) as f64 / 100.0;
    let currency = plan.get("currency").and_then(|c| c.as_str()).unwrap_or("usd").to_uppercase();
    let interval = plan.get("interval").and_then(|i| i.as_str()).unwrap_or("month");
    
    // Find member by customer_id using the mapping table
    let member = sqlx::query!(
        "SELECT m.id, m.name, m.email FROM members m
         JOIN members_stripe_customers msc ON m.id = msc.member_id
         WHERE msc.customer_id = ?",
        customer_id
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some(m) = member {
        let member_id = m.id;
        let member_name = m.name.unwrap_or_else(|| m.email.clone());
        let member_email = m.email;

        // Find tier name (simplified: use plan nickname or fallback)
        let tier_name = plan.get("nickname").and_then(|n| n.as_str()).unwrap_or("Premium");

        // Log paid subscription event
        let _ = state.member_events_service.log_paid_subscription_event(
            &member_id,
            data.get("id").and_then(|id| id.as_str()),
            None,
            Some(tier_name),
            &currency,
            (amount * 100.0) as i32,
            Some("created")
        ).await;
        
        let formatted_amount = format!("{:.2} {}", amount, currency);

        crate::services::staff_notifications::notify_paid_started(
            state,
            &member_name,
            &member_email,
            &member_id,
            tier_name,
            &formatted_amount,
            interval
        ).await;
    }

    Ok(())
}

async fn handle_subscription_deleted(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let customer_id = data.get("customer").and_then(|c| c.as_str()).unwrap_or("");
    let default_plan = json!({});
    let plan = data.get("plan").unwrap_or(&default_plan);
    let amount = plan.get("amount").and_then(|a| a.as_i64()).unwrap_or(0) as f64 / 100.0;
    let currency = plan.get("currency").and_then(|c| c.as_str()).unwrap_or("usd").to_uppercase();
    let interval = plan.get("interval").and_then(|i| i.as_str()).unwrap_or("month");
    
    let canceled_at = data.get("canceled_at").and_then(|t| t.as_i64()).unwrap_or(0);
    let expiry_at = data.get("current_period_end").and_then(|t| t.as_i64()).unwrap_or(0);
    
    use chrono::{TimeZone, Utc};
    let expiry_date = Utc.timestamp_opt(expiry_at, 0).single()
        .map(|d| d.format("%v").to_string())
        .unwrap_or_default();

    // Find member by customer_id using the mapping table
    let member = sqlx::query!(
        "SELECT m.id, m.name, m.email FROM members m
         JOIN members_stripe_customers msc ON m.id = msc.member_id
         WHERE msc.customer_id = ?",
        customer_id
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some(m) = member {
        let member_id = m.id;
        let member_name = m.name.unwrap_or_else(|| m.email.clone());
        let member_email = m.email;
        
        let tier_name = plan.get("nickname").and_then(|n| n.as_str()).unwrap_or("Premium");
        let formatted_amount = format!("{:.2} {}", amount, currency);

        // Log cancel event
        let _ = state.member_events_service.log_cancel_event(&member_id, tier_name).await;

        crate::services::staff_notifications::notify_paid_canceled(
            state,
            &member_name,
            &member_email,
            &member_id,
            tier_name,
            &formatted_amount,
            interval,
            &expiry_date,
            "Canceled", // Reason
            canceled_at == expiry_at // cancel_now
        ).await;
    }

    Ok(())
}

async fn handle_checkout_session_completed(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mode = data.get("mode").and_then(|m| m.as_str()).unwrap_or("");
    let subscription_id = data.get("subscription").and_then(|s| s.as_str()).unwrap_or("");
    let customer_id = data.get("customer").and_then(|c| c.as_str()).unwrap_or("");
    
    tracing::info!(mode, subscription_id, customer_id, metadata = ?data.get("metadata"), "Processing checkout.session.completed");
    
    match mode {
        "payment" => {
            handle_checkout_payment(state, data).await?;
        },
        "subscription" => {
            tracing::info!("Calling handle_checkout_subscription");
            match handle_checkout_subscription(state, data).await {
                Ok(_) => tracing::info!("handle_checkout_subscription completed successfully"),
                Err(e) => tracing::error!(error = %e, "handle_checkout_subscription failed"),
            }
        },
        "setup" => {
            handle_checkout_setup(state, data).await?;
        },
        _ => {
            tracing::warn!(mode, "Unknown checkout session mode");
        }
    }
    
    Ok(())
}

/// Handles checkout.session.completed in 'payment' mode (donations).
async fn handle_checkout_payment(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let amount_total = data.get("amount_total").and_then(|a| a.as_i64()).unwrap_or(0) as f64 / 100.0;
    let currency = data.get("currency").and_then(|c| c.as_str()).unwrap_or("usd").to_uppercase();
    let formatted_amount = format!("{:.2} {}", amount_total, currency);
    
    let empty_details = json!({});
    let customer_details = data.get("customer_details").unwrap_or(&empty_details);
    let donor_name = customer_details.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let donor_email = customer_details.get("email").and_then(|e| e.as_str()).unwrap_or("");
    
    let empty_metadata = json!({});
    let metadata = data.get("metadata").unwrap_or(&empty_metadata);
    let donation_message = metadata.get("donation_message").and_then(|m| m.as_str()).map(|s| s.to_string());
    
    let mut member_id = metadata.get("member_id").and_then(|m| m.as_str()).map(|s| s.to_string());
    
    // Fallback: lookup by email if not in metadata
    if member_id.is_none() && !donor_email.is_empty() {
        member_id = sqlx::query_scalar!("SELECT id FROM members WHERE email = ?", donor_email)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    }
    
    let member_id_ref = member_id.as_ref().map(|s| s.as_str());
    
    // Handle affiliate conversion from metadata
    let affiliate_code = metadata.get("affiliate_code").and_then(|a| a.as_str()).unwrap_or("");
    if !affiliate_code.is_empty() && amount_total > 0.0 {
        handle_affiliate_conversion(state, member_id_ref, None, affiliate_code, amount_total).await;
    }
    
    if amount_total > 0.0 && !donor_email.is_empty() {
        let final_donor_name = if donor_name.is_empty() {
            donor_email.to_string()
        } else {
            donor_name.to_string()
        };
        
        crate::services::staff_notifications::notify_donation(
            state,
            &final_donor_name,
            &donor_email,
            &formatted_amount,
            donation_message,
            member_id_ref,
        ).await;
    }
    
    Ok(())
}

/// Handles checkout.session.completed in 'subscription' mode.
/// Creates a new member if one doesn't exist, links the Stripe customer,
/// and syncs the subscription into the database.
///
/// The member creation, status event, and Stripe customer link are wrapped
/// in a transaction to ensure atomic provisioning of paying customers.
async fn handle_checkout_subscription(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use chrono::Utc;

    let stripe_customer_id = data.get("customer").and_then(|c| c.as_str()).unwrap_or("");
    if stripe_customer_id.is_empty() {
        return Ok(());
    }

    let empty_details = json!({});
    let customer_details = data.get("customer_details").unwrap_or(&empty_details);
    let customer_email = customer_details.get("email").and_then(|e| e.as_str()).unwrap_or("");
    let customer_name = customer_details.get("name").and_then(|n| n.as_str()).unwrap_or("");

    if customer_email.is_empty() {
        tracing::warn!(stripe_customer_id, "No email in customer_details for checkout subscription");
        return Ok(());
    }

    let empty_metadata = json!({});
    let metadata = data.get("metadata").unwrap_or(&empty_metadata);
    let checkout_type = metadata.get("checkoutType").and_then(|c| c.as_str()).unwrap_or("");

    tracing::info!(customer_email, stripe_customer_id, checkout_type, "Provisioning member from subscription checkout");

    // --- Transaction: member creation/update + status event + stripe customer link ---
    let mut tx = state.db.begin().await.map_err(|e| {
        tracing::error!(error = %e, customer_email, "Failed to start transaction for checkout subscription");
        e
    })?;

    // Check if member already exists by email
    let existing_member = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT id, name FROM members WHERE email = ?"
    )
    .bind(customer_email)
    .fetch_optional(&mut *tx)
    .await?;

    let member_id: String;
    let is_new_member: bool;

    if let Some((existing_id, existing_name)) = existing_member {
        member_id = existing_id;
        is_new_member = false;

        // Update name if member doesn't have one and checkout provided one
        if existing_name.as_deref().unwrap_or("").is_empty() && !customer_name.is_empty() {
            sqlx::query("UPDATE members SET name = ? WHERE id = ?")
                .bind(customer_name)
                .bind(&member_id)
                .execute(&mut *tx)
                .await
                .ok();
        }
        tracing::info!(member_id = %member_id, "Existing member found");
    } else {
        // Create new member
        member_id = crate::models::generate_object_id();
        let member_uuid = uuid::Uuid::new_v4().to_string();
        let transient_id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().naive_utc();
        let name = if customer_name.is_empty() { None } else { Some(customer_name) };

        sqlx::query(
            "INSERT INTO members (id, uuid, transient_id, email, name, status, created_at, created_by) VALUES (?, ?, ?, ?, ?, 'paid', ?, ?)"
        )
        .bind(&member_id)
        .bind(&member_uuid)
        .bind(&transient_id)
        .bind(customer_email)
        .bind(name)
        .bind(now)
        .bind(&member_id)  // created_by = self
        .execute(&mut *tx)
        .await?;

        is_new_member = true;
        tracing::info!(member_id = %member_id, customer_email, "New member created");
    }

    // Upsert stripe customer link (members_stripe_customers)
    let existing_link = sqlx::query_as::<_, (String,)>(
        "SELECT id FROM members_stripe_customers WHERE customer_id = ?"
    )
    .bind(stripe_customer_id)
    .fetch_optional(&mut *tx)
    .await?;

    if existing_link.is_none() {
        let link_id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();
        sqlx::query(
            "INSERT INTO members_stripe_customers (id, member_id, customer_id, name, email, created_at, updated_at, created_by) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&link_id)
        .bind(&member_id)
        .bind(stripe_customer_id)
        .bind(customer_name)
        .bind(customer_email)
        .bind(now)
        .bind(now)
        .bind(&member_id)
        .execute(&mut *tx)
        .await?;

        tracing::info!(member_id = %member_id, stripe_customer_id, "Stripe customer linked");
    }

    tx.commit().await.map_err(|e| {
        tracing::error!(error = %e, customer_email, "Failed to commit checkout subscription transaction");
        e
    })?;

    // Post-commit audit logging
    if is_new_member {
        let _ = state.member_events_service.log_created_event(&member_id, "stripe", None).await;
        // Member was created with 'paid' status in this flow
        let _ = state.member_events_service.log_status_event(&member_id, None, "paid").await;
        // Everyone here is subscribed to at least the default newsletter
        let _ = state.member_events_service.log_subscribe_event(&member_id, true, Some("stripe"), None).await;
    }

    tracing::info!(member_id = %member_id, is_new_member, "Member provisioning transaction committed");
    // --- End transaction ---

    // Best-effort operations outside the transaction:

    // Upsert Cartanza Customer (cartanza_customers)
    crate::services::member_service::sync_cartanza_customer(
        state,
        &member_id,
        customer_email,
        if customer_name.is_empty() { None } else { Some(customer_name) }
    ).await?;

    // The subscription itself will be synced by the customer.subscription.created webhook
    // which fires separately and calls handle_subscription_event().
    let subscription_id = data.get("subscription").and_then(|s| s.as_str()).unwrap_or("");
    if !subscription_id.is_empty() {
        tracing::info!(subscription_id, "Subscription will be synced via customer.subscription.created event");
    }

    // Handle affiliate conversion from metadata
    let affiliate_code = metadata.get("affiliate_code").and_then(|a| a.as_str()).unwrap_or("");
    let amount_total = data.get("amount_total").and_then(|a| a.as_i64()).unwrap_or(0) as f64 / 100.0;
    if !affiliate_code.is_empty() && amount_total > 0.0 {
        handle_affiliate_conversion(state, Some(&member_id), None, affiliate_code, amount_total).await;
    }

    // Send signup email for new members (not upgrades)
    if is_new_member && checkout_type != "upgrade" {
        // Subscribe member to default newsletters
        let newsletters = sqlx::query!(
            "SELECT id FROM newsletters WHERE status = 'active' AND subscribe_on_signup = 1"
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        for nl in &newsletters {
            let nl_link_id = crate::models::generate_object_id();
            sqlx::query(
                "INSERT IGNORE INTO members_newsletters (id, member_id, newsletter_id) VALUES (?, ?, ?)"
            )
            .bind(&nl_link_id)
            .bind(&member_id)
            .bind(&nl.id)
            .execute(&state.db)
            .await
            .ok();
        }

        tracing::info!(member_id = %member_id, newsletter_count = newsletters.len(), "Newsletter subscriptions applied");

        // Notify staff of new paid member
        let amount_total_display = data.get("amount_total").and_then(|a| a.as_i64()).unwrap_or(0) as f64 / 100.0;
        let currency = data.get("currency").and_then(|c| c.as_str()).unwrap_or("usd").to_uppercase();
        let formatted_amount = format!("{:.2} {}", amount_total_display, currency);
        let display_name = if customer_name.is_empty() { customer_email } else { customer_name };

        crate::services::staff_notifications::notify_paid_started(
            state,
            display_name,
            customer_email,
            &member_id,
            "Premium",
            &formatted_amount,
            "month"
        ).await;
    }

    Ok(())
}

/// Handles checkout.session.completed in 'setup' mode.
/// Updates the default payment method on the member's active subscriptions.
async fn handle_checkout_setup(_state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let setup_intent_id = data.get("setup_intent").and_then(|s| s.as_str()).unwrap_or("");
    if setup_intent_id.is_empty() {
        return Ok(());
    }

    // The setup_intent metadata should contain customer_id and optionally subscription_id
    // Since we don't have a Stripe API client to expand the setup_intent,
    // we check the session metadata instead
    let empty_metadata = json!({});
    let metadata = data.get("metadata").unwrap_or(&empty_metadata);
    tracing::info!(setup_intent_id, metadata = ?metadata, "Processing checkout.session.completed (setup)");
    let customer_id = metadata.get("customer_id").and_then(|c| c.as_str()).unwrap_or("");
    let subscription_id = metadata.get("subscription_id").and_then(|s| s.as_str()).unwrap_or("");

    if customer_id.is_empty() {
        // Try to get customer_id from the session directly
        let session_customer_id = data.get("customer").and_then(|c| c.as_str()).unwrap_or("");
        if session_customer_id.is_empty() {
            tracing::warn!(setup_intent_id, "No customer_id available for setup intent");
            return Ok(());
        }
        tracing::info!(setup_intent_id, customer_id = session_customer_id, "Setup intent completed, payment method update will be reflected via subscription.updated webhook");
    } else if !subscription_id.is_empty() {
        tracing::info!(setup_intent_id, subscription_id, "Setup intent completed, payment method update will be reflected via subscription.updated webhook");
    }

    Ok(())
}

/// Syncs subscription data into `members_stripe_customers_subscriptions`.
/// This is the Rust equivalent of Node.js `linkSubscription()`.
/// Called for customer.subscription.created, .updated, and .deleted events.
///
/// The subscription upsert, member status update, and status event are wrapped
/// in a transaction to ensure atomicity.
async fn handle_subscription_event(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let subscription_id = data.get("id").and_then(|i| i.as_str()).unwrap_or("");
    let customer_id = data.get("customer").and_then(|c| c.as_str()).unwrap_or("");
    let status = data.get("status").and_then(|s| s.as_str()).unwrap_or("");

    tracing::info!(subscription_id, customer_id, status, "Processing subscription event");

    if subscription_id.is_empty() || customer_id.is_empty() {
        tracing::warn!(subscription_id, customer_id, "Missing subscription_id or customer_id");
        return Ok(());
    }

    // Find member by customer_id (outside tx — read-only lookup)
    let member = sqlx::query!(
        "SELECT m.id, m.status as member_status FROM members m
         JOIN members_stripe_customers msc ON m.id = msc.member_id
         WHERE msc.customer_id = ?",
        customer_id
    )
    .fetch_optional(&state.db)
    .await?;

    let member = match member {
        Some(m) => m,
        None => {
            tracing::warn!(customer_id, "No member found for Stripe customer");
            return Ok(());
        }
    };

    // Extract subscription price data from items.data[0].price
    let empty_arr = vec![];
    let items_data = data.get("items")
        .and_then(|i| i.get("data"))
        .and_then(|d| d.as_array())
        .unwrap_or(&empty_arr);

    let price_data = items_data.first()
        .and_then(|item| item.get("price"));

    let stripe_price_id = price_data
        .and_then(|p| p.get("id"))
        .and_then(|i| i.as_str())
        .unwrap_or("");

    let plan_nickname = price_data
        .and_then(|p| p.get("nickname"))
        .and_then(|n| n.as_str())
        .or_else(|| {
            price_data
                .and_then(|p| p.get("recurring"))
                .and_then(|r| r.get("interval"))
                .and_then(|i| i.as_str())
        })
        .unwrap_or("");

    let plan_interval = price_data
        .and_then(|p| p.get("recurring"))
        .and_then(|r| r.get("interval"))
        .and_then(|i| i.as_str())
        .unwrap_or("");

    let plan_amount = price_data
        .and_then(|p| p.get("unit_amount"))
        .and_then(|a| a.as_i64())
        .unwrap_or(0) as i32;

    let plan_currency = price_data
        .and_then(|p| p.get("currency"))
        .and_then(|c| c.as_str())
        .unwrap_or("usd");

    let cancel_at_period_end = data.get("cancel_at_period_end")
        .and_then(|c| c.as_bool())
        .unwrap_or(false);

    let current_period_end_ts = data.get("current_period_end")
        .and_then(|t| t.as_i64())
        .unwrap_or(0);

    let start_date_ts = data.get("start_date")
        .and_then(|t| t.as_i64())
        .unwrap_or(0);

    let trial_start_ts = data.get("trial_start")
        .and_then(|t| t.as_i64());

    let trial_end_ts = data.get("trial_end")
        .and_then(|t| t.as_i64());

    use chrono::{TimeZone, Utc};

    let current_period_end = Utc.timestamp_opt(current_period_end_ts, 0)
        .single()
        .map(|d| d.naive_utc())
        .unwrap_or_else(|| Utc::now().naive_utc());

    let start_date = Utc.timestamp_opt(start_date_ts, 0)
        .single()
        .map(|d| d.naive_utc())
        .unwrap_or_else(|| Utc::now().naive_utc());

    let trial_start_at = trial_start_ts
        .and_then(|ts| Utc.timestamp_opt(ts, 0).single())
        .map(|d| d.naive_utc());

    let trial_end_at = trial_end_ts
        .and_then(|ts| Utc.timestamp_opt(ts, 0).single())
        .map(|d| d.naive_utc());

    // Extract cancellation reason
    let cancellation_reason = data.get("metadata")
        .and_then(|m| m.get("cancellation_reason"))
        .and_then(|r| r.as_str())
        .or_else(|| {
            data.get("cancellation_details")
                .and_then(|d| d.get("reason"))
                .and_then(|r| r.as_str())
                .and_then(|r| if r == "payment_failed" { Some("Payment failed") } else { None })
        })
        .unwrap_or("");

    // Extract payment card last4
    let default_payment_card_last4 = data.get("default_payment_method")
        .and_then(|pm| pm.get("card"))
        .and_then(|c| c.get("last4"))
        .and_then(|l| l.as_str())
        .unwrap_or("");

    // Calculate MRR
    let mrr = calculate_mrr(plan_interval, plan_amount, status, cancel_at_period_end);

    // Check if subscription already exists (outside tx — read-only lookup)
    let existing = sqlx::query!(
        "SELECT id, mrr, plan_id, status, cancel_at_period_end FROM members_stripe_customers_subscriptions WHERE subscription_id = ?",
        subscription_id
    )
    .fetch_optional(&state.db)
    .await?;

    let cancel_at_period_end_i8: i8 = if cancel_at_period_end { 1 } else { 0 };
    let now = Utc::now().naive_utc();

    // --- Transaction: subscription upsert + member status update + status event ---
    let mut tx = state.db.begin().await.map_err(|e| {
        tracing::error!(error = %e, subscription_id, "Failed to start transaction for subscription event");
        e
    })?;

    if let Some(existing_row) = &existing {
        // Guard against out-of-order events: don't overwrite active/trialing with incomplete
        if (existing_row.status == "active" || existing_row.status == "trialing") && status == "incomplete" {
            tracing::warn!(subscription_id, current_status = %existing_row.status, incoming_status = status, "Ignoring out-of-order status update");
            // No need to commit — nothing was written. Rollback is implicit on drop.
            return Ok(());
        }

        // UPDATE existing subscription
        sqlx::query(
            "UPDATE members_stripe_customers_subscriptions SET
                customer_id = ?, status = ?, cancel_at_period_end = ?, cancellation_reason = ?,
                current_period_end = ?, start_date = ?, default_payment_card_last4 = ?,
                stripe_price_id = ?, plan_id = ?, plan_nickname = ?, plan_interval = ?,
                plan_amount = ?, plan_currency = ?, mrr = ?,
                trial_start_at = ?, trial_end_at = ?, updated_at = ?
             WHERE subscription_id = ?"
        )
        .bind(customer_id)
        .bind(status)
        .bind(cancel_at_period_end_i8)
        .bind(cancellation_reason)
        .bind(current_period_end)
        .bind(start_date)
        .bind(default_payment_card_last4)
        .bind(stripe_price_id)
        .bind(stripe_price_id) // plan_id = stripe_price_id per Node.js convention
        .bind(plan_nickname)
        .bind(plan_interval)
        .bind(plan_amount)
        .bind(plan_currency)
        .bind(mrr)
        .bind(trial_start_at)
        .bind(trial_end_at)
        .bind(now)
        .bind(subscription_id)
        .execute(&mut *tx)
        .await?;

        tracing::info!(subscription_id, status, mrr, "Subscription updated");

        // Log paid subscription event if MRR or plan changed
        let old_mrr = existing_row.mrr as i32;
        let old_plan_id = existing_row.plan_id.as_str();
        let old_status = existing_row.status.as_str();
        let old_cancel = existing_row.cancel_at_period_end != 0;

        if old_mrr != mrr || old_plan_id != stripe_price_id || old_status != status || old_cancel != cancel_at_period_end {
            let mrr_delta = mrr - old_mrr;

            let event_type = if old_status == status {
                "updated"
            } else if old_status == "canceled" && status == "active" {
                "reactivated"
            } else {
                status
            };

            let _ = state.member_events_service.log_paid_subscription_event(
                &member.id,
                Some(&existing_row.id),
                Some(old_plan_id),
                if status == "canceled" { None } else { Some(stripe_price_id) },
                plan_currency,
                mrr_delta,
                Some(event_type)
            ).await;
        }
    } else {
        // INSERT new subscription
        let sub_id = crate::models::generate_object_id();

        sqlx::query(
            "INSERT INTO members_stripe_customers_subscriptions
                (id, customer_id, subscription_id, status, cancel_at_period_end, cancellation_reason,
                 current_period_end, start_date, default_payment_card_last4,
                 stripe_price_id, plan_id, plan_nickname, plan_interval,
                 plan_amount, plan_currency, mrr, trial_start_at, trial_end_at, created_at, updated_at, created_by)
              VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&sub_id)
        .bind(customer_id)
        .bind(subscription_id)
        .bind(status)
        .bind(cancel_at_period_end_i8)
        .bind(cancellation_reason)
        .bind(current_period_end)
        .bind(start_date)
        .bind(default_payment_card_last4)
        .bind(stripe_price_id)
        .bind(stripe_price_id) // plan_id
        .bind(plan_nickname)
        .bind(plan_interval)
        .bind(plan_amount)
        .bind(plan_currency)
        .bind(mrr)
        .bind(trial_start_at)
        .bind(trial_end_at)
        .bind(now)
        .bind(now)
        .bind(&member.id)
        .execute(&mut *tx)
        .await?;

        tracing::info!(subscription_id, sub_id = %sub_id, status, mrr, "New subscription created");

        // Log subscription created event
        let _ = state.member_events_service.log_paid_subscription_event(
            &member.id,
            Some(&sub_id),
            None,
            Some(stripe_price_id),
            plan_currency,
            mrr,
            Some("created")
        ).await;
    }

    // Update member status based on subscription state
    let new_member_status = if status == "active" || status == "trialing" || status == "past_due" {
        "paid"
    } else {
        // Check if member has any other active subscriptions
        let active_count: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM members_stripe_customers_subscriptions
             WHERE customer_id IN (SELECT customer_id FROM members_stripe_customers WHERE member_id = ?)
             AND status IN ('active', 'trialing', 'past_due')"
        )
        .bind(&member.id)
        .fetch_one(&mut *tx)
        .await
        .unwrap_or((0,));

        if active_count.0 > 0 { "paid" } else { "free" }
    };

    let old_status = member.member_status.clone();
    let status_changed = old_status.as_str() != new_member_status;

    if status_changed {
        sqlx::query("UPDATE members SET status = ? WHERE id = ?")
            .bind(new_member_status)
            .bind(&member.id)
            .execute(&mut *tx)
            .await?;

        tracing::info!(member_id = %member.id, old_status = %old_status, new_status = %new_member_status, "Member status changed");
    }

    tx.commit().await.map_err(|e| {
        tracing::error!(error = %e, subscription_id, member_id = %member.id, "Failed to commit subscription event transaction");
        e
    })?;

    // Post-commit audit logging
    if status_changed {
        let _ = state.member_events_service.log_status_event(&member.id, Some(&old_status), new_member_status).await;
    }

    tracing::info!(subscription_id, member_id = %member.id, "Subscription event transaction committed");
    // --- End transaction ---

    // Link product to member based on subscription (outside tx — has its own queries)
    link_member_product(state, &member.id).await?;

    Ok(())
}

/// Links or unlinks a product to a member based on subscription status.
/// This mirrors the logic in Ghost's MemberRepository.linkSubscription().
async fn link_member_product(state: &Arc<AppState>, member_id: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    crate::services::member_service::link_member_product(state, member_id).await
}

/// Calculates Monthly Recurring Revenue (MRR) from subscription data.
/// Mirrors the Node.js `getMRR()` logic.
fn calculate_mrr(interval: &str, amount: i32, status: &str, cancel_at_period_end: bool) -> i32 {
    // If subscription is canceled or set to cancel, MRR is 0
    if status == "canceled" || status == "incomplete_expired" || cancel_at_period_end {
        return 0;
    }

    // Only count active-ish subscriptions
    if status != "active" && status != "trialing" && status != "past_due" && status != "unpaid" {
        return 0;
    }

    match interval {
        "year" => amount / 12,  // Yearly price divided by 12 months
        "month" => amount,
        "week" => amount * 4,   // Approximate monthly
        "day" => amount * 30,   // Approximate monthly
        _ => amount,
    }
}

/// Handles `invoice.payment_succeeded` webhook.
/// Records a payment event when a subscription invoice is paid.
/// Skips non-subscription invoices (donations are handled via checkout.session.completed).
async fn handle_invoice_payment_succeeded(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Skip non-subscription invoices (e.g. one-time donations)
    let subscription_id = data.get("subscription").and_then(|s| s.as_str()).unwrap_or("");
    if subscription_id.is_empty() {
        return Ok(());
    }

    let paid = data.get("paid").and_then(|p| p.as_bool()).unwrap_or(false);
    let amount_paid = data.get("amount_paid").and_then(|a| a.as_i64()).unwrap_or(0);
    let currency = data.get("currency").and_then(|c| c.as_str()).unwrap_or("usd");

    if !paid || amount_paid == 0 {
        return Ok(());
    }

    // Get customer_id from the subscription (invoice has a `customer` field)
    let customer_id = data.get("customer").and_then(|c| c.as_str()).unwrap_or("");

    if customer_id.is_empty() {
        return Ok(());
    }

    // Find member by customer_id
    let member = sqlx::query!(
        "SELECT m.id FROM members m
         JOIN members_stripe_customers msc ON m.id = msc.member_id
         WHERE msc.customer_id = ?",
        customer_id
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some(m) = member {
        let _ = state.member_events_service.log_payment_event(&m.id, amount_paid as i32, currency, "stripe").await;
    } else {
        tracing::warn!(customer_id, "No member found for invoice payment customer");
    }

    Ok(())
}

/// Handles `payment_intent.created` webhook.
/// Sets order financial_status to 'created' when a payment intent is first created.
async fn handle_payment_intent_created(state: &Arc<AppState>, data: &Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let order_id = data.get("metadata")
        .and_then(|m| m.get("order_id"))
        .and_then(|o| o.as_str())
        .unwrap_or("")
        .to_string();

    if order_id.is_empty() {
        return Ok(());
    }

    sqlx::query("UPDATE cartanza_orders SET financial_status = 'created', updated_at = NOW() WHERE id = ?")
        .bind(&order_id)
        .execute(&state.db)
        .await?;

    Ok(())
}

async fn get_order_with_relations(state: &Arc<AppState>, order_id: &str) -> Option<OrderEmailData> {
    let order = sqlx::query_as::<_, CartanzaOrder>(
        r#"
        SELECT o.*, c.iso_code as currency_iso_code 
        FROM cartanza_orders o 
        LEFT JOIN cartanza_currencies c ON o.currencies_id = c.id 
        WHERE o.id = ?
        "#
    )
    .bind(order_id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten()?;

    let currency_symbol = if let Some(iso) = &order.currency_iso_code {
         match iso.to_uppercase().as_str() {
             "USD" | "CAD" | "AUD" | "NZD" | "HKD" | "SGD" => "$",
             "EUR" => "€",
             "GBP" => "£",
             "JPY" => "¥",
             _ => "$",
         }
    } else {
        "$"
    };

    let format_price = |cents: Option<i32>| -> String {
        let amount = (cents.unwrap_or(0) as f64) / 100.0;
        format!("{}{:.2}", currency_symbol, amount)
    };

    let customers_id = &order.customers_id;
    
    let customer_row = sqlx::query!(
        "SELECT id, first_name, last_name, email FROM cartanza_customers WHERE id = ?",
        customers_id
    )
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let customer_first_name = customer_row.as_ref().and_then(|c| c.first_name.clone()).unwrap_or_default();
    let customer_last_name = customer_row.as_ref().and_then(|c| c.last_name.clone()).unwrap_or_default();
    
    let customer = customer_row.map(|c| {
        let name = match (&c.first_name, &c.last_name) {
            (Some(f), Some(l)) if !f.is_empty() && !l.is_empty() => Some(format!("{} {}", f, l)),
            (Some(f), _) if !f.is_empty() => Some(f.clone()),
            (_, Some(l)) if !l.is_empty() => Some(l.clone()),
            _ => Some(c.email.clone()),
        };
        CustomerEmailData { _id: c.id, name, email: Some(c.email) }
    });

    if customer.is_none() {
        tracing::warn!(customers_id, order_id, "Customer record not found for order");
    }

    let items: Vec<ItemEmailData> = sqlx::query_as::<_, OrderItem>(
        "SELECT id, orders_id, products_id, variants_id, quantity, final_price, unit_price, original_price, fullfillment, product, variant, digital, downloads, pod_line_item_status, pod_tracking_number, pod_tracking_carrier, pod_external_variant_id FROM cartanza_order_items WHERE orders_id = ?"
    )
    .bind(order_id)
    .fetch_all(&state.db)
    .await
    .ok()
    .unwrap_or_default()
    .into_iter()
    .map(|item| {
        let title = item.product.as_ref()
            .and_then(|p| p.get("title"))
            .and_then(|t| t.as_str())
            .unwrap_or("Product")
            .to_string();
        
        let unit_price = item.unit_price.unwrap_or(0);
        let final_price = item.final_price.unwrap_or(0);
        let original_price = item.original_price.unwrap_or(0);
        
        ItemEmailData {
            title,
            quantity: item.quantity,
            total_price: (item.quantity as f64 * final_price as f64) / 100.0,
            final_price: (final_price as f64) / 100.0,
            unit_price: (unit_price as f64) / 100.0,
            original_price: (original_price as f64) / 100.0,
            final_price_formatted: format_price(Some(final_price)),
            original_price_formatted: format_price(Some(original_price)),
            has_discount: original_price > final_price,
            image_src: item.product.as_ref()
                .and_then(|p| p.get("images"))
                .and_then(|i| i.as_array())
                .and_then(|a| a.first())
                .and_then(|img| img.get("src"))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string()),
            digital: item.digital != 0,
            download_url: if item.digital != 0 {
                let site_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
                let order_token = order.token.clone();
                Some(format!("{}/checkout/download/{}/{}", site_url, order_token, item.id))
            } else {
                None
            },
        }
    }).collect();

    let tax_lines: Vec<TaxLineEmailData> = sqlx::query_as::<_, OrderTaxLine>(
        "SELECT * FROM cartanza_order_tax_lines WHERE orders_id = ?"
    )
    .bind(order_id)
    .fetch_all(&state.db)
    .await
    .ok()
    .unwrap_or_default()
    .into_iter()
    .map(|tax| TaxLineEmailData {
        title: tax.title,
        price_formatted: format_price(Some(tax.price)),
    }).collect();

    let discount_applications: Vec<DiscountEmailData> = sqlx::query_as::<_, OrderDiscount>(
        "SELECT * FROM cartanza_order_discount_applications WHERE orders_id = ?"
    )
    .bind(order_id)
    .fetch_all(&state.db)
    .await
    .ok()
    .unwrap_or_default()
    .into_iter()
    .map(|discount| DiscountEmailData {
        title: discount.title,
        amount_formatted: format_price(Some(discount.total_allocated_amount)),
    }).collect();

    let addresses: Vec<CartanzaOrderAddress> = sqlx::query_as::<_, CartanzaOrderAddress>(
        "SELECT * FROM cartanza_order_addresses WHERE orders_id = ?"
    )
    .bind(order_id)
    .fetch_all(&state.db)
    .await
    .ok()
    .unwrap_or_default();

    let mut shipping_address = None;
    let mut billing_address = None;
    
    for addr in addresses {
        if addr.r#type == "shipping" {
            shipping_address = Some(addr);
        } else if addr.r#type == "billing" {
            billing_address = Some(addr);
        }
    }

    Some(OrderEmailData {
        id: order.id,
        created_at: order.created_at.format("%Y-%m-%d").to_string(),
        created_at_formatted: order.created_at.format("%B %d, %Y").to_string(),
        total_price: (order.total_price.unwrap_or(0) as f64) / 100.0,
        subtotal_price: (order.subtotal_price.unwrap_or(0) as f64) / 100.0,
        shipping_price: (order.shipping_price.unwrap_or(0) as f64) / 100.0,
        tax_price: (order.tax_price.unwrap_or(0) as f64) / 100.0,
        refund_amount: (order.total_refunded_amount.unwrap_or(0) as f64) / 100.0,
        total_price_formatted: format_price(order.total_price),
        subtotal_price_formatted: format_price(order.subtotal_price),
        shipping_price_formatted: format_price(order.shipping_price),
        tax_price_formatted: format_price(order.tax_price),
        refund_amount_formatted: format_price(order.total_refunded_amount),
        total_discount_formatted: format_price(order.total_discount),
        customer_first_name,
        customer_last_name,
        financial_status: order.financial_status,
        fulfillment_status: order.fulfillment_status,
        requires_shipping: order.requires_shipping != 0,
        shipping_methods: order.shipping_methods,
        customer,
        items,
        tax_lines,
        discount_applications,
        shipping_address,
        billing_address,
    })
}

fn build_order_json(order: &OrderEmailData) -> Value {
    json!({
        "id": order.id,
        "created_at": order.created_at,
        "created_at_formatted": order.created_at_formatted,
        "total_price": order.total_price,
        "subtotal_price": order.subtotal_price,
        "shipping_price": order.shipping_price,
        "tax_price": order.tax_price,
        "refund_amount": order.refund_amount,
        "total_price_formatted": order.total_price_formatted,
        "subtotal_price_formatted": order.subtotal_price_formatted,
        "shipping_price_formatted": order.shipping_price_formatted,
        "tax_price_formatted": order.tax_price_formatted,
        "refund_amount_formatted": order.refund_amount_formatted,
        "total_discount_formatted": order.total_discount_formatted,
        "customer_first_name": order.customer_first_name,
        "customer_last_name": order.customer_last_name,
        "financial_status": order.financial_status,
        "fulfillment_status": order.fulfillment_status,
        "requires_shipping": order.requires_shipping,
        "shipping_methods": order.shipping_methods,
        "tax_lines": order.tax_lines,
        "discount_applications": order.discount_applications,
        "items": order.items.iter().map(|item| json!({
            "title": item.title,
            "quantity": item.quantity,
            "unit_price": item.unit_price,
            "final_price": item.final_price,
            "original_price": item.original_price,
            "total_price": item.total_price,
            "final_price_formatted": item.final_price_formatted,
            "original_price_formatted": item.original_price_formatted,
            "has_discount": item.has_discount,
            "image_src": item.image_src,
            "digital": item.digital,
            "download_url": item.download_url,
        })).collect::<Vec<_>>(),
        "shipping_address": order.shipping_address.as_ref().map(|addr| json!({
            "first_name": addr.first_name,
            "last_name": addr.last_name,
            "address1": addr.address1,
            "address2": addr.address2,
            "city": addr.city,
            "state": addr.state,
            "country": addr.country,
            "zip": addr.zip,
        })),
        "billing_address": order.billing_address.as_ref().map(|addr| json!({
            "first_name": addr.first_name,
            "last_name": addr.last_name,
            "address1": addr.address1,
            "address2": addr.address2,
            "city": addr.city,
            "state": addr.state,
            "country": addr.country,
            "zip": addr.zip,
        })),
    })
}


async fn send_email(state: &Arc<AppState>, to: &str, subject: &str, html: &str) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    state.mailer.send_email(to, subject, html).await?;
    Ok(())
}

fn split_name(full_name: &str) -> (String, String) {
    let full_name = full_name.trim();
    let last_space = full_name.rfind(' ');
    
    match last_space {
        Some(idx) => (
            full_name[..idx].to_string(),
            full_name[idx + 1..].to_string()
        ),
        None => (full_name.to_string(), String::new())
    }
}

#[derive(Debug, Clone)]
struct OrderEmailData {
    id: String,
    created_at: String,
    created_at_formatted: String,
    total_price: f64,
    subtotal_price: f64,
    shipping_price: f64,
    tax_price: f64,
    refund_amount: f64,
    total_price_formatted: String,
    subtotal_price_formatted: String,
    shipping_price_formatted: String,
    tax_price_formatted: String,
    refund_amount_formatted: String,
    total_discount_formatted: String,
    customer_first_name: String,
    customer_last_name: String,
    financial_status: Option<String>,
    fulfillment_status: Option<String>,
    requires_shipping: bool,
    shipping_methods: Option<serde_json::Value>,
    customer: Option<CustomerEmailData>,
    items: Vec<ItemEmailData>,
    tax_lines: Vec<TaxLineEmailData>,
    discount_applications: Vec<DiscountEmailData>,
    shipping_address: Option<CartanzaOrderAddress>,
    billing_address: Option<CartanzaOrderAddress>,
}

#[derive(Debug, Clone)]
struct CustomerEmailData {
    _id: String,
    name: Option<String>,
    email: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
struct ItemEmailData {
    title: String,
    quantity: i32,
    unit_price: f64,
    final_price: f64,
    original_price: f64,
    total_price: f64,
    final_price_formatted: String,
    original_price_formatted: String,
    has_discount: bool,
    image_src: Option<String>,
    digital: bool,
    download_url: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
struct TaxLineEmailData {
    title: String,
    price_formatted: String,
}

#[derive(Debug, Clone, serde::Serialize)]
struct DiscountEmailData {
    title: String,
    amount_formatted: String,
}

async fn get_email_site_data(state: &Arc<AppState>) -> serde_json::Value {
    let site_title = state.settings.get_string("title").await.ok().flatten().unwrap_or_else(|| "Cartanza".to_string());
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let site_logo = state.settings.get_string("logo").await.ok().flatten();
    let accent_color = state.settings.get_string("accent_color").await.ok().flatten().unwrap_or_else(|| "#15171A".to_string());
    let support_address = state.settings.get_string("members_support_address").await.ok().flatten().unwrap_or_else(|| "".to_string());

    json!({
        "siteTitle": site_title,
        "siteUrl": ghost_url,
        "siteLogo": site_logo,
        "accentColor": accent_color,
        "supportAddress": support_address,
    })
}
