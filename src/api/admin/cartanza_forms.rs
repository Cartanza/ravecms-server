//! Admin API: Cartanza Forms management.
//! 
//! Custom Cartanza e-commerce contact/lead forms.
//! 
//! # Endpoints
//! - `GET /cartanzaforms` - List forms
//! - `POST /cartanzaforms` - Create form
//! - `GET /cartanzaforms/{id}` - Get form
//! - `PUT /cartanzaforms/{id}` - Update form
//! - `DELETE /cartanzaforms/{id}` - Delete form

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::form_service::FormService;
use std::sync::Arc;
use serde::Deserialize;
use axum::http::StatusCode;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzaforms", get(browse_forms))
        .route("/cartanzaforms", post(add_form))
        .route("/cartanzaforms/{id}", get(read_form))
        .route("/cartanzaforms/{id}", put(edit_form))
        .route("/cartanzaforms/{id}", delete(destroy_form))
}

async fn browse_forms(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());
    
    let forms = match form_service.get_all_forms().await {
        Ok(f) => f,
        Err(_) => vec![],
    };

    Json(json!({ "cartanzaforms": forms }))
}

async fn read_form(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());
    
    match form_service.get_form_by_id_raw(&id).await {
        Ok(Some(f)) => Json(json!({ "cartanzaforms": [f] })),
        Ok(None) => Json(json!({ "cartanzaforms": [] })),
        Err(_) => Json(json!({ "cartanzaforms": [] })),
    }
}

#[derive(Deserialize)]
struct FormInput {
    name: String,
    code: String,
    r#type: Option<String>,
    status: Option<String>,
    design: serde_json::Value,
}

#[derive(Deserialize)]
struct FormPayload {
    cartanzaforms: Vec<FormInput>,
}

async fn add_form(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<FormPayload>,
) -> impl IntoResponse {
    if payload.cartanzaforms.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.cartanzaforms[0];
    let form_service = FormService::new(state.db.clone());
    
    match form_service.create_form(
        input.name.clone(),
        input.code.clone(),
        input.r#type.clone(),
        input.status.clone(),
        input.design.clone(),
    ).await {
        Ok(id) => {
            let form = form_service.get_form_by_id_raw(&id).await;
            match form {
                Ok(Some(f)) => (StatusCode::CREATED, Json(json!({ "cartanzaforms": [f] }))).into_response(),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created form"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn edit_form(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<FormPayload>,
) -> impl IntoResponse {
    if payload.cartanzaforms.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.cartanzaforms[0];
    let form_service = FormService::new(state.db.clone());
    
    let design = input.design.clone();
    let r#type = input.r#type.clone().unwrap_or_default();
    let status = input.status.clone().unwrap_or_default();
    
    match form_service.update_form(&id, input.name.clone(), input.code.clone(), r#type, status, design).await {
        Ok(_) => {
            let form = form_service.get_form_by_id_raw(&id).await;
            match form {
                Ok(Some(f)) => Json(json!({ "cartanzaforms": [f] })).into_response(),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch updated form"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn destroy_form(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());
    
    match form_service.delete_form(&id).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
