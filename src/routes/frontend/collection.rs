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

        let mut images_by_product: std::collections::HashMap<String, Vec<ProductImage>> =
            std::collections::HashMap::new();
        let mut variants_by_product: std::collections::HashMap<String, Vec<ProductVariant>> =
            std::collections::HashMap::new();

        if !products_raw.is_empty() {
            let placeholders = vec!["?"; products_raw.len()].join(", ");

            #[derive(sqlx::FromRow)]
            struct BatchImageRow {
                products_id: String,
                src: String,
                alt: Option<String>,
            }

            #[derive(sqlx::FromRow)]
            struct BatchVariantRow {
                products_id: String,
                id: String,
                price: i32,
                inventory_quantity: i32,
                inventory_policy: Option<String>,
                sku: Option<String>,
                image_src: Option<String>,
                value1: Option<String>,
                value2: Option<String>,
                value3: Option<String>,
            }

            let img_sql = format!(
                "SELECT products_id, src, alt FROM cartanza_product_images WHERE products_id IN ({}) ORDER BY position",
                placeholders
            );
            let var_sql = format!(
                "SELECT v.products_id, v.id, v.price, v.inventory_quantity, v.inventory_policy, v.sku, v.image_src, \
                        ov1.value as value1, ov2.value as value2, ov3.value as value3 \
                 FROM cartanza_variants v \
                 LEFT JOIN cartanza_option_values ov1 ON v.option_1_values_id = ov1.id \
                 LEFT JOIN cartanza_option_values ov2 ON v.option_2_values_id = ov2.id \
                 LEFT JOIN cartanza_option_values ov3 ON v.option_3_values_id = ov3.id \
                 WHERE v.products_id IN ({}) ORDER BY v.created_at",
                placeholders
            );

            let img_fut = async {
                let mut q = sqlx::query_as::<_, BatchImageRow>(&img_sql);
                for p in &products_raw {
                    q = q.bind(&p.id);
                }
                q.fetch_all(&state.db).await.unwrap_or_default()
            };

            let var_fut = async {
                let mut q = sqlx::query_as::<_, BatchVariantRow>(&var_sql);
                for p in &products_raw {
                    q = q.bind(&p.id);
                }
                q.fetch_all(&state.db).await.unwrap_or_default()
            };

            let (all_images, all_variants) = tokio::join!(img_fut, var_fut);

            for row in all_images {
                images_by_product
                    .entry(row.products_id)
                    .or_default()
                    .push(ProductImage {
                        src: row.src,
                        alt: row.alt,
                    });
            }

            for v in all_variants {
                variants_by_product
                    .entry(v.products_id)
                    .or_default()
                    .push(ProductVariant {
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
                    });
            }
        }

        let mut products = Vec::with_capacity(products_raw.len());
        for p in products_raw {
            let images = images_by_product.remove(&p.id).unwrap_or_default();
            let variants = variants_by_product.remove(&p.id).unwrap_or_default();
            let slug_p = p.slug.clone();
            products.push(CartanzaProduct {
                id: p.id,
                title: p.title,
                slug: p.slug,
                description: p.description,
                images,
                variants,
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
