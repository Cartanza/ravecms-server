//! Admin API endpoints module.
//! 
//! Protected endpoints for Ghost admin functionality.
//! Requires authentication via session or bearer token.
//! 
//! # Endpoints
//! - Session management (`session.rs`)
//! - Content: posts, pages, tags, users
//! - Members management (`members.rs`)
//! - Site settings (`settings.rs`, `cartanza_settings.rs`)
//! - Media: images, themes
//! - Integrations: webhooks, integrations, tiers, offers, newsletters

// Admin API Module
pub mod middleware;
pub mod session;
pub mod settings;
pub mod authentication;
pub mod posts;
pub mod pages;
pub mod users;
pub mod tags;
pub mod cartanza_forms;
pub mod cartanza_affiliates;
pub mod cartanza_collections;
pub mod cartanza_products;
pub mod cartanza_orders;
pub mod cartanza_customers;
pub mod members;
pub mod themes;
pub mod images;
pub mod files;
pub mod webhooks;
pub mod integrations;
pub mod tiers;
pub mod offers;
pub mod newsletters;
pub mod oembed;
pub mod site;
pub mod cartanza_settings;
pub mod invites;
pub mod roles;
pub mod custom_theme_settings;
pub mod db;
pub mod cartanza_services;
pub mod snippets;
pub mod cartanza_affiliate_payouts;
pub mod plugins;
pub mod api_keys;
pub mod cartanza_fulfillment;


use axum::Router;

use std::sync::Arc;

pub fn routes() -> Router<Arc<crate::models::AppState>> {
    Router::new()
        .merge(api_keys::routes())
        .merge(authentication::routes())
        .merge(cartanza_affiliates::routes())
        .merge(cartanza_affiliate_payouts::routes())
        .merge(cartanza_collections::routes())
        .merge(cartanza_customers::routes())
        .merge(cartanza_fulfillment::routes())
        .merge(cartanza_forms::routes())
        .merge(cartanza_orders::routes())
        .merge(cartanza_products::routes())
        .merge(cartanza_services::routes())
        .merge(cartanza_settings::routes())
        .merge(custom_theme_settings::routes())
        .merge(db::routes())
        .merge(images::routes())
        .merge(files::routes())
        .merge(integrations::routes())
        .merge(invites::routes())
        .merge(members::routes())
        .merge(newsletters::routes())
        .merge(offers::routes())
        .merge(pages::routes())
        .merge(plugins::routes())
        .merge(posts::routes())
        .merge(roles::routes())
        .merge(session::routes())
        .merge(settings::routes())
        .merge(site::routes())
        .merge(snippets::routes())
        .merge(tags::routes())
        .merge(themes::routes())
        .merge(tiers::routes())
        .merge(users::routes())
        .merge(webhooks::routes())
}
