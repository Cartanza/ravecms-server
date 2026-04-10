//! Admin API: Cartanza Collections management.
//! 
//! Custom Cartanza content/product collections management.
//! 
//! # Endpoints
//! - `GET /cartanzacollections` - List collections
//! - `POST /cartanzacollections` - Create collection
//! - `GET /cartanzacollections/{id}` - Get collection
//! - `PUT /cartanzacollections/{id}` - Update collection
//! - `DELETE /cartanzacollections/{id}` - Delete collection

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::collection_service::{CollectionInput as ServiceCollectionInput, CollectionService};
use std::sync::Arc;
use serde::Deserialize;
use axum::http::StatusCode;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzacollections", get(browse_collections))
        .route("/cartanzacollections", post(add_collection))
        .route("/cartanzacollections/{id}", get(read_collection))
        .route("/cartanzacollections/{id}", put(edit_collection))
        .route("/cartanzacollections/{id}", delete(destroy_collection))
}

async fn browse_collections(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let collection_service = CollectionService::new(state.db.clone());
    
    let collections = match collection_service.get_all_collections().await {
        Ok(c) => c,
        Err(_) => vec![],
    };

    Json(json!({ "cartanzacollections": collections }))
}

async fn read_collection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let collection_service = CollectionService::new(state.db.clone());
    
    match collection_service.get_collection_by_id_raw(&id).await {
        Ok(Some(c)) => Json(json!({ "cartanzacollections": [c] })),
        Ok(None) => Json(json!({ "cartanzacollections": [] })),
        Err(_) => Json(json!({ "cartanzacollections": [] })),
    }
}

#[derive(Deserialize)]
struct ApiCollectionInput {
    title: String,
    slug: Option<String>,
    description: Option<String>,
    image_src: Option<String>,
    image_alt: Option<String>,
}

#[derive(Deserialize)]
struct CollectionPayload {
    cartanzacollections: Vec<ApiCollectionInput>,
}

async fn add_collection(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<CollectionPayload>,
) -> impl IntoResponse {
    if payload.cartanzacollections.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.cartanzacollections[0];
    let collection_service = CollectionService::new(state.db.clone());
    
    let service_input = ServiceCollectionInput {
        title: input.title.clone(),
        slug: input.slug.clone(),
        description: input.description.clone(),
        image_src: input.image_src.clone(),
        image_alt: input.image_alt.clone(),
        image_width: None,
        image_height: None,
        product_ids: None,
    };

    match collection_service.create_collection(service_input).await {
        Ok(id) => {
            let collection = collection_service.get_collection_by_id_raw(&id).await;
            match collection {
                Ok(Some(c)) => (StatusCode::CREATED, Json(json!({ "cartanzacollections": [c] }))).into_response(),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created collection"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn edit_collection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<CollectionPayload>,
) -> impl IntoResponse {
    if payload.cartanzacollections.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.cartanzacollections[0];
    let collection_service = CollectionService::new(state.db.clone());
    
    let service_input = ServiceCollectionInput {
        title: input.title.clone(),
        slug: input.slug.clone(),
        description: input.description.clone(),
        image_src: input.image_src.clone(),
        image_alt: input.image_alt.clone(),
        image_width: None,
        image_height: None,
        product_ids: None,
    };

    match collection_service.update_collection(&id, service_input).await {
        Ok(collection) => Json(json!({ "cartanzacollections": [collection] })).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn destroy_collection(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let collection_service = CollectionService::new(state.db.clone());
    
    match collection_service.delete_collection(&id).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
