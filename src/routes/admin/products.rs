//! Admin products route - Product management.
//! 
//! Handles product listing and editor pages for e-commerce.

use crate::models::*;
use crate::render_template;
use crate::services::admin_product_service::{AdminProductService, ProductJsonData};
use axum::{
    extract::{Path, State, Query},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde::Deserialize;
use serde_json::json;
use axum_extra::extract::Multipart;
use std::sync::Arc;

#[derive(Deserialize, Default)]
pub struct ProductFilters {
    pub page: Option<u32>,
    pub search: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
}

const ITEMS_PER_PAGE: u32 = 30;

pub async fn list_products(
    State(state): State<Arc<AppState>>,
    Query(filters): Query<ProductFilters>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let page = filters.page.unwrap_or(1).max(1);
    let search = filters.search.as_deref().unwrap_or("").trim();
    let offset = (page - 1) * ITEMS_PER_PAGE;
    
    let sort_by = filters.sort_by.as_deref().unwrap_or("created_at");
    let sort_dir = filters.sort_dir.as_deref().unwrap_or("desc");

    let service = AdminProductService::new(state.db.clone());
    let total_count = service.get_products_total(if search.is_empty() { None } else { Some(search) }).await.unwrap_or(0);
    let total_pages = if total_count == 0 { 1 } else { (total_count + ITEMS_PER_PAGE - 1) / ITEMS_PER_PAGE };
    
    let products = service.get_products(
        ITEMS_PER_PAGE,
        offset,
        if search.is_empty() { None } else { Some(search) },
        Some(sort_by),
        Some(sort_dir),
    ).await.unwrap_or_default();

    let product_count = products.len();

    let title_suffix = if search.is_empty() {
        format!("({})", total_count)
    } else {
        format!("({} shown)", total_count)
    };

    // Toggle directions for each column header link
    let next_name_dir = if sort_by == "name" || sort_by == "title" {
        if sort_dir == "asc" { "desc" } else { "asc" }
    } else {
        "asc"
    };

    let next_type_dir = if sort_by == "type" {
        if sort_dir == "asc" { "desc" } else { "asc" }
    } else {
        "asc"
    };

    let next_status_dir = if sort_by == "status" {
        if sort_dir == "asc" { "desc" } else { "asc" }
    } else {
        "asc"
    };

    let next_created_dir = if sort_by == "created_at" || sort_by == "created" {
        if sort_dir == "asc" { "desc" } else { "asc" }
    } else {
        "asc"
    };

    let mut base_params = vec![];
    if !search.is_empty() {
        base_params.push(format!("search={}", search));
    }
    if let Some(ref sb) = filters.sort_by {
        base_params.push(format!("sort_by={}", sb));
    }
    if let Some(ref sd) = filters.sort_dir {
        base_params.push(format!("sort_dir={}", sd));
    }
    
    let base_url = if base_params.is_empty() {
        "/ghost/commerce/products".to_string()
    } else {
        format!("/ghost/commerce/products?{}", base_params.join("&"))
    };

    let prev_url = if page > 1 {
        let mut params = base_params.clone();
        // Remove existing page if any
        params.push(format!("page={}", page - 1));
        Some(format!("/ghost/commerce/products?{}", params.join("&")))
    } else {
        None
    };

    let next_url = if page < total_pages {
        let mut params = base_params.clone();
        params.push(format!("page={}", page + 1));
        Some(format!("/ghost/commerce/products?{}", params.join("&")))
    } else {
        None
    };

    let page_numbers: Vec<serde_json::Value> = (1..=total_pages).map(|p| {
        let mut params = base_params.clone();
        params.push(format!("page={}", p));
        let url = format!("/ghost/commerce/products?{}", params.join("&"));
        json!({
            "number": p,
            "url": url,
            "is_current": p == page
        })
    }).collect();

    let data = json!({
        "products": products,
        "product_count": product_count,
        "search": search,
        "page": page,
        "total_pages": total_pages,
        "total_count": total_count,
        "has_prev": page > 1,
        "has_next": page < total_pages,
        "prev_url": prev_url,
        "next_url": next_url,
        "page_numbers": page_numbers,
        "base_url": base_url,
        "title_suffix": title_suffix,
        "sort_by": sort_by,
        "sort_dir": sort_dir,
        "next_name_dir": next_name_dir,
        "next_type_dir": next_type_dir,
        "next_status_dir": next_status_dir,
        "next_created_dir": next_created_dir,
        "is_sort_name": sort_by == "name" || sort_by == "title",
        "is_sort_type": sort_by == "type",
        "is_sort_status": sort_by == "status",
        "is_sort_created": sort_by == "created_at" || sort_by == "created",
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/products/list"
    } else {
        "admin/templates/commerce/products/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

 pub async fn edit_product(
     State(state): State<Arc<AppState>>,
     Path(id): Path<String>,
     headers: HeaderMap,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     let data = service.get_product_edit_data(&id).await.unwrap_or(json!({}));

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/products/edit"
    } else {
        "admin/templates/commerce/products/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

async fn fetch_product_edit_data(state: &AppState, id: &str) -> serde_json::Value {
    let service = AdminProductService::new(state.db.clone());
    service.get_product_edit_data(id).await.unwrap_or(json!({}))
}

 pub async fn add_variant(
     State(state): State<Arc<AppState>>,
     Path(id): Path<String>,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     let _ = service.create_variant(&id).await;

     let data = fetch_product_edit_data(&state, &id).await;
     let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
     Html(rendered)
 }

 pub async fn add_image(
     State(state): State<Arc<AppState>>,
     Path(id): Path<String>,
     multipart: Multipart,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     
     if let Err(e) = service.add_image_from_multipart(&id, state.image_storage.clone(), multipart).await {
         tracing::error!("Failed to add image: {}", e);
         return (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to add image: {}", e)).into_response();
     }
     
     let data = fetch_product_edit_data(&state, &id).await;
     let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
     Html(rendered).into_response()
 }

 pub async fn delete_image(
     State(state): State<Arc<AppState>>,
     Path((id, image_id)): Path<(String, String)>,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     
     if let Err(e) = service.delete_image(&image_id).await {
         tracing::error!("Failed to delete image: {}", e);
         return (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to delete image: {}", e)).into_response();
     }
     
     let data = fetch_product_edit_data(&state, &id).await;
     let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
     Html(rendered).into_response()
 }

 pub async fn make_image_featured(
     State(state): State<Arc<AppState>>,
     Path((id, image_id)): Path<(String, String)>,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     
     if let Err(e) = service.make_image_featured(&id, &image_id).await {
         tracing::error!("Failed to make image featured: {:?}", e);
         return (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to make image featured: {}", e)).into_response();
     }
     
     let data = fetch_product_edit_data(&state, &id).await;
     let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
     Html(rendered).into_response()
 }

 pub async fn add_variant_image(
     State(state): State<Arc<AppState>>,
     Path((id, variant_id)): Path<(String, String)>,
     multipart: Multipart,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     
     if let Err(e) = service.add_variant_image_from_multipart(&variant_id, multipart, state.image_storage.clone()).await {
         tracing::error!("Failed to add variant image: {}", e);
         return (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to add variant image: {}", e)).into_response();
     }
     
     let data = fetch_product_edit_data(&state, &id).await;
     let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
     Html(rendered).into_response()
 }

 pub async fn delete_variant_image(
     State(state): State<Arc<AppState>>,
     Path((id, variant_id)): Path<(String, String)>,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     
     if let Err(e) = service.delete_variant_image(&variant_id).await {
         tracing::error!("Failed to delete variant image: {}", e);
         return (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to delete variant image: {}", e)).into_response();
     }
     
     let data = fetch_product_edit_data(&state, &id).await;
     let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
     Html(rendered).into_response()
 }

 pub async fn update_product(
     State(state): State<Arc<AppState>>,
     Path(id): Path<String>,
     axum::extract::Json(form): axum::extract::Json<ProductJsonData>,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     
     match service.update_product_from_json(&id, form).await {
         Ok(()) => {
             let data = fetch_product_edit_data(&state, &id).await;
             let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
             let mut response = Html(rendered).into_response();
             response.headers_mut().insert("HX-Trigger", "productUpdated".parse().unwrap());
             response
         }
         Err(e) => {
             tracing::error!("Failed to update product: {}", e);
             (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to update product: {}", e)).into_response()
         }
     }
 }

 pub async fn list_product_types(
     State(state): State<Arc<AppState>>,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     let product_types = service.get_product_types().await.unwrap_or_default();

     let data = serde_json::json!({
         "product_types": product_types,
     });

     axum::Json(data)
 }

 pub async fn list_product_vendors(
     State(state): State<Arc<AppState>>,
 ) -> impl IntoResponse {
     let service = AdminProductService::new(state.db.clone());
     let product_vendors = service.get_product_vendors().await.unwrap_or_default();

     let data = serde_json::json!({
         "product_vendors": product_vendors,
     });

     axum::Json(data)
 }

 pub async fn create_product_type_or_vendor(
     State(state): State<Arc<AppState>>,
     axum::extract::Json(data): axum::extract::Json<serde_json::Value>,
 ) -> impl IntoResponse {
     let title = data.get("title")
         .and_then(|t| t.as_str())
         .unwrap_or("");

     let table = data.get("table")
         .and_then(|t| t.as_str())
         .unwrap_or("cartanza_product_types");

     let service = AdminProductService::new(state.db.clone());
     
     let result = if table == "cartanza_product_types" {
         service.create_product_type(title).await
     } else if table == "cartanza_product_vendors" {
         service.create_product_vendor(title).await
     } else {
         return (
             StatusCode::BAD_REQUEST,
             format!("Invalid table: {}", table),
         ).into_response();
     };

     match result {
         Ok(id) => {
             let response_data = serde_json::json!({
                 "id": id,
                 "title": title
             });
             (StatusCode::OK, axum::Json(response_data)).into_response()
         },
         Err(e) => (
             StatusCode::INTERNAL_SERVER_ERROR,
             format!("Failed to create: {}", e),
         ).into_response(),
     }
 }

pub async fn delete_product(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());

    match service.delete_product(&id).await {
        Ok(deleted) => {
            let mut headers = HeaderMap::new();
            if deleted {
                headers.insert("HX-Redirect", "/ghost/commerce/products".parse().unwrap());
            } else {
                headers.insert("HX-Redirect", format!("/ghost/commerce/products/{}", id).parse().unwrap());
            }
            (StatusCode::NO_CONTENT, headers).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to delete product: {}", e),
        ).into_response(),
    }
}

pub async fn publish_product(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());

    match service.publish_product(&id).await {
        Ok(_) => {
            let data = fetch_product_edit_data(&state, &id).await;
            let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
            let mut response = Html(rendered).into_response();
            response.headers_mut().insert("HX-Trigger", "productUpdated".parse().unwrap());
            response
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to publish product: {}", e),
        ).into_response(),
    }
}

pub async fn unpublish_product(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());

    match service.unpublish_product(&id).await {
        Ok(_) => {
            let data = fetch_product_edit_data(&state, &id).await;
            let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
            let mut response = Html(rendered).into_response();
            response.headers_mut().insert("HX-Trigger", "productUpdated".parse().unwrap());
            response
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to unpublish product: {}", e),
        ).into_response(),
    }
}

#[derive(Deserialize)]
pub struct BulkActionRequest {
    pub ids: Vec<String>,
}

pub async fn bulk_publish_products(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(payload): axum::extract::Json<BulkActionRequest>,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());

    match service.bulk_publish_products(&payload.ids).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to bulk publish products: {}", e),
        ).into_response(),
    }
}

pub async fn bulk_unpublish_products(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(payload): axum::extract::Json<BulkActionRequest>,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());

    match service.bulk_unpublish_products(&payload.ids).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to bulk unpublish products: {}", e),
        ).into_response(),
    }
}


pub async fn new_product(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());
    let product_types = service.get_product_types().await.unwrap_or_default();
    let product_vendors = service.get_product_vendors().await.unwrap_or_default();

    let data = json!({
        "product": {
            "id": "new",
            "slug": "",
            "title": "",
            "description": "",
            "gift_card": 0,
            "event": 0,
            "seotitle": "",
            "seodescription": "",
            "template": "",
            "product_types_id": "default",
            "product_vendors_id": "default",
            "option_1_id": serde_json::Value::Null,
            "option_2_id": serde_json::Value::Null,
            "option_3_id": serde_json::Value::Null,
            "created_at": chrono::Utc::now().naive_utc(),
            "published_at": serde_json::Value::Null,
        },
        "product_types": product_types,
        "product_vendors": product_vendors,
        "variants": vec![json!({
            "id": "new_variant_1",
            "products_id": "new",
            "option_1_values_id": serde_json::Value::Null,
            "option_2_values_id": serde_json::Value::Null,
            "option_3_values_id": serde_json::Value::Null,
            "price": 0,
            "compare_at_price": serde_json::Value::Null,
            "inventory_quantity": 0,
            "sku": "",
            "weight": 0,
            "weight_unit": "g",
            "taxable": 1,
            "requires_shipping": 1,
            "digital": 0,
            "barcode": serde_json::Value::Null,
            "created_at": chrono::Utc::now().naive_utc(),
            "starts_at": serde_json::Value::Null,
            "ends_at": serde_json::Value::Null,
            "location": serde_json::Value::Null,
            "cost_per_item": serde_json::Value::Null,
            "image_src": serde_json::Value::Null,
            "image_alt": serde_json::Value::Null,
            "image_height": serde_json::Value::Null,
            "image_width": serde_json::Value::Null,
            "name": "Default"
        })],
        "variant_count": 1,
        "images": serde_json::Value::Array(vec![]),
        "image_count": 0,
        "options": serde_json::Value::Array(vec![]),
        "option_values": serde_json::Value::Array(vec![]),
        "product_tags": serde_json::Value::Array(vec![]),
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/products/edit"
    } else {
        "admin/templates/commerce/products/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn create_product(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(form): axum::extract::Json<ProductJsonData>,
) -> impl IntoResponse {
    let service = AdminProductService::new(state.db.clone());

    match service.create_product_from_json(form).await {
        Ok(new_id) => {
            let data = fetch_product_edit_data(&state, &new_id).await;
            let rendered = render_template(&state, "admin/templates/commerce/products/edit", data, None, None, None).await;
            let mut response = Html(rendered).into_response();
            response.headers_mut().insert("HX-Trigger", "productCreated".parse().unwrap());
            response
        }
        Err(e) => {
            tracing::error!("Failed to create product: {}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to create product: {}", e)).into_response()
        }
    }
}



