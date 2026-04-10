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
use regex::Regex;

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
    tracing::debug!("Affiliate tracking middleware hit: path={}", req.uri().path());
    // 1. Extract affiliate code from URL or cookie
    let affiliate_code = query.affiliate_code
        .clone()
        .or_else(|| jar.get("cartanza_partner").map(|c| c.value().to_string()));

    let mut affiliate_to_save = None;

    if let Some(code) = affiliate_code {
        tracing::info!("Affiliate code found: {}", code);
        // 2. Validate code format
        if is_valid_affiliate_code(&code) {
            tracing::info!("Affiliate code valid: {}", code);
            affiliate_to_save = Some(code.clone());
            
            // Insert into request extensions for downstream use (e.g. checkout)
            req.extensions_mut().insert(AffiliateContext { code: code.clone() });

            // 3. Record click (asynchronously)
            // Get IP and other info for attribution
            let ip_address = req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
                .map(|addr| addr.0.ip().to_string());
            
            let user_agent = req.headers().get(axum::http::header::USER_AGENT)
                .and_then(|h| h.to_str().ok().map(|s| s.to_string()));
            
            let referrer_url = req.headers().get(axum::http::header::REFERER)
                .and_then(|h| h.to_str().ok().map(|s| s.to_string()));

            tracing::info!("Recording affiliate click: code={}, ip={:?}, ua={:?}, ref={:?}", code, ip_address, user_agent, referrer_url);

            let state_clone = state.clone();
            let code_clone = code.clone();
            
            tokio::spawn(async move {
                if let Err(e) = AffiliateTrackingService::record_click(
                    &state_clone, 
                    &code_clone, 
                    ip_address.as_deref(), 
                    user_agent.as_deref(), 
                    referrer_url.as_deref()
                ).await {
                    tracing::debug!("Affiliate click record skipped or failed: {}", e);
                }
            });
        }
    }

    // Continue with the request
    let mut response = next.run(req).await;
    
    // 4. Update cookie in the response if we have a valid affiliate code
    if let Some(code) = affiliate_to_save {
        let cookie = Cookie::build(("cartanza_partner", code))
            .path("/")
            .max_age(session_time::Duration::days(30))
            .http_only(true)
            .build();
            
        if let Ok(value) = cookie.to_string().parse() {
            response.headers_mut().append(axum::http::header::SET_COOKIE, value);
        }
    }

    response
}

fn is_valid_affiliate_code(code: &str) -> bool {
    let re = Regex::new(r"(?i)^[A-Z0-9_-]{5,15}$").unwrap();
    re.is_match(code)
}
