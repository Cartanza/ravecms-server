//! Admin API: Cartanza Products management.
//! 
//! Custom Cartanza e-commerce product CRUD operations.
//! 
//! # Endpoints
//! - `GET /cartanzaproducts` - List products
//! - `POST /cartanzaproducts` - Create product
//! - `GET /cartanzaproducts/{id}` - Get product
//! - `PUT /cartanzaproducts/{id}` - Update product
//! - `DELETE /cartanzaproducts/{id}` - Delete product

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path, Query},
    http::StatusCode,
};
use serde_json::{json};
use crate::models::{AppState, CartanzaProduct, ProductImage, ProductVariant};
use crate::services::admin_product_service::{AdminProductService, ProductJsonData};
use std::sync::Arc;
use crate::api::common::GhostParams;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzaproducts", get(browse_products))
        .route("/cartanzaproducts", post(add_product))
        .route("/cartanzaproducts/{id}", get(read_product))
        .route("/cartanzaproducts/{id}", put(edit_product))
        .route("/cartanzaproducts/{id}", delete(destroy_product))
}

async fn browse_products(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> impl IntoResponse {
    let limit = params.get_limit();
    let offset = params.get_offset();

    // Fetch products
    let products_result = sqlx::query!(
        r#"
        SELECT id, title, slug, description, event, seotitle, seodescription
        FROM cartanza_products
        ORDER BY created_at DESC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await;

    let rows = match products_result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch products: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response();
        }
    };

    let mut products = Vec::new();
    for row in rows {
        // Fetch images
        let images = sqlx::query_as!(
            ProductImage,
            "SELECT src, alt FROM cartanza_product_images WHERE products_id = ? ORDER BY position ASC",
            row.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        // Fetch variants
        // Note: Joining with option values if possible, otherwise just returning IDs
        // For simplicity now, let's just fetch basic variant data
        let variants_raw = sqlx::query!(
            r#"
            SELECT id, price, inventory_quantity, inventory_policy, sku, starts_at, ends_at, location, image_src
            FROM cartanza_variants
            WHERE products_id = ?
            "#,
            row.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        let mut variants = Vec::new();
        for v in variants_raw {
            variants.push(ProductVariant {
                id: v.id,
                price: v.price,
                inventory_quantity: v.inventory_quantity,
                inventory_policy: v.inventory_policy,
                sku: v.sku,
                optiononevalue: None, // Need to implement option value fetching
                optiontwovalue: None,
                optionthreevalue: None,
                starts_at: v.starts_at,
                ends_at: v.ends_at,
                location: v.location,
                image_src: v.image_src,
            });
        }

        let slug_p = row.slug.clone();
        products.push(CartanzaProduct {
            id: row.id,
            title: row.title,
            slug: row.slug,
            description: row.description,
            images,
            variants,
            event: row.event != 0,
            url: format!("/products/{}", slug_p),
            seotitle: row.seotitle,
            seodescription: row.seodescription,
        });
    }

    Json(json!({ "cartanzaproducts": products })).into_response()
}

async fn read_product(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let row = sqlx::query!(
        r#"
        SELECT id, title, slug, description, event, seotitle, seodescription
        FROM cartanza_products
        WHERE id = ? OR slug = ?
        LIMIT 1
        "#,
        id, id
    )
    .fetch_optional(&state.db)
    .await;

    match row {
        Ok(Some(row)) => {
            let images = sqlx::query_as!(
                ProductImage,
                "SELECT src, alt FROM cartanza_product_images WHERE products_id = ? ORDER BY position ASC",
                row.id
            )
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();

            let variants_raw = sqlx::query!(
                r#"
                SELECT id, price, inventory_quantity, inventory_policy, sku, starts_at, ends_at, location, image_src
                FROM cartanza_variants
                WHERE products_id = ?
                "#,
                row.id
            )
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();

            let mut variants = Vec::new();
            for v in variants_raw {
                variants.push(ProductVariant {
                    id: v.id,
                    price: v.price,
                    inventory_quantity: v.inventory_quantity,
                    inventory_policy: v.inventory_policy,
                    sku: v.sku,
                    optiononevalue: None,
                    optiontwovalue: None,
                    optionthreevalue: None,
                    starts_at: v.starts_at,
                    ends_at: v.ends_at,
                    location: v.location,
                    image_src: v.image_src,
                });
            }

            let slug_p = row.slug.clone();
            let product = CartanzaProduct {
                id: row.id,
                title: row.title,
                slug: row.slug,
                description: row.description,
                images,
                variants,
                event: row.event != 0,
                url: format!("/products/{}", slug_p),
                seotitle: row.seotitle,
                seodescription: row.seodescription,
            };

            Json(json!({ "cartanzaproducts": vec![product] })).into_response()
        }
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Product not found"}] }))).into_response(),
        Err(e) => {
            tracing::error!("Failed to fetch product: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}

async fn add_product() -> impl IntoResponse {
    // TODO: Implement complex add with images and variants
    (StatusCode::NOT_IMPLEMENTED, Json(json!({ "errors": [{"message": "Not implemented"}] }))).into_response()
}

async fn edit_product(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(form): Json<ProductJsonData>,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());
    
    match service.update_product_from_json(&id, form).await {
        Ok(()) => {
            (StatusCode::OK, Json(json!({ "message": "Product updated successfully" }))).into_response()
        }
        Err(e) => {
            tracing::error!("Failed to update product: {}", e);
            if e.contains("not found") {
                (StatusCode::NOT_FOUND, Json(json!({ "errors": [{"message": "Product not found"}] }))).into_response()
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
            }
        }
    }
}

async fn destroy_product(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let result = sqlx::query!("DELETE FROM cartanza_products WHERE id = ?", id)
        .execute(&state.db)
        .await;

    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!("Failed to delete product: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Internal server error"}] }))).into_response()
        }
    }
}
