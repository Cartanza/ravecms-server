//! Products route - Products listing page.
//! 
//! Renders the main products index showing all published products with pagination.

use crate::models::*;
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use serde_json::json;
use std::sync::Arc;

pub async fn products(
    state: State<Arc<AppState>>,
    params: axum::extract::Query<std::collections::HashMap<String, String>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    // Determine page from query parameter if present, default to 1
    let page: u32 = match params.get("page") {
        Some(p) => match p.parse() {
            Ok(p) => p,
            Err(_) => return (StatusCode::BAD_REQUEST, "Invalid page").into_response(),
        },
        None => 1,
    };
    handle_products(state, page, member).await
}

pub async fn products_page(
    state: State<Arc<AppState>>,
    Path(page): Path<u32>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    handle_products(state, page, member).await
}

async fn handle_products(
    State(state): State<Arc<AppState>>,
    page: u32,
    member: Option<axum::Extension<CurrentMember>>,
) -> Response {
    if page < 1 {
        return (StatusCode::BAD_REQUEST, "page must be >= 1").into_response();
    }

    let limit: u32 = 16;
    let offset: u32 = (page - 1) * limit;

    let total_products: i64 = match sqlx::query_scalar!(
        "SELECT COUNT(*) FROM cartanza_products WHERE published_at IS NOT NULL"
    )
    .fetch_one(&state.db)
    .await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to count products: {:?}", e);
            0
        }
    };

    let products_raw = match sqlx::query!(
        "SELECT id, title, slug, description, event FROM cartanza_products
         WHERE published_at IS NOT NULL
         ORDER BY published_at DESC
         LIMIT ? OFFSET ?",
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("Failed to fetch products: {:?}", e);
            vec![]
        }
    };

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

    let pages = (total_products as f64 / limit as f64).ceil() as u32;

    let pagination = json!({
        "page": page,
        "pages": pages,
        "total": total_products,
        "limit": limit,
        "prev": if page > 1 { Some(page - 1) } else { None },
        "next": if page < pages { Some(page + 1) } else { None },
    });

    let data = json!({
        "products": {
            "title": "Products",
            "description": "Browse our products.",
            "products": products,
        },
        "pagination": pagination,
        "relativeUrl": "/products",
        "context": ["products"]
    });

    let rendered = render_template(
        &state,
        "cartanza-products",
        data,
        None,
        member.map(|m| m.0 .0),
        None, // preview: Option<PreviewData>
    )
    .await;

    Html(rendered).into_response()
}
