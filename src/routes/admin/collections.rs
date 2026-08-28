//! Admin collections route - Collection management.
//! 
//! Handles content collection listing and editor pages.

use crate::models::*;
use crate::render_template;
use crate::services::collection_service::CollectionService;
use axum::{
    extract::{Path, State, Query},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

#[derive(Debug)]
pub struct CollectionForm {
    pub title: String,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub image_src: Option<String>,
    pub image_alt: Option<String>,
    pub image_width: Option<String>,
    pub image_height: Option<String>,
    pub published_at: Option<String>,
    pub product_ids: Vec<String>,
}

impl CollectionForm {
    pub fn from_params(params: Vec<(String, String)>) -> Self {
        let mut title = String::new();
        let mut description = None;
        let mut slug = None;
        let mut image_src = None;
        let mut image_alt = None;
        let mut image_width = None;
        let mut image_height = None;
        let mut published_at = None;
        let mut product_ids = Vec::new();

        for (k, v) in params {
            match k.as_str() {
                "title" => title = v,
                "description" => description = if v.is_empty() { None } else { Some(v) },
                "slug" => slug = if v.is_empty() { None } else { Some(v) },
                "image_src" => image_src = if v.is_empty() { None } else { Some(v) },
                "image_alt" => image_alt = if v.is_empty() { None } else { Some(v) },
                "image_width" => image_width = if v.is_empty() { None } else { Some(v) },
                "image_height" => image_height = if v.is_empty() { None } else { Some(v) },
                "published_at" => published_at = if v.is_empty() { None } else { Some(v) },
                "product_ids" | "product_ids[]" => {
                    let pid = v.clone();
                    if !pid.is_empty() && !product_ids.contains(&pid) {
                        product_ids.push(pid);
                    }
                }
                _ => {}
            }
        }

        Self {
            title,
            description,
            slug,
            image_src,
            image_alt,
            image_width,
            image_height,
            published_at,
            product_ids,
        }
    }
}

#[derive(serde::Deserialize, Default)]
pub struct CollectionFilters {
    pub search: Option<String>,
}

pub async fn list_collections(
    State(state): State<Arc<AppState>>,
    Query(filters): Query<CollectionFilters>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let collection_service = CollectionService::new(state.db.clone());
    
    let search = filters.search.as_deref().unwrap_or("").trim();
    let collections = match collection_service.get_collections(100, if search.is_empty() { None } else { Some(search) }).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("DEBUG: list_collections error: {}", e);
            vec![]
        }
    };

    let collection_count = collections.len();

    let data = json!({
        "collections": collections,
        "collection_count": collection_count,
        "search": search,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/collections/list"
    } else {
        "admin/templates/commerce/collections/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn new_collection(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let collection_service = CollectionService::new(state.db.clone());
    
    let all_products = match collection_service.get_all_products().await {
        Ok(p) => p,
        Err(_) => vec![],
    };

    let data = json!({
        "collection": serde_json::Value::Null,
        "allproducts": all_products,
        "collectionproductids": serde_json::Value::Array(vec![]),
        "associated_products": serde_json::Value::Array(vec![]),
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/collections/edit"
    } else {
        "admin/templates/commerce/collections/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn create_collection(
    State(state): State<Arc<AppState>>,
    axum::extract::Form(params): axum::extract::Form<Vec<(String, String)>>,
) -> impl IntoResponse {
    let form = CollectionForm::from_params(params);
    let collection_service = CollectionService::new(state.db.clone());
    
    let slug = form.slug.clone().unwrap_or_else(|| {
        form.title
            .to_lowercase()
            .replace(' ', "-")
            .replace(|c| !char::is_alphanumeric(c) && c != '-', "")
    });

    let image_width = form.image_width.and_then(|s| s.parse::<i32>().ok());
    let image_height = form.image_height.and_then(|s| s.parse::<i32>().ok());

    let result = collection_service.create_collection_route(
        form.title,
        slug,
        form.description,
        form.image_src,
        form.image_alt,
        image_width,
        image_height,
        form.product_ids,
    ).await;

    match result {
        Ok(_) => (
            StatusCode::SEE_OTHER,
            "/ghost/commerce/collections".to_string(),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to create collection: {}", e),
        )
            .into_response(),
    }
}

pub async fn edit_collection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let collection_service = CollectionService::new(state.db.clone());
    
    let data = match collection_service.get_collection_edit_data(&id).await {
        Ok(d) => {
            json!({
                "collection": d.collection,
                "allproducts": d.all_products,
                "collectionproductids": d.product_ids,
                "associated_products": d.associated_products,
            })
        }
        Err(e) => {
            eprintln!("DEBUG: edit_collection error: {}", e);
            json!({
                "collection": serde_json::Value::Null as serde_json::Value,
                "allproducts": Vec::<crate::services::collection_service::AdminProductOption>::new(),
                "collectionproductids": Vec::<String>::new(),
                "associated_products": Vec::<crate::services::collection_service::CollectionProduct>::new(),
            })
        }
    };

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/collections/edit"
    } else {
        "admin/templates/commerce/collections/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn update_collection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::Form(params): axum::Form<Vec<(String, String)>>,
) -> impl IntoResponse {
    println!("DEBUG: update_collection called for id: {}", id);
    let form = CollectionForm::from_params(params);
    println!("DEBUG: parsed form: {:?}", form);
    
    let collection_service = CollectionService::new(state.db.clone());
    
    let image_width = form.image_width.and_then(|s| s.parse::<i32>().ok());
    let image_height = form.image_height.and_then(|s| s.parse::<i32>().ok());

    let result = collection_service.update_collection_route(
        &id,
        form.title,
        form.description,
        form.slug,
        form.image_src,
        form.image_alt,
        image_width,
        image_height,
        form.published_at,
        form.product_ids,
    ).await;

    println!("DEBUG: update collection result: {:?}", result);

    match result {
        Ok(_) => {
            let data = match collection_service.get_collection_edit_data(&id).await {
                Ok(d) => json!({
                    "collection": d.collection,
                    "allproducts": d.all_products,
                    "collectionproductids": d.product_ids,
                    "associated_products": d.associated_products,
                }),
                Err(e) => {
                    eprintln!("DEBUG: error fetching edit data: {}", e);
                    json!({
                        "collection": serde_json::Value::Null as serde_json::Value,
                        "allproducts": Vec::<crate::services::collection_service::AdminProductOption>::new(),
                        "collectionproductids": Vec::<String>::new(),
                        "associated_products": Vec::<crate::services::collection_service::CollectionProduct>::new(),
                    })
                }
            };
            let rendered = render_template(&state, "admin/templates/commerce/collections/edit", data, None, None, None).await;
            let mut response = Html(rendered).into_response();
            response.headers_mut().insert("HX-Trigger", "collectionUpdated".parse().unwrap());
            response
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to update collection: {}", e),
        )
            .into_response(),
    }
}

pub async fn delete_collection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let collection_service = CollectionService::new(state.db.clone());

    match collection_service.delete_collection(&id).await {
        Ok(_) => {
            let mut headers = HeaderMap::new();
            headers.insert("HX-Redirect", "/ghost/commerce/collections".parse().unwrap());
            (StatusCode::NO_CONTENT, headers).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to delete collection: {}", e),
        ).into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct BulkCollectionActionRequest {
    pub ids: Vec<String>,
}

pub async fn bulk_publish_collections(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(payload): axum::extract::Json<BulkCollectionActionRequest>,
) -> impl IntoResponse {
    let service = CollectionService::new(state.db.clone());

    match service.bulk_publish_collections(&payload.ids).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to bulk publish collections: {}", e),
        ).into_response(),
    }
}

pub async fn bulk_unpublish_collections(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(payload): axum::extract::Json<BulkCollectionActionRequest>,
) -> impl IntoResponse {
    let service = CollectionService::new(state.db.clone());

    match service.bulk_unpublish_collections(&payload.ids).await {
        Ok(_) => StatusCode::OK.into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to bulk unpublish collections: {}", e),
        ).into_response(),
    }
}


