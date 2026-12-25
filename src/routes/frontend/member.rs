//! Member route - Member session and profile.
//! 
//! Handles member authentication via magic links and session management.
//! Used for member-only content access.

use crate::models::{AppState, Member, Subscription, Tier, StripePrice};
use crate::services::jwt_service::JwtService;
use crate::validation;
use axum::{
    extract::{Query, State},
    response::{IntoResponse, Redirect},
};
use serde::Deserialize;
use std::sync::Arc;
use tower_sessions::Session;

#[derive(Deserialize)]
pub struct MagicLinkParams {
    pub token: Option<String>,
    pub action: Option<String>,
    pub r: Option<String>,
}

pub async fn member_session_handler(
    State(state): State<Arc<AppState>>,
    session: Session,
    Query(params): Query<MagicLinkParams>,
) -> impl IntoResponse {
    let site_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let site_url = site_url.trim_end_matches('/');

    // 1. Check for token
    let token = match params.token {
        Some(t) => t,
        None => return Redirect::to("/?success=false").into_response(),
    };

    // 2. Validate token format
    if !validation::validate_jwt(&token) {
        return Redirect::to("/?success=false").into_response();
    }

    // 2. Validate token (fail closed if secret is missing or too short)
    let secret = match state
        .settings
        .get_string("theme_session_secret")
        .await
        .ok()
        .flatten()
    {
        Some(s) if s.len() >= 32 => s,
        _ => {
            tracing::error!("theme_session_secret is missing or too short; refusing magic link login");
            return Redirect::to("/?success=false").into_response();
        }
    };
    let jwt_service = JwtService::new(secret);

    let claims = match jwt_service.validate_token(&token) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Token validation failed: {}", e);
            return Redirect::to("/?success=false").into_response();
        }
    };

    // 3. Fetch member
    let member = sqlx::query_as::<_, Member>(
        "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ? OR email = ?",
    )
    .bind(&claims.sub)
    .bind(&claims.email)
    .fetch_optional(&state.db)
    .await;

    match member {
        Ok(Some(mut m)) => {
            // Fetch subscriptions to ensure they are available in session if needed, 
            // though load_member handles it for every request.
            m.subscriptions = Some(fetch_member_subscriptions(&state, &m.id).await);
            // 4. Create session (cycle session ID to prevent session fixation)
            let _ = session.cycle_id().await;
            if let Err(e) = session.insert("member_id", &m.id).await {
                eprintln!("Failed to insert member_id into session: {}", e);
                return Redirect::to("/?success=false").into_response();
            }

            // Log login event
            let _ = state.member_events_service.log_login_event(&m.id).await;

            // 5. Handle redirection (strict origin check to prevent open redirects)
            let mut redirect_url = if let Some(r) = params.r {
                if r.starts_with('/') && !r.starts_with("//") {
                    format!("{}{}", site_url, r)
                } else if let (Ok(parsed), Ok(site)) = (url::Url::parse(&r), url::Url::parse(site_url)) {
                    if parsed.scheme() == site.scheme()
                        && parsed.host_str() == site.host_str()
                        && parsed.port_or_known_default() == site.port_or_known_default()
                    {
                        r
                    } else {
                        format!("{}/", site_url)
                    }
                } else {
                    format!("{}/", site_url)
                }
            } else {
                format!("{}/", site_url)
            };

            // Add success and action params
            let connector = if redirect_url.contains('?') { "&" } else { "?" };
            redirect_url = format!("{}{}success=true", redirect_url, connector);

            if params.action.as_deref() == Some("signin") {
                redirect_url = format!("{}&action=signin", redirect_url);
            }

            Redirect::to(&redirect_url).into_response()
        }
        Ok(None) => {
            eprintln!("Member not found for claims: {:?}", claims);
            Redirect::to("/?success=false").into_response()
        }
        Err(e) => {
            eprintln!("Database error: {}", e);
            Redirect::to("/?success=false").into_response()
        }
    }
}

#[derive(Clone)]
pub struct CurrentMember(pub Member);

