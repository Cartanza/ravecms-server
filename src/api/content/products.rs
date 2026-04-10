//! Content API: Products endpoint.
//! 
//! Read-only endpoint for retrieving Cartanza products (e-commerce).
//! Returns product listings with associated images.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /products` - List all products

use crate::api::common::{absolute_url, build_ghost_response, GhostParams};
use crate::models::{AppState, CartanzaProduct, ProductImage};
use axum::{
    extract::{Query, State},
    Json,
};
use serde_json::Value;
use std::sync::Arc;

pub async fn browse_products(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let products_raw = sqlx::query!(
        "SELECT id, title, slug, description, seotitle, seodescription FROM cartanza_products ORDER BY title ASC LIMIT ? OFFSET ?",
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut products = Vec::new();
    for p in products_raw {
        let images = sqlx::query_as!(
            ProductImage,
            "SELECT src, alt FROM cartanza_product_images WHERE products_id = ? ORDER BY position",
            p.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|mut i| {
            i.src = absolute_url(&i.src);
            i
        })
        .collect();

        let slug = p.slug.clone();
        products.push(CartanzaProduct {
            id: p.id,
            title: p.title,
            slug: p.slug,
            description: p.description,
            images,
            variants: vec![],
            event: false,
            url: absolute_url(&format!("/products/{}", slug)),
            seotitle: p.seotitle,
            seodescription: p.seodescription,
        });
    }

    let total = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM cartanza_products"
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0) as u32;

    Json(build_ghost_response(
        "cartanzaproducts",
        products,
        total,
        &params,
    ))
}
