//! Admin API: Site information.
//! 
//! Returns basic site configuration (title, description, logo, URL).
//! 
//! # Endpoints
//! - `GET /site` - Get site information

use axum::{
    routing::get,
    Router,
    response::{Json, IntoResponse},
    extract::State,
};
use serde_json::{json};
use crate::models::AppState;
use std::sync::Arc;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/site", get(read_site))
}

async fn read_site(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let title = state.settings.get_string("title").await.unwrap_or(Some("Cartanza".to_string()));
    let description = state.settings.get_string("description").await.unwrap_or(Some("Create, Sell, Grow".to_string()));
    let logo = state.settings.get_string("logo").await.unwrap_or(None);
    
    // For URL, we can use an environment variable or a setting. 
    // Ghost usually has a 'url' config. In our case, let's try to get it from settings or default to localhost.
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());

    Json(json!({
        "site": {
            "title": title,
            "description": description,
            "logo": logo,
            "url": ghost_url,
            "version": "1.0.0"
        }
    }))
}