pub async fn load_member(
    State(state): State<Arc<AppState>>,
    session: Session,
    mut req: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> impl IntoResponse {
    let member_id: Option<String> = session.get("member_id").await.unwrap_or(None);

    if let Some(id) = member_id {
        let member = sqlx::query_as::<_, Member>(
            "SELECT id, uuid, email, name, status, created_at FROM members WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&state.db)
        .await;

        if let Ok(Some(mut m)) = member {
            m.subscriptions = Some(fetch_member_subscriptions(&state, &m.id).await);
            req.extensions_mut().insert(CurrentMember(m));
        }
    }

    next.run(req).await
}

pub async fn fetch_member_subscriptions(state: &AppState, member_id: &str) -> Vec<Subscription> {
    let rows = sqlx::query!(
        r#"
        SELECT 
            s.id as sub_id, s.status as sub_status, s.start_date as sub_start_date, s.current_period_end as sub_expiry,
            s.trial_start_at as sub_trial_start, s.trial_end_at as sub_trial_end,
            s.cancel_at_period_end as sub_cancel_at_period_end, s.cancellation_reason as sub_cancellation_reason,
            s.default_payment_card_last4 as sub_card_last4,
            t.id as tier_id, t.name as tier_name, t.slug as tier_slug, t.welcome_page_url as tier_welcome,
            t.active as tier_active, t.visibility as tier_visibility, t.trial_days as tier_trial_days,
            t.description as tier_description, t.type as tier_type, t.currency as tier_currency,
            t.monthly_price as tier_monthly_price, t.yearly_price as tier_yearly_price,
            t.created_at as tier_created_at, t.updated_at as tier_updated_at,
            t.monthly_price_id as tier_monthly_price_id, t.yearly_price_id as tier_yearly_price_id,
            p.id as plan_id, p.stripe_price_id as p_stripe_price_id, p.nickname as plan_nickname, p.amount as plan_amount, 
            p.currency as plan_currency, p.type as plan_type, p.interval as plan_interval,
            p.active as plan_active, p.stripe_product_id as p_stripe_product_id
        FROM members_stripe_customers_subscriptions s
        JOIN stripe_prices p ON s.stripe_price_id = p.stripe_price_id
        JOIN stripe_products sp ON p.stripe_product_id = sp.stripe_product_id
        JOIN products t ON sp.product_id = t.id
        WHERE s.customer_id IN (SELECT customer_id FROM members_stripe_customers WHERE member_id = ?)
        ORDER BY 
            (t.id IN (SELECT product_id FROM members_products WHERE member_id = ?)) DESC,
            CASE s.status
                WHEN 'active' THEN 1
                WHEN 'trialing' THEN 2
                WHEN 'past_due' THEN 3
                WHEN 'unpaid' THEN 4
                WHEN 'canceled' THEN 5
                WHEN 'incomplete' THEN 6
                ELSE 7
            END,
            s.start_date DESC
        "#,
        member_id,
        member_id
    )
    .fetch_all(&state.db)
    .await;

    match rows {
        Ok(rows) => rows
            .into_iter()
            .map(|row| Subscription {
                id: row.sub_id,
                status: row.sub_status,
                start_date: row.sub_start_date,
                trial_start_at: row.sub_trial_start,
                trial_end_at: row.sub_trial_end,
                current_period_end: Some(row.sub_expiry),
                cancellation_reason: row.sub_cancellation_reason,
                cancel_at_period_end: row.sub_cancel_at_period_end != 0,
                default_payment_card_last4: row.sub_card_last4,
                tier: Tier {
                    id: row.tier_id,
                    name: row.tier_name,
                    slug: row.tier_slug,
                    active: row.tier_active,
                    welcome_page_url: row.tier_welcome,
                    visibility: row.tier_visibility,
                    trial_days: row.tier_trial_days,
                    description: row.tier_description,
                    r#type: row.tier_type,
                    currency: row.tier_currency,
                    monthly_price: row.tier_monthly_price,
                    yearly_price: row.tier_yearly_price,
                    created_at: row.tier_created_at,
                    updated_at: row.tier_updated_at,
                    monthly_price_id: row.tier_monthly_price_id,
                    yearly_price_id: row.tier_yearly_price_id,
                    expiry_at: Some(row.sub_expiry),
                    benefits: None,
                },
                plan: StripePrice {
                    id: row.plan_id,
                    stripe_price_id: row.p_stripe_price_id.clone(),
                    nickname: row.plan_nickname.filter(|s| !s.is_empty()).or(row.plan_interval.clone()).map(|s| {
                        let mut c = s.chars();
                        match c.next() {
                            None => String::new(),
                            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        }
                    }),
                    amount: row.plan_amount,
                    currency: row.plan_currency,
                    r#type: row.plan_type,
                    r#interval: row.plan_interval,
                    active: row.plan_active as i8,
                    stripe_product_id: row.p_stripe_product_id,
                },
            })
            .collect(),
        Err(e) => {
            eprintln!("Error fetching subscriptions: {}", e);
            vec![]
        }
    }
}
