//! Admin API: Members management.
//! 
//! CRUD operations for site members (newsletter subscribers).
//! 
//! # Endpoints
//! - `GET /members` - List all members
//! - `POST /members` - Create new member
//! - `GET /members/{id}` - Get member by ID
//! - `PUT /members/{id}` - Update member
//! - `DELETE /members/{id}` - Delete member

use axum::{
    routing::{get, post, put, delete},
    Router,
    response::{Json, IntoResponse},
    extract::{State, Path},
};
use serde_json::{json};
use crate::models::AppState;
use crate::services::member_service::AdminMemberService;
use std::sync::Arc;
use serde::Deserialize;
use axum::http::StatusCode;

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/members", get(browse_members))
        .route("/members", post(add_member))
        .route("/members/{id}", get(read_member))
        .route("/members/{id}", put(edit_member))
        .route("/members/{id}", delete(destroy_member))
}

async fn browse_members(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let member_service = AdminMemberService::new(state.db.clone());
    
    let members = match member_service.get_all_members().await {
        Ok(m) => m,
        Err(_) => vec![],
    };

    Json(json!({ "members": members }))
}

async fn read_member(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let member_service = AdminMemberService::new(state.db.clone());
    
    match member_service.get_member_by_id_raw(&id).await {
        Ok(Some(m)) => Json(json!({ "members": [m] })),
        Ok(None) => Json(json!({ "members": [] })),
        Err(_) => Json(json!({ "members": [] })),
    }
}

#[derive(Deserialize)]
struct MemberInput {
    name: Option<String>,
    email: String,
    status: Option<String>,
}

#[derive(Deserialize)]
struct MemberPayload {
    members: Vec<MemberInput>,
}

async fn add_member(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<MemberPayload>,
) -> impl IntoResponse {
    if payload.members.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.members[0];
    let member_service = AdminMemberService::new(state.db.clone());
    
    let status = input.status.clone().unwrap_or_else(|| "free".to_string());
    
    match member_service.create_member(input.name.clone(), input.email.clone(), status).await {
        Ok(id) => {
            let _ = state.member_events_service.log_created_event(&id, "admin", None).await;
            let _ = state.member_events_service.log_status_event(&id, None, "free").await;
            let _ = state.member_events_service.log_subscribe_event(&id, true, Some("admin"), None).await;

            match member_service.get_member_by_id_raw(&id).await {
                Ok(Some(m)) => (StatusCode::CREATED, Json(json!({ "members": [m] }))).into_response(),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch created member"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn edit_member(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(payload): Json<MemberPayload>,
) -> impl IntoResponse {
    if payload.members.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "errors": [{"message": "No data provided"}] }))).into_response();
    }

    let input = &payload.members[0];
    let member_service = AdminMemberService::new(state.db.clone());
    
    let old_member: Option<(String, String)> = sqlx::query_as("SELECT status, email FROM members WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

    let status = input.status.clone().unwrap_or_else(|| "free".to_string());
    
    match member_service.update_member(&id, input.name.clone(), input.email.clone(), status.clone()).await {
        Ok(_) => {
            if let Some((old_status, old_email)) = old_member {
                if old_status != status {
                    let _ = state.member_events_service.log_status_event(&id, Some(&old_status), &status).await;
                }
                if old_email != input.email {
                    let _ = state.member_events_service.log_email_change_event(&id, &old_email, &input.email).await;
                }
            }

            match member_service.get_member_by_id_raw(&id).await {
                Ok(Some(m)) => Json(json!({ "members": [m] })).into_response(),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": "Failed to fetch updated member"}] }))).into_response(),
            }
        },
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [{"message": format!("Database error: {}", e)}] }))).into_response(),
    }
}

async fn destroy_member(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let member_service = AdminMemberService::new(state.db.clone());
    
    match member_service.delete_member(&id).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
