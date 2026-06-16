//! Product tags route - Products by tag page.
//! 
//! Displays products filtered by a specific product tag.

use crate::models::*;
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

pub async fn products_by_tag(
    State(state): State<Arc<AppState>>,
    Path(tag_slug): Path<String>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    // 1. Fetch the product tag
    let tag = sqlx::query!(
        "SELECT id, value FROM cartanza_product_tags WHERE value = ?",
        tag_slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    if let Some(t) = tag {
        // 2. Fetch products associated with this tag
        let products_raw = sqlx::query!(
            r#"SELECT p.id, p.title, p.slug, p.description 
               FROM cartanza_products p
               JOIN cartanza_product_product_tags ppt ON p.id = ppt.products_id
               WHERE ppt.product_tags_id = ?
               ORDER BY p.title ASC"#,
            t.id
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
                    optiononevalue: v.value1.map(|val| OptionValue { value: val }),
                    optiontwovalue: v.value2.map(|val| OptionValue { value: val }),
                    optionthreevalue: v.value3.map(|val| OptionValue { value: val }),
                    starts_at: None,
                    ends_at: None,
                    location: None,
                    image_src: v.image_src,
                })
                .collect();

            let slug_p = p.slug.clone();
            products.push(CartanzaProduct {
                id: p.id,
                title: p.title,
                slug: p.slug,
                description: p.description,
                images,
                variants,
                event: false,
                url: format!("/products/{}", slug_p),
                seotitle: None,
                seodescription: None,
            });
        }

        let data = json!({
            "cartanzaproducts": products,
            "tag": t.value,
            "relativeUrl": format!("/products/tags/{}", tag_slug)
        });

        let rendered = render_template(&state, "cartanza-product-tag", data, None, member.map(|m| m.0 .0), preview.map(|p| p.0),
        )
        .await;
        return Html(rendered).into_response();
    }

    crate::routes::render_error(
        &state,
        axum::http::StatusCode::NOT_FOUND,
        "Tag not found",
        member.map(|m| m.0 .0),
    )
    .await.into_response()
}
