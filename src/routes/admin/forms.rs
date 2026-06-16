//! Admin forms route - Form management.
//! 
//! Handles form/lead capture form listing and editor pages.

use crate::models::*;
use crate::render_template;
use crate::services::form_service::FormService;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use serde_json::json;
use std::sync::Arc;

#[derive(serde::Deserialize, Clone, Debug)]
pub struct UpdateFormRequest {
    pub name: String,
    pub code: String,
    pub r#type: String,
    pub status: String,
    pub design: String,
}

pub async fn update_form(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    axum::extract::Form(form): axum::extract::Form<UpdateFormRequest>,
) -> impl IntoResponse {
    let design_json: serde_json::Value = serde_json::from_str(&form.design).unwrap_or(json!({"fields": []}));
    let form_service = FormService::new(state.db.clone());
    
    if id == "new" {
        match form_service.create_form(
            form.name,
            form.code,
            Some(form.r#type),
            Some(form.status),
            design_json,
        ).await {
            Ok(new_id) => {
                let mut h = HeaderMap::new();
                h.insert("HX-Redirect", format!("/ghost/forms/forms/{}", new_id).parse().unwrap());
                (StatusCode::SEE_OTHER, h).into_response()
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to create form: {}", e),
            ).into_response(),
        }
    } else {
        let result = form_service.update_form(
            &id,
            form.name,
            form.code,
            form.r#type,
            form.status,
            design_json,
        ).await;

        match result {
            Ok(_) => {
                let mut h = HeaderMap::new();
                h.insert("hx-request", "true".parse().unwrap());
                let mut response = get_form(State(state), Path(id), h).await.into_response();
                response.headers_mut().insert("HX-Trigger", "formUpdated".parse().unwrap());
                response
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to update form: {}", e),
            )
                .into_response(),
        }
    }
}

/// Forms index - redirect or overview page
pub async fn forms_index(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/forms/overview"
    } else {
        "admin/templates/forms/overview_index"
    };

    let rendered = render_template(&state, template, json!({}), None, None, None).await;
    Html(rendered)
}

/// List all forms (designs)
pub async fn list_forms(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());
    let forms = form_service.get_forms(100).await.unwrap_or_default();

    let data = json!({
        "forms": forms,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/forms/forms_list"
    } else {
        "admin/templates/forms/forms_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

/// Get a specific form design
pub async fn get_form(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());
    
    let (form, entry_count) = if id == "new" {
        let default_form = CartanzaForm {
            id: "new".to_string(),
            name: Some("New Form".to_string()),
            code: Some("".to_string()),
            design: Some(json!({"fields": []})),
            created_at: None,
            updated_at: None,
            status: Some("active".to_string()),
            r#type: Some("embed".to_string()),
        };
        (Some(default_form), 0)
    } else {
        let f = form_service.get_form_by_id(&id).await.unwrap_or(None);
        let count = form_service.get_entry_count_for_form(&id).await.unwrap_or(0);
        (f, count)
    };

    let data = json!({
        "form": form,
        "entry_count": entry_count,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/forms/detail"
    } else {
        "admin/templates/forms/detail_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

/// List all form entries (across all forms)
pub async fn list_all_entries(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let start = std::time::Instant::now();
    let form_service = FormService::new(state.db.clone());

    let entries = form_service.get_all_entries(100).await.unwrap_or_default();
    let db_time = start.elapsed();
    let entry_count = entries.len();

    let data = json!({
        "entries": entries,
        "entry_count": entry_count,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/forms/all_entries"
    } else {
        "admin/templates/forms/all_entries_index"
    };

    let render_start = std::time::Instant::now();
    let rendered = render_template(&state, template, data, None, None, None).await;
    let render_time = render_start.elapsed();

    let total_time = start.elapsed();
    println!(
        "PERF [list_all_entries]: total={:?}, db={:?}, render={:?}",
        total_time, db_time, render_time
    );

    Html(rendered)
}

/// List entries for a specific form
pub async fn list_form_entries(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let start = std::time::Instant::now();
    let form_service = FormService::new(state.db.clone());

    let form = form_service.get_form_by_id(&id).await.unwrap_or(None);
    let entries = form_service.get_entries_for_form(&id, 100).await.unwrap_or_default();
    let db_time = start.elapsed();
    let entry_count = entries.len();

    let data = json!({
        "form": form,
        "entries": entries,
        "entry_count": entry_count,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/forms/entries"
    } else {
        "admin/templates/forms/entries_index"
    };

    let render_start = std::time::Instant::now();
    let rendered = render_template(&state, template, data, None, None, None).await;
    let render_time = render_start.elapsed();

    let total_time = start.elapsed();
    println!(
        "PERF [list_form_entries]: total={:?}, db={:?}, render={:?}",
        total_time, db_time, render_time
    );

    Html(rendered)
}

/// Get a specific form entry detail
pub async fn get_entry(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());
    
    let entry = form_service.get_entry_by_id(&id).await.unwrap_or(None);

    if let Some(entry) = entry {
        let data = json!({
            "entry": entry,
        });
        let rendered = render_template(&state, "admin/templates/forms/entry_detail", data, None, None, None).await;
        Html(rendered).into_response()
    } else {
        (StatusCode::NOT_FOUND, "Entry not found").into_response()
    }
}

pub async fn delete_form(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());

    match form_service.delete_form(&id).await {
        Ok(_) => {
            let mut headers = HeaderMap::new();
            headers.insert("HX-Redirect", "/ghost/forms/forms".parse().unwrap());
            (StatusCode::NO_CONTENT, headers).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to delete form: {}", e),
        ).into_response(),
    }
}

pub async fn delete_entry(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let form_service = FormService::new(state.db.clone());

    match form_service.delete_entry(&id).await {
        Ok(_) => {
            let mut headers = HeaderMap::new();
            headers.insert("HX-Redirect", "/ghost/forms/entries".parse().unwrap());
            (StatusCode::NO_CONTENT, headers).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to delete entry: {}", e),
        ).into_response(),
    }
}

