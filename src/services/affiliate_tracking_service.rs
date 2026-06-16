//! Affiliate tracking service.
//! 
//! Handles affiliate click tracking and conversion recording.

use crate::models::{AppState, CartanzaAffiliate};
use sqlx::query_as;
use std::sync::Arc;
use chrono::Utc;

pub struct AffiliateTrackingService;

impl AffiliateTrackingService {
    pub async fn record_click(
        state: &Arc<AppState>,
        affiliate_code: &str,
        ip_address: Option<&str>,
        user_agent: Option<&str>,
        referrer_url: Option<&str>,
    ) -> Result<(), String> {
        // Look up affiliate by code
        let affiliate = query_as::<_, CartanzaAffiliate>(
            "SELECT id as id, member_id, affiliate_code, payment_method, payment_details, social_media_links, commission_rate, status, terms_agreed, created_at, updated_at, discounts_id FROM cartanza_affiliates WHERE affiliate_code = ?"
        )
        .bind(affiliate_code)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| format!("Database error: {}", e))?;

        let affiliate = match affiliate {
            Some(a) => a,
            None => return Err("Affiliate not found".to_string()),
        };

        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        sqlx::query!(
            "INSERT INTO cartanza_affiliate_clicks (id, affiliates_id, ip_address, user_agent, referrer_url, created_at) VALUES (?, ?, ?, ?, ?, ?)",
            id,
            affiliate.id,
            ip_address,
            user_agent,
            referrer_url,
            now
        )
        .execute(&state.db)
        .await
        .map_err(|e| format!("Failed to record click: {}", e))?;

        Ok(())
    }
}
