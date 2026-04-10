//! Collection route - Single collection page.
//! 
//! Renders a single content collection page by slug.
//! Custom Cartanza e-commerce collection display.

use crate::models::*;
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::{Path, Query, State},
    response::{Html, IntoResponse, Json},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize, Serialize)]
pub struct TypeParam {
    pub r#type: Option<String>,
}

pub async fn collection(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    Query(params): Query<TypeParam>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    // 1. Validate slug (required, valid format, max length)
    if slug.is_empty() {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Slug is required",
            member.map(|m| m.0 .0),
        )
        .await;
    }
    if slug.len() > 100 {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Slug too long",
            member.map(|m| m.0 .0),
        )
        .await;
    }
    if !crate::validation::validate_slug(&slug) {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Invalid slug format",
            member.map(|m| m.0 .0),
        )
        .await;
    }
    let collection_raw = sqlx::query!(
        "SELECT id, title, description, slug, image_alt, image_src, image_height, image_width, created_at, published_at FROM cartanza_collections WHERE slug = ?",
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap();

    if let Some(col) = collection_raw {
        let products_raw = sqlx::query!(
            "SELECT p.id, p.title, p.slug, p.description, p.event FROM cartanza_products p 
             JOIN cartanza_collection_products cp ON p.id = cp.products_id 
             WHERE cp.collections_id = ? ORDER BY cp.position",
            col.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap();

        let mut products = Vec::new();
        for p in products_raw {
            let images = sqlx::query_as!(
                ProductImage,
                "SELECT src, alt FROM cartanza_product_images WHERE products_id = ? ORDER BY position",
                p.id
            )
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();

            let slug_p = p.slug.clone();
            products.push(CartanzaProduct {
                id: p.id,
                title: p.title,
                slug: p.slug,
                description: p.description,
                images,
                variants: vec![],
                event: p.event != 0,
                url: format!("/products/{}", slug_p),
                seotitle: None,
                seodescription: None,
            });
        }

        let collection = CartanzaCollectionWithProducts {
            id: col.id,
            title: col.title,
            description: col.description,
            slug: Some(col.slug),
            image_alt: col.image_alt,
            image_src: Some(col.image_src),
            image_height: col.image_height,
            image_width: col.image_width,
            created_at: col.created_at,
            published_at: col.published_at,
            products,
        };

        if let Some(t) = params.r#type {
            if t == "json" {
                return Json(collection).into_response();
            }
        }

        let data = json!({
            "cartanzacollection": collection,
            "relativeUrl": format!("/collections/{}", slug)
        });

        let rendered = render_template(&state, "cartanza-collection", data, None, member.map(|m| m.0 .0), preview.map(|p| p.0),
        )
        .await;
        return Html(rendered).into_response();
    }

    crate::routes::render_error(
        &state,
        axum::http::StatusCode::NOT_FOUND,
        "Collection not found",
        member.map(|m| m.0 .0),
    )
    .await
}
