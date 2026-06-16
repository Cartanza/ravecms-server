//! Members route - Members portal page.
//! 
//! Renders the members-only portal/landing page.

use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use std::sync::Arc;
use crate::models::{AppState, Member};
use crate::services::jwt_service::JwtService;
use crate::validation;
use serde::Deserialize;
use serde_json::{json, Value};
use stripe::{
    Client, CreateCheckoutSession, CheckoutSession, CheckoutSessionMode,
};
use tower_sessions::Session;


pub async fn member_api_handler(
    State(state): State<Arc<AppState>>,
    session: Session,
) -> impl IntoResponse {
    let member_id: Option<String> = session.get("member_id").await.unwrap_or(None);

    if member_id.is_none() {
        return StatusCode::NO_CONTENT.into_response();
    }

    let member_id = member_id.unwrap();

    let member = sqlx::query_as::<_, Member>(
        "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ?",
    )
    .bind(&member_id)
    .fetch_optional(&state.db)
    .await;

    let member = match member {
        Ok(Some(m)) => m,
        Ok(None) => {
            return (StatusCode::NOT_FOUND, Json(json!({"errors":[{"message":"Member not found"}]}))).into_response();
        }
        Err(e) => {
            eprintln!("Database error: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Database error"}]}))).into_response();
        }
    };

    let firstname = member.name.as_ref()
        .and_then(|n| n.split_whitespace().next())
        .map(String::from);

    let avatar_image = format!(
        "https://www.gravatar.com/avatar/{}?s=250&r=g&d=blank",
        md5_hash(&member.email)
    );

    let subscriptions = fetch_member_subscriptions(&state, &member.id).await;

    let paid = !subscriptions.is_empty() && subscriptions.iter().any(|s| {
        s.get("status").and_then(|v| v.as_str()) == Some("active") ||
        s.get("status").and_then(|v| v.as_str()) == Some("trialing") ||
        s.get("status").and_then(|v| v.as_str()) == Some("past_due")
    });

    let newsletters = fetch_member_newsletters(&state, &member.id).await;

    let response = json!({
        "uuid": member.uuid,
        "email": member.email,
        "name": member.name,
        "firstname": firstname,
        "expertise": serde_json::Value::Null,
        "avatar_image": avatar_image,
        "subscribed": false,
        "subscriptions": subscriptions,
        "paid": paid,
        "created_at": member.created_at.format("%Y-%m-%dT%H:%M:%S").to_string() + ".000Z",
        "enable_comment_notifications": true,
        "newsletters": newsletters,
        "email_suppression": {
            "suppressed": false,
            "info": serde_json::Value::Null
        }
    });

    Json(response).into_response()
}

