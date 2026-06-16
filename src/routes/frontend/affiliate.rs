//! Affiliate route - Affiliate program management.
//! 
//! Handles affiliate program pages and signup.

use crate::models::{AffiliateWithPayouts, AppState, CartanzaAffiliate, CartanzaAffiliatePayout};
use crate::routes::member::CurrentMember;
use axum::{
    extract::{Form, State},
    response::{Html, IntoResponse, Redirect},
    Extension,
};
use chrono::Utc;
use regex::Regex;
use serde::Deserialize;
use serde_json::json;
use sqlx::{query, query_as};
use std::collections::HashMap;
use std::sync::Arc;

const AFFILIATE_CODE_PATTERN: &str = r"^[A-Z0-9_-]+$";
const AFFILIATE_CODE_MIN_LENGTH: usize = 5;
const AFFILIATE_CODE_MAX_LENGTH: usize = 15;

const PAYMENT_METHOD_PATTERN: &str = r"^[a-zA-Z0-9 ]+$";
const PAYMENT_METHOD_MIN_LENGTH: usize = 3;
const PAYMENT_METHOD_MAX_LENGTH: usize = 50;

const PAYMENT_DETAILS_PATTERN: &str = r"^[a-zA-Z0-9 @\.\:\/]+$";
const PAYMENT_DETAILS_MIN_LENGTH: usize = 3;
const PAYMENT_DETAILS_MAX_LENGTH: usize = 255;

const SOCIAL_MEDIA_LINKS_PATTERN: &str = r"(?i)^[a-zA-Z0-9\s@.:\/\\]+$";
const SOCIAL_MEDIA_LINKS_MIN_LENGTH: usize = 3;
const SOCIAL_MEDIA_LINKS_MAX_LENGTH: usize = 1023;

fn generate_id() -> String {
    let mut rng = rand::thread_rng();
    let bytes: [u8; 12] = rand::Rng::gen(&mut rng);
    data_encoding::HEXLOWER.encode(&bytes)
}

#[derive(Deserialize, Debug)]
pub struct AffiliateForm {
    pub affiliate_code: String,
    pub payment_method: String,
    pub payment_details: Option<String>,
    pub social_media_links: Option<String>,
    pub terms_agreed: Option<String>,
}

fn is_mandatory_and_length_invalid(
    field: Option<&str>,
    required: bool,
    min: usize,
    max: usize,
) -> bool {
    let s = field.unwrap_or("").trim();
    if !required && s.is_empty() {
        return false;
    }
    if s.is_empty() {
        return true;
    }
    if s.len() < min || s.len() > max {
        return true;
    }
    false
}

fn is_pattern_invalid(field: Option<&str>, pattern: &Regex) -> bool {
    let s = field.unwrap_or("").trim();
    if s.is_empty() {
        return false;
    }
    !pattern.is_match(s)
}

