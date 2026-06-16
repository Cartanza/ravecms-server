//! RSVP route - Event RSVP handling.
//! 
//! Handles event RSVP form submissions and display.

use crate::models::{AppState, OptionValue, ProductImage, ProductVariant, PreviewData};
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::{Path, Query, State},
    response::{Html, IntoResponse, Redirect, Response},
    Extension, Json,
};
use chrono::NaiveDateTime;
use serde::Deserialize;
use serde_json::json;
use sqlx::{query, query_as};
use std::sync::Arc;
use tower_sessions::Session;

#[derive(Deserialize)]
pub struct RsvpQuery {
    r#type: Option<String>,
}

fn format_date_ics(date: NaiveDateTime) -> String {
    format!("{}", date.format("%Y%m%dT%H%M%SZ"))
}

fn get_ics_data(
    start_date: NaiveDateTime,
    end_date: NaiveDateTime,
    title: &str,
    description: &str,
    location: &str,
) -> String {
    let content = format!(
        "BEGIN:VCALENDAR\n\
         VERSION:2.0\n\
         BEGIN:VEVENT\n\
         DTSTART:{}\n\
         DTEND:{}\n\
         SUMMARY:{}\n\
         DESCRIPTION:{}\n\
         LOCATION:{}\n\
         END:VEVENT\n\
         END:VCALENDAR",
        format_date_ics(start_date),
        format_date_ics(end_date),
        title,
        description,
        location
    );
    urlencoding::encode(&content).to_string()
}

pub async fn get_rsvp(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    Query(query_params): Query<RsvpQuery>,
    preview: Option<Extension<PreviewData>>,
    member: Option<Extension<CurrentMember>>,
    session: Session,
) -> Response {
    let member_val = member.map(|m| m.0 .0);

    // 1. Validate slug (required, valid format, max length)
    if slug.is_empty() {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Slug is required",
            member_val,
        )
        .await;
    }
    if slug.len() > 100 {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Slug too long",
            member_val,
        )
        .await;
    }
    if !crate::validation::validate_slug(&slug) {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "Invalid slug format",
            member_val,
        )
        .await;
    }

    // 2. Check Password Protection
    let protected = state
        .settings
        .get_bool("commerce_password_protected")
        .await
        .unwrap_or(false);
    if protected {
        let validated: bool = session
            .get("password_validated")
            .await
            .unwrap_or(Some(false))
            .unwrap_or(false);
        if !validated {
            return Redirect::to("/password").into_response();
        }
    }

    // 2. Fetch Product
    let product_row_result: Result<Option<_>, sqlx::Error> = query!(
        r#"SELECT id as "id!", title as "title!", slug as "slug!", description, event as "event!" FROM cartanza_products WHERE slug = ?"#,
        slug
    )
    .fetch_optional(&state.db)
    .await;

    let product_row = product_row_result.unwrap_or(None);

    let product_row = match product_row {
        Some(p) => p,
        None => {
            return crate::routes::render_error(
                &state,
                axum::http::StatusCode::NOT_FOUND,
                "Product not found",
                member_val,
            )
            .await
        }
    };

    // Fetch images
    let images = query_as!(
        ProductImage,
        r#"SELECT src as "src!", alt FROM cartanza_product_images WHERE products_id = ? ORDER BY position ASC"#,
        product_row.id
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    // Fetch variants
    // Using mapping from product.rs but assuming extra columns exist in cartanza_variants
    let variants_row = query!(
        r#"
        SELECT 
            v.id as "id!", v.price as "price!", v.inventory_quantity as "inventory_quantity!", v.inventory_policy, v.sku,
            v.starts_at, v.ends_at, v.location, v.image_src,
            ov1.value as value1, ov2.value as value2, ov3.value as value3
        FROM cartanza_variants v
        LEFT JOIN cartanza_option_values ov1 ON v.option_1_values_id = ov1.id
        LEFT JOIN cartanza_option_values ov2 ON v.option_2_values_id = ov2.id
        LEFT JOIN cartanza_option_values ov3 ON v.option_3_values_id = ov3.id
        WHERE v.products_id = ?
        "#,
        product_row.id
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let variants: Vec<ProductVariant> = variants_row
        .into_iter()
        .map(|row| ProductVariant {
            id: row.id,
            price: row.price,
            inventory_quantity: row.inventory_quantity,
            inventory_policy: row.inventory_policy,
            sku: row.sku,
            optiononevalue: row.value1.map(|v| OptionValue { value: v }),
            optiontwovalue: row.value2.map(|v| OptionValue { value: v }),
            optionthreevalue: row.value3.map(|v| OptionValue { value: v }),
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            location: row.location,
            image_src: row.image_src,
        })
        .collect();

    // 3. Process ICS Data
    let mut variants_with_ics: Vec<serde_json::Value> = vec![];
    for var in &variants {
        let mut v_json = serde_json::to_value(var).unwrap();
        if let (Some(start), Some(end), Some(loc)) = (var.starts_at, var.ends_at, &var.location) {
            let ics = get_ics_data(
                start,
                end,
                &product_row.title,
                product_row.description.as_deref().unwrap_or(""),
                loc,
            );
            v_json["icsData"] = json!(ics);
        }
        variants_with_ics.push(v_json);
    }

    let product_data = json!({
        "id": product_row.id,
        "title": product_row.title,
        "slug": product_row.slug,
        "description": product_row.description,
        "images": images,
        "variants": variants_with_ics,
        "event": product_row.event != 0,
        "meta_title": "HELLO JOE"
    });

    // 4. Return
    if query_params.r#type.as_deref() == Some("json") {
        Json(product_data).into_response()
    } else {
        let rendered = render_template(&state, "cartanza-rsvp", product_data, None, member_val, preview.map(|p| p.0),
        )
        .await;
        Html(rendered).into_response()
    }
}