fn md5_hash(email: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    email.to_lowercase().hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

async fn fetch_benefits_for_product(state: &Arc<AppState>, product_id: &str) -> Vec<String> {
    sqlx::query_scalar!(
        "SELECT b.name FROM benefits b JOIN products_benefits pb ON b.id = pb.benefit_id WHERE pb.product_id = ? ORDER BY pb.sort_order ASC",
        product_id
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default()
}

async fn fetch_member_subscriptions(state: &Arc<AppState>, member_id: &str) -> Vec<Value> {
    let result = sqlx::query!(
        r#"
        SELECT 
            s.id,
            s.status,
            s.stripe_price_id,
            s.subscription_id,
            s.start_date,
            s.cancellation_reason,
            s.cancel_at_period_end,
            s.trial_start_at,
            s.trial_end_at,
            s.current_period_end,
            s.default_payment_card_last4,
            s.plan_nickname,
            s.plan_amount,
            s.plan_interval,
            s.plan_currency,
            p.id as tier_id,
            p.name as tier_name,
            p.monthly_price,
            p.yearly_price,
            p.currency as tier_currency,
            p.type as tier_type,
            p.trial_days as tier_trial_days
        FROM members_stripe_customers_subscriptions s
        INNER JOIN members_stripe_customers c ON s.customer_id = c.customer_id
        LEFT JOIN stripe_prices sp ON s.stripe_price_id = sp.stripe_price_id
        LEFT JOIN stripe_products sp2 ON sp.stripe_product_id = sp2.stripe_product_id
        LEFT JOIN products p ON sp2.product_id = p.id
        WHERE c.member_id = ?
        ORDER BY s.start_date DESC
        "#,
        member_id
    )
    .fetch_all(&state.db)
    .await;

    match result {
        Ok(rows) => {
            let mut subscriptions = Vec::new();
            for row in rows {
                let start_date = row.start_date.format("%Y-%m-%dT%H:%M:%S").to_string() + ".000Z";
                let current_period_end = row.current_period_end.format("%Y-%m-%dT%H:%M:%S").to_string() + ".000Z";
                let trial_start_at = row.trial_start_at.map_or(String::new(), |d| d.format("%Y-%m-%dT%H:%M:%S").to_string() + ".000Z");
                let trial_end_at = row.trial_end_at.map_or(String::new(), |d| d.format("%Y-%m-%dT%H:%M:%S").to_string() + ".000Z");
                
                let stripe_price_id = row.stripe_price_id.as_str();
                let plan_interval = row.plan_interval.as_str();
                let plan_nickname = if !row.plan_nickname.is_empty() {
                    row.plan_nickname.clone()
                } else {
                    let mut c = plan_interval.chars();
                    match c.next() {
                        None => String::new(),
                        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    }
                };
                let plan_currency = row.plan_currency.as_str();
                
                let tier_id = row.tier_id.as_deref().unwrap_or("");
                let tier_name = row.tier_name.as_deref().unwrap_or("Premium");
                let tier_currency = row.tier_currency.as_deref().unwrap_or("USD");
                let tier_type = row.tier_type.as_deref().unwrap_or("paid");

                let benefits = if !tier_id.is_empty() {
                    fetch_benefits_for_product(state, tier_id).await
                } else {
                    Vec::new()
                };
                
                subscriptions.push(json!({
                    "id": row.id.as_str(),
                    "status": row.status.as_str(),
                    "start_date": start_date,
                    "default_payment_card_last4": row.default_payment_card_last4.as_deref().unwrap_or(""),
                    "cancel_at_period_end": row.cancel_at_period_end != 0,
                    "cancellation_reason": row.cancellation_reason.as_deref(),
                    "current_period_end": current_period_end,
                    "trial_start_at": trial_start_at,
                    "trial_end_at": trial_end_at,
                    "tier": {
                        "id": tier_id,
                        "name": tier_name,
                        "slug": tier_name.to_lowercase().replace(" ", "-"),
                        "active": true,
                        "welcome_page_url": "",
                        "visibility": "public",
                        "trial_days": row.tier_trial_days.unwrap_or(0),
                        "benefits": benefits,
                        "description": "",
                        "type": tier_type,
                        "currency": tier_currency,
                        "monthly_price": row.monthly_price.unwrap_or(0),
                        "yearly_price": row.yearly_price.unwrap_or(0),
                        "created_at": "",
                        "updated_at": "",
                        "monthly_price_id": "",
                        "yearly_price_id": "",
                        "expiry_at": ""
                    },
                    "customer": {
                        "id": "",
                        "name": "",
                        "email": ""
                    },
                    "plan": {
                        "id": stripe_price_id,
                        "nickname": plan_nickname,
                        "amount": row.plan_amount,
                        "interval": plan_interval,
                        "currency": plan_currency.to_uppercase(),
                        "price": {
                            "id": stripe_price_id,
                            "price_id": stripe_price_id,
                            "nickname": plan_nickname,
                            "amount": row.plan_amount,
                            "interval": plan_interval,
                            "type": "recurring",
                            "currency": plan_currency.to_uppercase(),
                            "product": {
                                "id": tier_id,
                                "product_id": tier_id
                            }
                        }
                    }
                }));
            }
            subscriptions
        },
        Err(e) => {
            eprintln!("Error fetching subscriptions: {}", e);
            vec![]
        }
    }
}

async fn fetch_member_newsletters(state: &Arc<AppState>, _member_id: &str) -> Vec<Value> {
    let result = sqlx::query!(
        "SELECT id, uuid, name, description, sort_order FROM newsletters WHERE status = 'active' ORDER BY sort_order"
    )
    .fetch_all(&state.db)
    .await;

    match result {
        Ok(rows) => rows.iter().map(|row| {
            json!({
                "id": row.id.as_str(),
                "uuid": row.uuid.as_str(),
                "name": row.name.as_str(),
                "description": row.description.as_deref(),
                "sort_order": row.sort_order
            })
        }).collect(),
        Err(e) => {
            eprintln!("Error fetching newsletters: {}", e);
            vec![]
        }
    }
}

pub async fn announcement_handler(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let content = state.settings.get_string("announcement_content").await.unwrap_or(None);
    let background = state.settings.get_string("announcement_background").await.unwrap_or(None);
    
    if let (Some(ann), Some(bg)) = (content, background) {
        Json(json!({
            "announcement": [
                {
                    "announcement": ann,
                    "announcement_background": bg
                }
            ]
        }))
    } else {
        Json(json!({
            "announcement": []
        }))
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateCheckoutSessionRequest {
    #[serde(rename = "tierId")]
    pub tier_id: Option<String>,
    pub cadence: Option<String>,
    #[serde(rename = "priceId")]
    pub price_id: Option<String>,
    #[serde(rename = "offerId")]
    pub offer_id: Option<String>,
    #[serde(rename = "customerEmail")]
    pub customer_email: Option<String>,
    pub identity: Option<String>,
    #[serde(rename = "successUrl")]
    pub success_url: Option<String>,
    #[serde(rename = "cancelUrl")]
    pub cancel_url: Option<String>,
    #[serde(rename = "type")]
    pub r#type: Option<String>,
}

async fn get_stripe_secret_key(state: &AppState) -> String {
    state
        .settings
        .get_string("stripe_secret_key")
        .await
        .unwrap_or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok())
        .unwrap_or_default()
}

async fn check_existing_paid_subscription(
    state: &AppState,
    email: &str,
) -> bool {
    let result = sqlx::query!(
        r#"
        SELECT COUNT(*) as count FROM members_stripe_customers msc
        INNER JOIN members_stripe_customers_subscriptions s ON msc.customer_id = s.customer_id
        WHERE msc.email = ? AND s.status IN ('active', 'trialing', 'past_due')
        "#,
        email.to_lowercase()
    )
    .fetch_optional(&state.db)
    .await;

    match result {
        Ok(Some(row)) => row.count > 0,
        _ => false,
    }
}

pub async fn create_stripe_checkout_session(
    State(state): State<Arc<AppState>>,
    jar: axum_extra::extract::cookie::CookieJar,
    _session: Session,
    Json(payload): Json<CreateCheckoutSessionRequest>,
) -> impl IntoResponse {
    eprintln!("[create_stripe_checkout_session] RECEIVED PAYLOAD: {:?}", payload);
    let site_url = std::env::var("GHOST_URL")
        .unwrap_or_else(|_| "http://localhost:3000".to_string())
        .trim_end_matches('/')
        .to_string();

    let success_url = payload.success_url
        .filter(|url| !url.is_empty())
        .map(|url| if url.starts_with("http") { url } else { format!("{}{}", site_url, url) })
        .unwrap_or_else(|| format!("{}/account?stripe=success", site_url));

    // Append session ID for automatic login on return
    let success_url = if success_url.contains("session_id=") {
        success_url
    } else {
        let connector = if success_url.contains('?') { "&" } else { "?" };
        format!("{}{}session_id={{CHECKOUT_SESSION_ID}}", success_url, connector)
    };

    let cancel_url = payload.cancel_url
        .filter(|url| !url.is_empty())
        .map(|url| if url.starts_with("http") { url } else { format!("{}{}", site_url, url) })
        .unwrap_or_else(|| format!("{}/account?stripe=cancel", site_url));

    let (identity_email, identity_member_id) = if let Some(identity) = &payload.identity {
        if !identity.is_empty() && validation::validate_jwt(identity) {
            let secret = state
                .settings
                .get_string("theme_session_secret")
                .await
                .ok()
                .flatten()
                .unwrap_or_default();
            let jwt_service = JwtService::new(secret);
            if let Ok(claims) = jwt_service.validate_token(identity) {
                let member = sqlx::query_as::<_, Member>(
                    "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ? OR email = ?",
                )
                .bind(&claims.sub)
                .bind(&claims.email)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten();
                
                (member.as_ref().map(|m| m.email.clone()), member.map(|m| m.id))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let customer_email = payload.customer_email.clone().or(identity_email);
    let member_id = identity_member_id;

    if let Some(email) = &customer_email {
        if check_existing_paid_subscription(&state, email).await {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({"errors": [{"message": "That email is already subscribed to a paid tier"}]})),
            )
                .into_response();
        }
    }

    let stripe_secret_key = get_stripe_secret_key(&state).await;
    if stripe_secret_key.is_empty() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"errors": [{"message": "Stripe is not configured"}]})),
        )
            .into_response();
    }

    let stripe_client = Client::new(stripe_secret_key);
    
    // If we have an offer_id but no tier_id/cadence, resolve them from the offer
    let mut resolved_tier_id = payload.tier_id.clone();
    let mut resolved_cadence = payload.cadence.clone();

    if resolved_tier_id.is_none() && payload.offer_id.is_some() {
        if let Some(ref offer_id) = payload.offer_id {
            let offer_info: Option<(String, String)> = sqlx::query_as(
                "SELECT product_id, `interval` FROM offers WHERE id = ?"
            )
            .bind(offer_id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();

            if let Some((pid, interval)) = offer_info {
                resolved_tier_id = Some(pid);
                resolved_cadence = Some(interval);
                eprintln!("[create_stripe_checkout_session] Resolved tier_id {} and cadence {} from offer {}", 
                    resolved_tier_id.as_ref().unwrap(), resolved_cadence.as_ref().unwrap(), offer_id);
            }
        }
    }

    // Determine the Stripe price ID
    let price_id = if let Some(ref pid) = payload.price_id {
        // Direct price ID provided
        Some(pid.clone())
    } else if let (Some(ref tier_id), Some(ref cadence)) = (&resolved_tier_id, &resolved_cadence) {
        // 1. Try resolving via products.monthly_price_id/yearly_price_id
        eprintln!("[create_stripe_checkout_session] Looking up price_id for tier: {}, cadence: {}", tier_id, cadence);
        let mut stripe_price_id: Option<String> = sqlx::query_scalar(
            if cadence == "year" {
                "SELECT spr.stripe_price_id FROM stripe_prices spr JOIN products p ON p.yearly_price_id = spr.id WHERE p.id = ?"
            } else {
                "SELECT spr.stripe_price_id FROM stripe_prices spr JOIN products p ON p.monthly_price_id = spr.id WHERE p.id = ?"
            }
        )
        .bind(tier_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

        if let Some(ref sid) = stripe_price_id {
             eprintln!("[create_stripe_checkout_session] Resolved via products mapping: {}", sid);
        }

        // 2. Fallback: Search via stripe_products mapping if products fields are NULL
        if stripe_price_id.is_none() {
            stripe_price_id = sqlx::query_scalar(
                "SELECT spri.stripe_price_id FROM stripe_prices spri 
                 JOIN stripe_products spro ON spri.stripe_product_id = spro.stripe_product_id 
                 WHERE spro.product_id = ? AND spri.`interval` = ? 
                 ORDER BY spri.created_at DESC LIMIT 1"
            )
            .bind(tier_id)
            .bind(if cadence == "year" { "year" } else { "month" })
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
            
            if let Some(ref sid) = stripe_price_id {
                 eprintln!("[create_stripe_checkout_session] Resolved via fallback mapping: {}", sid);
            }
        }
        
        if stripe_price_id.is_none() {
             eprintln!("[create_stripe_checkout_session] ERROR: No stripe_price_id found for tier {} / cadence {}", tier_id, cadence);
        }
        
        stripe_price_id
    } else {
        None
    };

    let is_donation = payload.r#type.as_deref() == Some("donation");

    let mut create_session = CreateCheckoutSession::new();
    if is_donation {
        create_session.mode = Some(CheckoutSessionMode::Payment);
    } else {
        create_session.mode = Some(CheckoutSessionMode::Subscription);
    }
    create_session.success_url = Some(success_url.as_str());
    create_session.cancel_url = Some(cancel_url.as_str());

    if let Some(email) = &customer_email {
        create_session.customer_email = Some(email.as_str());
    }

    // Handle offer/discount - add to metadata
    if let Some(ref offer_id) = payload.offer_id {
        // Look up offer to get the coupon code
        let offer_code: Option<String> = sqlx::query_scalar!(
            "SELECT code FROM offers WHERE id = ? AND active = 1",
            offer_id
        )
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

            if let Some(code) = offer_code {
                // Add offer to metadata
                let mut metadata = std::collections::HashMap::new();
                metadata.insert("offerId".to_string(), offer_id.clone());
                metadata.insert("offerCode".to_string(), code.clone());
                
                // Add member_id if present
                if let Some(ref mid) = member_id {
                    metadata.insert("member_id".to_string(), mid.clone());
                }

                // Add affiliate code if present in cookie
                if let Some(affiliate_code) = jar.get("cartanza_partner").map(|c| c.value().to_string()) {
                    metadata.insert("affiliate_code".to_string(), affiliate_code);
                }
                
                create_session.metadata = Some(metadata);
                eprintln!("[create_stripe_checkout_session] Applied offer: {} ({})", offer_id, code);
            } else {
                // Add affiliate code even if no offer is applied
                let mut metadata = std::collections::HashMap::new();
                
                if let Some(ref mid) = member_id {
                    metadata.insert("member_id".to_string(), mid.clone());
                }

                if let Some(affiliate_code) = jar.get("cartanza_partner").map(|c| c.value().to_string()) {
                    metadata.insert("affiliate_code".to_string(), affiliate_code);
                }

                if !metadata.is_empty() {
                    create_session.metadata = Some(metadata);
                }
            }
    } else {
        // Add affiliate code / member_id even if no offer_id field in payload
        let mut metadata = std::collections::HashMap::new();
        
        if let Some(ref mid) = member_id {
            metadata.insert("member_id".to_string(), mid.clone());
        }

        if let Some(affiliate_code) = jar.get("cartanza_partner").map(|c| c.value().to_string()) {
            metadata.insert("affiliate_code".to_string(), affiliate_code);
        }

        if !metadata.is_empty() {
            create_session.metadata = Some(metadata);
        }
    }

    if is_donation {
        let raw_amount = state.settings.get_int("donations_suggested_amount").await.unwrap_or(500);
        let amount_in_cents = if raw_amount <= 0 {
            500
        } else if raw_amount == 500 {
            500
        } else {
            raw_amount * 100
        };

        let currency_str = state.settings.get_string("donations_currency").await.unwrap_or(None).unwrap_or_else(|| "USD".to_string());
        let currency = std::str::FromStr::from_str(&currency_str).unwrap_or(stripe::Currency::USD);

        let site_title = state.settings.get_string("title").await.unwrap_or(None).unwrap_or_else(|| "Cartanza".to_string());

        let price_data = stripe::CreateCheckoutSessionLineItemsPriceData {
            currency,
            unit_amount: Some(amount_in_cents),
            product_data: Some(stripe::CreateCheckoutSessionLineItemsPriceDataProductData {
                name: format!("Donation to {}", site_title),
                description: Some("One-time support/donation".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };

        create_session.line_items = Some(vec![stripe::CreateCheckoutSessionLineItems {
            price_data: Some(price_data),
            quantity: Some(1),
            ..Default::default()
        }]);
    } else if let Some(pid) = &price_id {
        create_session.line_items = Some(vec![stripe::CreateCheckoutSessionLineItems {
            price: Some(pid.clone()),
            quantity: Some(1),
            ..Default::default()
        }]);
    }

    match CheckoutSession::create(&stripe_client, create_session).await {
        Ok(checkout_session) => {
            (StatusCode::OK, Json(json!({ "url": checkout_session.url }))).into_response()
        }
        Err(e) => {
            eprintln!("Stripe checkout session error: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"errors": [{"message": "Failed to create checkout session"}]})),
            )
                .into_response()
        }
    }
}

pub async fn get_identity_token(
    State(state): State<Arc<AppState>>,
    session: Session,
) -> impl IntoResponse {
    let member_id: Option<String> = session.get("member_id").await.unwrap_or(None);

    if member_id.is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"errors":[{"message":"Unauthorized"}]}))).into_response();
    }

    let member_id = member_id.unwrap();

    let member = sqlx::query_as::<_, Member>(
        "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ?",
    )
    .bind(&member_id)
    .fetch_optional(&state.db)
    .await;

    let member = match member {
        Ok(Some(m)) => m,
        Ok(None) => {
            return (StatusCode::NOT_FOUND, Json(json!({"errors":[{"message":"Member not found"}]}))).into_response();
        }
        Err(e) => {
            eprintln!("Database error: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Database error"}]}))).into_response();
        }
    };

    let secret = state
        .settings
        .get_string("theme_session_secret")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();

    if secret.is_empty() {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"JWT secret not configured"}]}))).into_response();
    }

    let jwt_service = JwtService::new(secret);
    let token = match jwt_service.create_token(&member.id, &member.email, 1800) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("JWT creation error: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Failed to create token"}]}))).into_response();
        }
    };

    (StatusCode::OK, token).into_response()
}

