//! Admin routes module - Ghost admin panel page handlers.
//! 
//! This module contains HTTP handlers for the admin dashboard pages.
//! Each file handles a specific admin section:
//! - Content: posts, pages, tags, members
//! - E-commerce: products, orders, customers, collections
//! - Settings: settings, taxes, shipping, discounts
//! - Analytics: stats
//! - Forms: forms, affiliates
//! - Auth: signup, auth

pub mod index;
pub mod auth;
pub mod signup;
pub mod posts;
pub mod pages;
pub mod tags;
pub mod members;
pub mod settings;
pub mod forms;
pub mod products;
pub mod collections;
pub mod orders;
pub mod customers;
pub mod discounts;
pub mod affiliates;
pub mod shipping;
pub mod taxes;
pub mod stats;
pub mod plugins;
pub mod newsletters;
pub mod fulfillment;

pub use crate::models::User;
use crate::models::AppState;
use tower_sessions::Session;
use serde::Serialize;
use serde_json::Value;

pub async fn render_admin<T: Serialize>(
    state: &AppState,
    template_name: &str,
    data: T,
    session: &Session,
    user: Option<User>,
) -> String {
    let mut full_data = serde_json::to_value(data).unwrap_or(Value::Null);
    let csrf_stored: Option<String> = session.get("csrf_token").await.unwrap_or(None);
    
    if let Value::Object(ref mut map) = full_data {
        if let Some(token) = csrf_stored {
            map.insert("csrf_token".to_string(), Value::String(token));
        }
    }
    
    crate::render_template(state, template_name, full_data, user, None, None).await
}
