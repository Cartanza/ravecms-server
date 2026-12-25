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

    let (products_raw, total) = tokio::join!(
        async {
            sqlx::query!(
                "SELECT id, title, slug, description, seotitle, seodescription FROM cartanza_products ORDER BY title ASC LIMIT ? OFFSET ?",
                limit,
                offset
            )
            .fetch_all(&state.db)
            .await
            .unwrap_or_default()
        },
        async {
            sqlx::query_scalar!("SELECT COUNT(*) FROM cartanza_products")
                .fetch_one(&state.db)
                .await
                .unwrap_or(0) as u32
        }
    );

    let mut images_by_product: std::collections::HashMap<String, Vec<ProductImage>> =
        std::collections::HashMap::new();
    if !products_raw.is_empty() {
        let placeholders = vec!["?"; products_raw.len()].join(", ");
        let sql = format!(
            "SELECT products_id, src, alt FROM cartanza_product_images WHERE products_id IN ({}) ORDER BY position",
            placeholders
        );
        #[derive(sqlx::FromRow)]
        struct BatchImg {
            products_id: String,
            src: String,
            alt: Option<String>,
        }
        let mut q = sqlx::query_as::<_, BatchImg>(&sql);
        for p in &products_raw {
            q = q.bind(&p.id);
        }
        for row in q.fetch_all(&state.db).await.unwrap_or_default() {
            images_by_product
                .entry(row.products_id)
                .or_default()
                .push(ProductImage {
                    src: absolute_url(&row.src),
                    alt: row.alt,
                });
        }
    }

    let mut products = Vec::with_capacity(products_raw.len());
    for p in products_raw {
        let images = images_by_product.remove(&p.id).unwrap_or_default();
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

    Json(build_ghost_response(
        "cartanzaproducts",
        products,
        total,
        &params,
    ))
}