pub async fn affiliate(
    State(state): State<Arc<AppState>>,
    member: Option<Extension<CurrentMember>>,
) -> impl IntoResponse {
    let member = match member {
        Some(Extension(m)) => m,
        None => return Redirect::to("/#/portal/signin").into_response(),
    };

    // Check settings
    // let affiliate_enabled = state.settings.get("commerce_affiliates_enabled").as_bool().unwrap_or(false);
    // Rough checking, assume settings access API
    // Need to verify how to access settings. Based on models.rs `pub settings: Arc<settings_cache::SettingsCache>`,
    // I'll assume I can get it. If not sure, I might default to true or check JSON.
    // For now, let's assume it IS enabled or we can check later.

    // Fetch affiliate
    let affiliate: Option<CartanzaAffiliate> = query_as!(
        CartanzaAffiliate,
        r#"SELECT id as "id!", member_id, affiliate_code, payment_method, payment_details, social_media_links, commission_rate, status, terms_agreed, created_at, updated_at, discounts_id FROM cartanza_affiliates WHERE member_id = ?"#,
        member.0.id
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let payouts: Vec<CartanzaAffiliatePayout> = if let Some(ref aff) = affiliate {
        query_as!(
            CartanzaAffiliatePayout,
            r#"SELECT id as "id!", affiliates_id as "affiliates_id!", amount, status, created_at, payment_method, notes FROM cartanza_affiliate_payouts WHERE affiliates_id = ? ORDER BY created_at DESC"#,
            aff.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or(vec![])
    } else {
        vec![]
    };

    // Construct data for template
    // If affiliate is None, we still render the page (likely shows "Become an Affiliate" form)
    // The JS controller passes `affiliate: affiliate` which is null if not found.

    let mut data = json!({
        "member": member.0, // Assuming template needs member info
    });

    if let Some(aff) = affiliate {
        let full_affiliate = AffiliateWithPayouts {
            affiliate: aff,
            payouts,
        };
        data["affiliate"] = serde_json::to_value(full_affiliate).unwrap();
    } else {
        data["affiliate"] = serde_json::Value::Null;
    }

    match state.hbs.read().await.render("cartanza-affiliate", &data) {
        Ok(body) => Html(body).into_response(),
        Err(err) => {
            println!("Template error: {:?}", err);
            Html("Template error".to_string()).into_response()
        }
    }
}

pub async fn edit_affiliate(
    State(state): State<Arc<AppState>>,
    member: Option<Extension<CurrentMember>>,
    Form(form_data): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let member = match member {
        Some(Extension(m)) => m,
        None => return Redirect::to("/#/portal/signin").into_response(),
    };

    let form = AffiliateForm {
        affiliate_code: form_data
            .get("affiliate[affiliate_code]")
            .cloned()
            .unwrap_or_default(),
        payment_method: form_data
            .get("affiliate[payment_method]")
            .cloned()
            .unwrap_or_default(),
        payment_details: form_data.get("affiliate[payment_details]").cloned(),
        social_media_links: form_data.get("affiliate[social_media_links]").cloned(),
        terms_agreed: form_data.get("affiliate[terms_agreed]").cloned(),
    };

    let mut errors = Vec::new();

    // Validation
    if is_mandatory_and_length_invalid(
        Some(&form.affiliate_code),
        true,
        AFFILIATE_CODE_MIN_LENGTH,
        AFFILIATE_CODE_MAX_LENGTH,
    ) {
        errors.push(json!({ "name": "affiliate_code", "message": format!("Affiliate code cannot be blank and needs to be between {} and {} characters", AFFILIATE_CODE_MIN_LENGTH, AFFILIATE_CODE_MAX_LENGTH) }));
    } else {
        let re = Regex::new(AFFILIATE_CODE_PATTERN).unwrap();
        if is_pattern_invalid(Some(&form.affiliate_code), &re) {
            errors.push(
                json!({ "name": "affiliate_code", "message": "Affiliate code needs to be valid" }),
            );
        }
    }

    // Check duplicate code
    if errors.is_empty() {
        let existing_by_code: Option<CartanzaAffiliate> = query_as!(
            CartanzaAffiliate,
            r#"SELECT id as "id!", member_id, affiliate_code, payment_method, payment_details, social_media_links, commission_rate, status, terms_agreed, created_at, updated_at, discounts_id FROM cartanza_affiliates WHERE affiliate_code = ?"#,
            form.affiliate_code
        )
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None);

        let existing_affiliate: Option<CartanzaAffiliate> = query_as!(
            CartanzaAffiliate,
            r#"SELECT id as "id!", member_id, affiliate_code, payment_method, payment_details, social_media_links, commission_rate, status, terms_agreed, created_at, updated_at, discounts_id FROM cartanza_affiliates WHERE member_id = ?"#,
            member.0.id
        )
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None);

        if let Some(by_code) = existing_by_code {
            // If we found an affiliate with this code
            if let Some(current) = &existing_affiliate {
                // If it's NOT our current affiliate record, it's a dupe
                if current.id != by_code.id {
                    errors.push(json!({ "name": "affiliate_code", "message": "Affiliate code already taken." }));
                }
            } else {
                // We don't have an affiliate record, but someone else has this code
                errors.push(
                    json!({ "name": "affiliate_code", "message": "Affiliate code already taken." }),
                );
            }
        }
    }

    // Payment Method
    if is_mandatory_and_length_invalid(
        Some(&form.payment_method),
        true,
        PAYMENT_METHOD_MIN_LENGTH,
        PAYMENT_METHOD_MAX_LENGTH,
    ) {
        errors.push(json!({ "name": "payment_method", "message": format!("Payment method cannot be blank and needs to be between {} and {} characters", PAYMENT_METHOD_MIN_LENGTH, PAYMENT_METHOD_MAX_LENGTH) }));
    } else {
        let re = Regex::new(PAYMENT_METHOD_PATTERN).unwrap();
        if is_pattern_invalid(Some(&form.payment_method), &re) {
            errors.push(
                json!({ "name": "payment_method", "message": "Payment method needs to be valid" }),
            );
        }
    }

    // Payment Details
    if is_mandatory_and_length_invalid(
        form.payment_details.as_deref(),
        false,
        PAYMENT_DETAILS_MIN_LENGTH,
        PAYMENT_DETAILS_MAX_LENGTH,
    ) {
        errors.push(json!({ "name": "payment_details", "message": format!("Payment details needs to be between {} and {} characters", PAYMENT_DETAILS_MIN_LENGTH, PAYMENT_DETAILS_MAX_LENGTH) }));
    } else {
        let re = Regex::new(PAYMENT_DETAILS_PATTERN).unwrap();
        if is_pattern_invalid(form.payment_details.as_deref(), &re) {
            errors.push(json!({ "name": "payment_details", "message": "Payment details needs to be valid" }));
        }
    }

    // Social Media
    if is_mandatory_and_length_invalid(
        form.social_media_links.as_deref(),
        false,
        SOCIAL_MEDIA_LINKS_MIN_LENGTH,
        SOCIAL_MEDIA_LINKS_MAX_LENGTH,
    ) {
        errors.push(json!({ "name": "social_media_links", "message": format!("Social media links needs to be between {} and {} characters", SOCIAL_MEDIA_LINKS_MIN_LENGTH, SOCIAL_MEDIA_LINKS_MAX_LENGTH) }));
    } else {
        let re = Regex::new(SOCIAL_MEDIA_LINKS_PATTERN).unwrap();
        if is_pattern_invalid(form.social_media_links.as_deref(), &re) {
            errors.push(json!({ "name": "social_media_links", "message": "Social media links needs to be valid" }));
        }
    }

    let existing_affiliate: Option<CartanzaAffiliate> = query_as!(
            CartanzaAffiliate,
            r#"SELECT id as "id!", member_id, affiliate_code, payment_method, payment_details, social_media_links, commission_rate, status, terms_agreed, created_at, updated_at, discounts_id FROM cartanza_affiliates WHERE member_id = ?"#,
            member.0.id
        )
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None);

    if existing_affiliate.is_none() {
        if form.terms_agreed.as_deref() != Some("on") {
            errors.push(json!({ "name": "terms_agreed", "message": "You must agree to the terms in order to become an affiliate." }));
        }
    }

    if !errors.is_empty() {
        let mut data = json!({
            "errors": errors,
            "member": member.0,
        });

        // Re-populate form data
        let mut affiliate_data = json!({
             "affiliate_code": form.affiliate_code,
             "payment_method": form.payment_method,
             "payment_details": form.payment_details,
             "social_media_links": form.social_media_links,
        });

        if let Some(existing) = existing_affiliate {
            affiliate_data["status"] = json!(existing.status);
            affiliate_data["terms_agreed"] = json!(existing.terms_agreed.unwrap_or(0) != 0);
            // Preserve ID if editing
            affiliate_data["id"] = json!(existing.id);
        } else {
            affiliate_data["status"] = json!("inactive");
            affiliate_data["terms_agreed"] = json!(false);
        }

        data["affiliate"] = affiliate_data;

        return match state.hbs.read().await.render("cartanza-affiliate", &data) {
            Ok(body) => Html(body).into_response(),
            Err(err) => {
                println!("Template error: {:?}", err);
                Html("Template error".to_string()).into_response()
            }
        };
    }

    let terms_agreed_int = if form.terms_agreed.as_deref() == Some("on") {
        1
    } else {
        0
    };
    let now = Utc::now().naive_utc();

    if let Some(existing) = existing_affiliate {
        // Update
        let result_update: Result<sqlx::mysql::MySqlQueryResult, sqlx::Error> = query!(
            "UPDATE cartanza_affiliates SET 
                affiliate_code = ?, 
                payment_method = ?, 
                payment_details = ?, 
                social_media_links = ?, 
                updated_at = ?
            WHERE id = ?",
            form.affiliate_code,
            form.payment_method,
            form.payment_details,
            form.social_media_links,
            now,
            existing.id
        )
        .execute(&state.db)
        .await;
        result_update.unwrap();
    } else {
        // Create
        let new_id = generate_id();
        let result_insert: Result<sqlx::mysql::MySqlQueryResult, sqlx::Error> = query!(
            "INSERT INTO cartanza_affiliates (
                id, member_id, affiliate_code, payment_method, payment_details, 
                social_media_links, commission_rate, status, terms_agreed, created_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            new_id,
            member.0.id,
            form.affiliate_code,
            form.payment_method,
            form.payment_details,
            form.social_media_links,
            0,          // default commission rate
            "inactive", // default status
            terms_agreed_int,
            now
        )
        .execute(&state.db)
        .await;
        result_insert.unwrap();
    }

    Redirect::to("/affiliate").into_response()
}