#[derive(Debug, Deserialize)]
pub struct UpdateSubscriptionRequest {
    pub cancel_at_period_end: Option<bool>,
    pub smart_cancel: Option<bool>,
    pub cancellation_reason: Option<String>,
    #[serde(alias = "priceId")]
    pub price_id: Option<String>,
    #[serde(alias = "tierId")]
    pub tier_id: Option<String>,
    pub cadence: Option<String>,
}

pub async fn update_subscription(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(subscription_id): axum::extract::Path<String>,
    session: Session,
    Json(payload): Json<UpdateSubscriptionRequest>,
) -> impl IntoResponse {
    use crate::services::{stripe_api, member_service};

    let member_id: Option<String> = session.get("member_id").await.unwrap_or(None);

    if member_id.is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"errors":[{"message":"Unauthorized"}]}))).into_response();
    }

    let member_id = member_id.unwrap();

    // Validate: at least one update action must be provided
    if payload.cancel_at_period_end.is_none()
        && payload.smart_cancel.is_none()
        && payload.price_id.is_none()
        && payload.tier_id.is_none()
    {
        return (StatusCode::BAD_REQUEST, Json(json!({"errors":[{"message":"Updating subscription failed!","help":"Request should contain \"cancel_at_period_end\" or \"priceId\" or \"smart_cancel\" field."}]}))).into_response();
    }

    // Validate: cancellation_reason requires cancel or smart_cancel
    if let Some(ref reason) = payload.cancellation_reason {
        let is_cancelling = payload.cancel_at_period_end.unwrap_or(false) || payload.smart_cancel.unwrap_or(false);
        if !is_cancelling {
            return (StatusCode::BAD_REQUEST, Json(json!({"errors":[{"message":"Updating subscription failed!","help":"\"cancellation_reason\" requires \"cancel_at_period_end\" or \"smart_cancel\" to be true."}]}))).into_response();
        }
        if reason.len() > 500 {
            return (StatusCode::BAD_REQUEST, Json(json!({"errors":[{"message":"Updating subscription failed!","help":"\"cancellation_reason\" can be a maximum of 500 characters."}]}))).into_response();
        }
    }

    // Find the subscription in our DB
    struct SubRow {
        id: String,
        subscription_id: String,
        stripe_price_id: Option<String>,
        status: Option<String>,
        plan_id: Option<String>,
        mrr: u32,
    }

    let sub = sqlx::query_as!(
        SubRow,
        "SELECT id, subscription_id, stripe_price_id, status, plan_id, mrr FROM members_stripe_customers_subscriptions WHERE id = ?",
        subscription_id
    )
    .fetch_optional(&state.db)
    .await;

    let sub = match sub {
        Ok(Some(s)) => s,
        Ok(None) => {
            // Fallback: try by Stripe subscription_id
            match sqlx::query_as!(
                SubRow,
                "SELECT id, subscription_id, stripe_price_id, status, plan_id, mrr FROM members_stripe_customers_subscriptions WHERE subscription_id = ?",
                subscription_id
            )
            .fetch_optional(&state.db)
            .await
            {
                Ok(Some(s)) => s,
                Ok(None) => {
                    return (StatusCode::NOT_FOUND, Json(json!({"errors":[{"message":"Subscription not found"}]}))).into_response();
                }
                Err(e) => {
                    eprintln!("[update_subscription] DB error: {}", e);
                    return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Database error"}]}))).into_response();
                }
            }
        }
        Err(e) => {
            eprintln!("[update_subscription] DB error: {}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Database error"}]}))).into_response();
        }
    };

    let stripe_sub_id = &sub.subscription_id;
    let local_sub_id = &sub.id;
    let old_plan_id = sub.plan_id.clone().unwrap_or_default();
    let old_status = sub.status.clone().unwrap_or_default();

    // Get Stripe secret key
    let stripe_secret_key = get_stripe_secret_key(&state).await;
    if stripe_secret_key.is_empty() {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"errors": [{"message": "Stripe is not configured"}]}))).into_response();
    }

    let cancellation_reason = payload.cancellation_reason.clone().unwrap_or_default();
    eprintln!("[update_subscription] Processing request for member_id={}, sub_id={}, payload: {:?}", member_id, stripe_sub_id, payload);

    // Track whether we made a Stripe update that needs syncing
    let mut stripe_updated = false;
    let mut handled_price_change = false;

    // =====================================================
    // 1. Handle price/tier change (High priority)
    // =====================================================
    if payload.tier_id.is_some() || payload.price_id.is_some() {
        // Resolve to a Stripe price ID
        let new_stripe_price_id = if let Some(ref ghost_price_id) = payload.price_id {
            if ghost_price_id.starts_with("price_") {
                Some(ghost_price_id.clone())
            } else {
                // Look up stripe_price_id from Ghost price ID
                sqlx::query_scalar("SELECT stripe_price_id FROM stripe_prices WHERE id = ?")
                    .bind(ghost_price_id)
                    .fetch_optional(&state.db)
                    .await
                    .ok()
                    .flatten()
            }
        } else if let (Some(ref tier_id), Some(ref cadence)) = (&payload.tier_id, &payload.cadence) {
            // 1. Try resolving via products.monthly_price_id/yearly_price_id
            let mut resolved_id: Option<String> = sqlx::query_scalar(
                if cadence == "year" {
                    "SELECT spr.stripe_price_id FROM stripe_prices spr JOIN products p ON p.yearly_price_id = spr.id WHERE p.id = ?"
                } else {
                    "SELECT spr.stripe_price_id FROM stripe_prices spr JOIN products p ON p.monthly_price_id = spr.id WHERE p.id = ?"
                }
            )
            .bind(tier_id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();

            // 2. Fallback: Search via stripe_products mapping if products fields are NULL
            if resolved_id.is_none() {
                resolved_id = sqlx::query_scalar(
                    "SELECT spri.stripe_price_id FROM stripe_prices spri 
                     JOIN stripe_products spro ON spri.stripe_product_id = spro.stripe_product_id 
                     WHERE spro.product_id = ? AND spri.interval = ? 
                     ORDER BY spri.created_at DESC LIMIT 1"
                )
                .bind(tier_id)
                .bind(if cadence == "year" { "year" } else { "month" })
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten();
            }
            resolved_id
        } else {
            None
        };

        let new_stripe_price_id = match new_stripe_price_id {
            Some(pid) => {
                eprintln!("[update_subscription] Resolved new_stripe_price_id: {}", pid);
                pid
            }
            None => {
                eprintln!("[update_subscription] Failed to resolve new_stripe_price_id for tier={:?}, price={:?}", payload.tier_id, payload.price_id);
                return (StatusCode::BAD_REQUEST, Json(json!({"errors": [{"message": "Invalid tier or price"}]}))).into_response();
            }
        };

        // Check if the product/tier is active (not archived)
        let product_active: Option<i8> = sqlx::query_scalar(
            "SELECT p.active FROM products p 
             JOIN stripe_products sp ON sp.product_id = p.id
             JOIN stripe_prices spr ON spr.stripe_product_id = sp.stripe_product_id
             WHERE spr.stripe_price_id = ?"
        )
        .bind(&new_stripe_price_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

        eprintln!("[update_subscription] product_active: {:?}", product_active);

        if product_active == Some(0) {
            eprintln!("[update_subscription] Tier is archived: {}", new_stripe_price_id);
            return (StatusCode::FORBIDDEN, Json(json!({"errors": [{"message": "Tier is archived."}]}))).into_response();
        }

        // Only update if price is different from current
        let current_stripe_price = sub.stripe_price_id.unwrap_or_default();
        eprintln!("[update_subscription] current_stripe_price: {}, new_stripe_price_id: {}", current_stripe_price, new_stripe_price_id);
        
        if new_stripe_price_id != current_stripe_price {
            eprintln!("[update_subscription] Initiating plan change in Stripe for {}", stripe_sub_id);
            // Get the Stripe subscription to find item ID
            let stripe_sub = match stripe_api::get_subscription(&stripe_secret_key, stripe_sub_id).await {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[update_subscription] Stripe retrieval error: {}", e);
                    return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Could not find subscription in Stripe"}]}))).into_response();
                }
            };

            let item_id = stripe_sub["items"]["data"][0]["id"].as_str().unwrap_or("");
            if item_id.is_empty() {
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"No subscription item found"}]}))).into_response();
            }

            // Update the price (also resets cancel_at_period_end and clears metadata)
            if let Err(e) = stripe_api::update_item_price(&stripe_secret_key, stripe_sub_id, item_id, &new_stripe_price_id).await {
                eprintln!("[update_subscription] Stripe price update error: {}", e);
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Could not update plan in Stripe"}]}))).into_response();
            }

            // Remove coupon from subscription
            if let Err(e) = stripe_api::remove_coupon(&stripe_secret_key, stripe_sub_id).await {
                eprintln!("[update_subscription] Warning: Could not remove coupon: {}", e);
                // Non-fatal: continue
            }

            // If subscription was trialing, cancel the trial
            if old_status == "trialing" {
                if let Err(e) = stripe_api::cancel_trial(&stripe_secret_key, stripe_sub_id).await {
                    eprintln!("[update_subscription] Warning: Could not cancel trial: {}", e);
                    // Non-fatal: continue
                }
            }

            stripe_updated = true;
            handled_price_change = true;
            eprintln!("[update_subscription] Successfully changed subscription {} price: {} -> {}", stripe_sub_id, current_stripe_price, new_stripe_price_id);
        } else {
            eprintln!("[update_subscription] Price is already {}. Checking if un-cancellation is needed.", new_stripe_price_id);
            // If the price is the same, we might still need to un-cancel if they requested cancel_at_period_end: false
            if let Some(false) = payload.cancel_at_period_end {
                match stripe_api::continue_at_period_end(&stripe_secret_key, stripe_sub_id).await {
                    Ok(_) => {
                        stripe_updated = true;
                        handled_price_change = true;
                    }
                    Err(e) => {
                        eprintln!("[update_subscription] Stripe continue error: {}", e);
                        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Could not update subscription in Stripe"}]}))).into_response();
                    }
                }
            }
        }
    }

    // =====================================================
    // 2. Handle smart_cancel / cancel_at_period_end (if no price change happened)
    // =====================================================
    if !handled_price_change {
        if payload.smart_cancel.unwrap_or(false) {
            eprintln!("[update_subscription] smart_cancel for {}", stripe_sub_id);

            if old_status == "past_due" || old_status == "unpaid" {
                // Immediate cancellation for past_due/unpaid subscriptions
                eprintln!("[update_subscription] Immediately cancelling past_due/unpaid subscription {}", stripe_sub_id);
                match stripe_api::cancel_subscription(&stripe_secret_key, stripe_sub_id).await {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("[update_subscription] Stripe cancel error: {}", e);
                        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Could not cancel subscription in Stripe"}]}))).into_response();
                    }
                }
            } else {
                // Cancel at period end for active/trialing subscriptions
                match stripe_api::cancel_at_period_end(&stripe_secret_key, stripe_sub_id, &cancellation_reason).await {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("[update_subscription] Stripe cancel error: {}", e);
                        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Could not update subscription in Stripe"}]}))).into_response();
                    }
                }
            }

            // Record cancel event
            let _ = state.member_events_service.log_cancel_event(&member_id, &old_plan_id).await;
            stripe_updated = true;
        }
        else if let Some(cancel_at_period_end) = payload.cancel_at_period_end {
            if cancel_at_period_end {
                match stripe_api::cancel_at_period_end(&stripe_secret_key, stripe_sub_id, &cancellation_reason).await {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("[update_subscription] Stripe error: {}", e);
                        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Could not update subscription in Stripe"}]}))).into_response();
                    }
                }
                // Record cancel event
                let _ = state.member_events_service.log_cancel_event(&member_id, &old_plan_id).await;
            } else {
                // Un-cancel: continue at period end
                match stripe_api::continue_at_period_end(&stripe_secret_key, stripe_sub_id).await {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("[update_subscription] Stripe continue error: {}", e);
                        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors":[{"message":"Could not update subscription in Stripe"}]}))).into_response();
                    }
                }
            }
            stripe_updated = true;
        }
    }

    // =====================================================
    // 4. Post-update: Full sync from Stripe + reconciliation
    // =====================================================
    if stripe_updated {
        // Re-fetch the subscription from Stripe to get the authoritative state
        match stripe_api::get_subscription(&stripe_secret_key, stripe_sub_id).await {
            Ok(fresh_sub) => {
                // Sync ALL subscription fields from Stripe to local DB
                if let Err(e) = member_service::sync_subscription_from_stripe(&state, &fresh_sub, local_sub_id).await {
                    eprintln!("[update_subscription] Warning: Failed to sync subscription from Stripe: {}", e);
                }

                // Record paid subscription event if MRR or plan changed
                let new_price_id = fresh_sub["items"]["data"][0]["price"]["id"]
                    .as_str().unwrap_or("");
                let new_status = fresh_sub["status"].as_str().unwrap_or("");
                let currency = fresh_sub["items"]["data"][0]["price"]["currency"]
                    .as_str().unwrap_or("usd");
                let new_amount = fresh_sub["items"]["data"][0]["price"]["unit_amount"]
                    .as_i64().unwrap_or(0) as i32;
                let new_interval = fresh_sub["items"]["data"][0]["price"]["recurring"]["interval"]
                    .as_str().unwrap_or("month");
                let new_cancel = fresh_sub["cancel_at_period_end"].as_bool().unwrap_or(false);

                let old_mrr = sub.mrr as i32;
                let new_mrr = member_service::calculate_mrr(new_interval, new_amount, new_status, new_cancel);
                let mrr_delta = new_mrr - old_mrr;

                if new_price_id != old_plan_id || mrr_delta != 0 || new_status != old_status {
                    let _ = state.member_events_service.log_paid_subscription_event(
                        &member_id,
                        Some(local_sub_id.as_str()),
                        Some(old_plan_id.as_str()),
                        Some(new_price_id),
                        currency,
                        mrr_delta,
                        Some(if new_status == "canceled" { "expired" } else { "updated" })
                    ).await;
                }
            }
            Err(e) => {
                eprintln!("[update_subscription] Warning: Failed to re-fetch subscription from Stripe: {}", e);
            }
        }

        // Reconcile products (members_products)
        if let Err(e) = member_service::link_member_product(&state, &member_id).await {
            eprintln!("[update_subscription] Warning: Error reconciling products: {}", e);
        }

        // Update member status (free/paid/comped)
        if let Err(e) = member_service::update_member_status(&state, &member_id).await {
            eprintln!("[update_subscription] Warning: Error updating member status: {}", e);
        }
    }

    // Return 204 No Content to match Node.js behavior
    StatusCode::NO_CONTENT.into_response()
}


