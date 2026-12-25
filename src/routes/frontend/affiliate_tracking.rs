use axum::{
    body::Body,
    extract::{Query, State},
    http::Request,
    middleware::Next,
    response::Response,
};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use std::sync::Arc;
use crate::models::AppState;
use crate::services::affiliate_tracking_service::AffiliateTrackingService;

#[derive(serde::Deserialize)]
pub struct AffiliateQuery {
    pub(crate) affiliate_code: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AffiliateContext {
    pub code: String,
}

/// Middleware to track affiliate clicks.
pub async fn affiliate_tracking_middleware(
    State(state): State<Arc<AppState>>,
    jar: CookieJar,
    Query(query): Query<AffiliateQuery>,
    mut req: Request<Body>,
    next: Next,
) -> Response {
    let mut affiliate_to_save = None;

    if let Some(code) = query.affiliate_code.as_deref() {
        // Referral landing via query param: validate, attribute, record click once, and set cookie
        if is_valid_affiliate_code(code) {
            let code_owned = code.to_string();
            affiliate_to_save = Some(code_owned.clone());
            req.extensions_mut().insert(AffiliateContext { code: code_owned.clone() });

            let ip_address = req
                .extensions()
                .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                .map(|addr| addr.0.ip().to_string());
            let user_agent = req
                .headers()
                .get(axum::http::header::USER_AGENT)
                .and_then(|h| h.to_str().ok().map(|s| s.to_string()));
            let referrer_url = req
                .headers()
                .get(axum::http::header::REFERER)
                .and_then(|h| h.to_str().ok().map(|s| s.to_string()));

            let state_clone = state.clone();
            tokio::spawn(async move {
                if let Err(e) = AffiliateTrackingService::record_click(
                    &state_clone,
                    &code_owned,
                    ip_address.as_deref(),
                    user_agent.as_deref(),
                    referrer_url.as_deref(),
                )
                .await
                {
                    tracing::debug!("Affiliate click record skipped or failed: {}", e);
                }
            });
        }
    } else if let Some(cookie_code) = jar.get("cartanza_partner").map(|c| c.value()) {
        // Returning visitor with cookie: attach attribution context without writing to DB or re-setting cookie
        if is_valid_affiliate_code(cookie_code) {
            req.extensions_mut().insert(AffiliateContext {
                code: cookie_code.to_string(),
            });
        }
    }

    // Continue with the request
    let mut response = next.run(req).await;

    // Only emit Set-Cookie on referral landing (preserves CDN/proxy cacheability for normal pageviews)
    if let Some(code) = affiliate_to_save {
        let cookie = Cookie::build(("cartanza_partner", code))
            .path("/")
            .max_age(session_time::Duration::days(30))
            .http_only(true)
            .same_site(tower_sessions::cookie::SameSite::Lax)
            .build();

        if let Ok(value) = cookie.to_string().parse() {
            response.headers_mut().append(axum::http::header::SET_COOKIE, value);
        }
    }

    response
}

fn is_valid_affiliate_code(code: &str) -> bool {
    (5..=15).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
