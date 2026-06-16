//! Product route - Product detail page.
//! 
//! Renders individual product pages for Cartanza e-commerce.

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

pub async fn product(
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
            axum::http::StatusCode::NOT_FOUND,
            "Product not found",
            member.map(|m| m.0 .0),
        )
        .await;
    }
    let product_raw = sqlx::query!(
        "SELECT id, title, slug, description, seotitle, seodescription, event FROM cartanza_products WHERE slug = ?",
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap();

    if let Some(p) = product_raw {
        let images = sqlx::query_as!(
            ProductImage,
            "SELECT src, alt FROM cartanza_product_images WHERE products_id = ? ORDER BY position",
            p.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        let variants_raw = sqlx::query!(
            r#"SELECT v.id, v.price, v.inventory_quantity, v.inventory_policy, v.sku, v.image_src,
                      ov1.value as value1, ov2.value as value2, ov3.value as value3
               FROM cartanza_variants v
               LEFT JOIN cartanza_option_values ov1 ON v.option_1_values_id = ov1.id
               LEFT JOIN cartanza_option_values ov2 ON v.option_2_values_id = ov2.id
               LEFT JOIN cartanza_option_values ov3 ON v.option_3_values_id = ov3.id
               WHERE v.products_id = ? ORDER BY v.created_at"#,
            p.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        let variants = variants_raw
            .into_iter()
            .map(|v| ProductVariant {
                id: v.id,
                price: v.price,
                inventory_quantity: v.inventory_quantity,
                inventory_policy: v.inventory_policy,
                sku: v.sku,
                image_src: v.image_src,
                optiononevalue: v.value1.map(|val| OptionValue { value: val }),
                optiontwovalue: v.value2.map(|val| OptionValue { value: val }),
                optionthreevalue: v.value3.map(|val| OptionValue { value: val }),
                starts_at: None,
                ends_at: None,
                location: None,
            })
            .collect();

        let slug_p = p.slug.clone();
        let product = CartanzaProduct {
            id: p.id,
            title: p.title,
            slug: p.slug,
            description: p.description,
            images,
            variants,
            event: p.event != 0,
            url: format!("/products/{}", slug_p),
            seotitle: p.seotitle,
            seodescription: p.seodescription,
        };

        // Apply product_transform plugins to the description
        let mut product = product;
        if let Some(desc) = product.description.take() {
            let desc_for_error = desc.clone();
            match state.plugin_manager.invoke_product_transform_pipeline(desc, &state.db).await {
                Ok(transformed) => product.description = Some(transformed),
                Err(e) => {
                    tracing::error!("Product transform pipeline error: {:?}", e);
                    product.description = Some(desc_for_error);
                }
            }
        }

        if let Some(t) = params.r#type {
            if t == "json" {
                return Json(product).into_response();
            }
        }

        let data = json!({
            "cartanza_product": product,
            "relativeUrl": format!("/products/{}", slug)
        });

        let rendered = render_template(&state, "cartanza-product", data, None, member.map(|m| m.0 .0), preview.map(|p| p.0),
        )
        .await;
        return Html(rendered).into_response();
    }

    crate::routes::render_error(
        &state,
        axum::http::StatusCode::NOT_FOUND,
        "Product not found",
        member.map(|m| m.0 .0),
    )
    .await
}