#[derive(Debug, Deserialize)]
pub struct UpdateEmailRequest {
    pub email: String,
}

pub async fn update_email(
    State(state): State<Arc<AppState>>,
    session: Session,
    Json(payload): Json<UpdateEmailRequest>,
) -> impl IntoResponse {
    let member_id: Option<String> = session.get("member_id").await.unwrap_or(None);

    if member_id.is_none() {
        return (StatusCode::UNAUTHORIZED, Json(json!({"errors":[{"message":"Unauthorized"}]}))).into_response();
    }

    let member_id = member_id.unwrap();
    let new_email = payload.email;

    if new_email.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({"errors": [{"message": "Email is required"}]}))).into_response();
    }

    // Check if email is already taken (outside tx — read-only)
    let existing = sqlx::query_scalar!(
        "SELECT id FROM members WHERE email = ?",
        new_email.to_lowercase()
    )
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    if existing.is_some() {
        return (StatusCode::FORBIDDEN, Json(json!({"errors": [{"message": "Email is already in use"}]}))).into_response();
    }

    // --- Transaction: update email in members + stripe customers ---
    let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
        let mut tx = state.db.begin().await?;

        sqlx::query(
            "UPDATE members SET email = ? WHERE id = ?"
        )
        .bind(new_email.to_lowercase())
        .bind(&member_id)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE members_stripe_customers SET email = ? WHERE member_id = ?"
        )
        .bind(new_email.to_lowercase())
        .bind(&member_id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }.await;

    match tx_result {
        Ok(_) => {
            tracing::info!(member_id = %member_id, new_email = %new_email, "Member email updated");
            (StatusCode::OK, Json(json!({"success": true, "email": new_email}))).into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, member_id = %member_id, "Failed to update member email");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"errors": [{"message": "Failed to update email"}]}))).into_response()
        }
    }
    // --- End transaction ---
}

pub async fn delete_session(session: Session) -> impl IntoResponse {
    session.clear().await;
    StatusCode::NO_CONTENT
}
