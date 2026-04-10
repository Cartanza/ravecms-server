//! Content API: Settings endpoint.
//! 
//! Read-only endpoint for retrieving public site settings.
//! Returns site configuration and members settings.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /settings/` - Get public site settings

use crate::api::common::absolute_url;
use crate::models::AppState;
use axum::{extract::State, Json};
use serde_json::{json, Value};
use std::sync::Arc;

const SETTINGS_WHITELIST: &[&str] = &[
    "title",
    "description",
    "logo",
    "icon",
    "accent_color",
    "cover_image",
    "facebook",
    "twitter",
    "lang",
    "locale",
    "timezone",
    "codeinjection_head",
    "codeinjection_foot",
    "navigation",
    "secondary_navigation",
    "meta_title",
    "meta_description",
    "og_image",
    "og_title",
    "og_description",
    "twitter_image",
    "twitter_title",
    "twitter_description",
    "members_support_address",
    "members_enabled",
    "allow_self_signup",
    "members_invite_only",
    "members_signup_access",
    "paid_members_enabled",
    "firstpromoter_account",
    "portal_button_style",
    "portal_button_signup_text",
    "portal_button_icon",
    "portal_signup_terms_html",
    "portal_signup_checkbox_required",
    "portal_plans",
    "portal_default_plan",
    "portal_name",
    "portal_button",
    "comments_enabled",
    "recommendations_enabled",
    "outbound_link_tagging",
    "default_email_address",
    "support_email_address",
    "editor_default_email_recipients",
    "labs",
    "commerce_enabled",
    "commerce_affiliates_enabled",
    "commerce_customer_accounts_enabled",
    "commerce_password_protected",
    "commerce_password_message",
    "commerce_currency",
    "commerce_weight_unit",
    "stripe_publishable_key",
    "stripe_connect_publishable_key",
    "stripe_connect_account_id",
    "stripe_connect_livemode",
    "stripe_plans",
];

pub async fn browse_settings(State(state): State<Arc<AppState>>) -> Json<Value> {
    let all_settings = state.settings.get_all_typed().await;
    let mut settings_map = match all_settings {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };

    // 1. Process special mappings and transformations

    // Absolute URL for images
    let image_keys = ["logo", "icon", "cover_image"];
    for k in image_keys {
        if let Some(v) = settings_map.get(k) {
            if let Some(path) = v.as_str() {
                settings_map.insert(k.to_string(), json!(absolute_url(path)));
            }
        }
    }

    // Handle lang alias for locale
    if let Some(locale) = settings_map.get("locale") {
        settings_map.insert("lang".to_string(), locale.clone());
    }

    // 2. Compute members fields correctly
    let signup_access = settings_map
        .get("members_signup_access")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "none".to_string());

    settings_map.insert(
        "members_enabled".to_string(),
        Value::Bool(signup_access != "none"),
    );
    settings_map.insert(
        "members_invite_only".to_string(),
        Value::Bool(signup_access == "invite"),
    );
    settings_map.insert(
        "allow_self_signup".to_string(),
        Value::Bool(signup_access == "all"),
    );

    // 3. Ensure common defaults for fields that might be missing
    let defaults = [
        ("paid_members_enabled", json!(true)),
        ("portal_button", json!(true)),
        ("portal_name", json!(true)),
        ("portal_plans", json!(["free", "monthly", "yearly"])),
        ("portal_default_plan", json!("monthly")),
        ("portal_button_style", json!("icon-and-text")),
        ("portal_button_signup_text", json!("Subscribe")),
        ("comments_enabled", json!("off")),
        ("timezone", json!("Etc/UTC")),
    ];

    for (k, v) in defaults {
        if !settings_map.contains_key(k) {
            settings_map.insert(k.to_string(), v);
        }
    }

    // Labs often empty in custom setups
    settings_map.insert("labs".to_string(), json!({}));

    // Filter to only include whitelisted keys
    settings_map.retain(|k, _| SETTINGS_WHITELIST.contains(&k.as_str()));

    // Inject url and version (not from settings table, computed dynamically)
    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    settings_map.insert("url".to_string(), json!(ghost_url));
    settings_map.insert("version".to_string(), json!("5.96"));

    Json(json!({
        "settings": settings_map,
        "meta": {}
    }))
}
