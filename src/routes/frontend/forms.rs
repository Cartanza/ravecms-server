//! Forms route - Contact/lead form handling.
//! 
//! Handles Cartanza form submissions from website forms.

use crate::models::{AppState, CartanzaForm, CartanzaFormEntry};
use crate::routes::member::CurrentMember;
use axum::{
    extract::{Form, Query, State},
    response::{IntoResponse, Json, Response},
    Extension,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{query, query_as};
use std::collections::HashMap;
use std::sync::Arc;

fn generate_id() -> String {
    let mut rng = rand::thread_rng();
    let bytes: [u8; 12] = rand::Rng::gen(&mut rng);
    data_encoding::HEXLOWER.encode(&bytes)
}

#[derive(Deserialize)]
pub struct FormQuery {
    code: Option<String>,
}

#[derive(Serialize)]
pub struct ErrorMap {
    status: u16,
    message: String,
    description: String,
}

fn sanitize_input(input: &str) -> String {
    crate::validation::sanitize_html(input)
}

fn set_no_cache(res: &mut Response) {
    let headers = res.headers_mut();
    headers.insert(
        "Cache-Control",
        "no-cache, no-store, max-age=0, must-revalidate"
            .parse()
            .unwrap(),
    );
    headers.insert("Pragma", "no-cache".parse().unwrap());
    headers.insert("Expires", "0".parse().unwrap());
    headers.insert("X-Content-Type-Options", "nosniff".parse().unwrap());
    headers.insert(
        "Strict-Transport-Security",
        "max-age=31536000; includeSubDomains".parse().unwrap(),
    );
    headers.insert("X-XSS-Protection", "1; mode=block".parse().unwrap());
}

pub async fn get_form(
    State(state): State<Arc<AppState>>,
    Query(query_params): Query<FormQuery>,
) -> impl IntoResponse {
    let code = match query_params.code {
        Some(c) => c,
        None => return (axum::http::StatusCode::BAD_REQUEST, "Missing code").into_response(),
    };

    if !crate::validation::validate_code(&code) {
        return (axum::http::StatusCode::BAD_REQUEST, "Invalid code").into_response();
    }

    let form: Option<CartanzaForm> = query_as!(
        CartanzaForm,
        r#"SELECT id as "id!", name, code, design as "design: serde_json::Value", created_at, updated_at, status, type as "type" FROM cartanza_forms WHERE code = ?"#,
        code
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    if let Some(form) = form {
        // Map to ensure exact JSON format requested
        let form_json = json!({
            "code": form.code,
            "id": form.id,
            "name": form.name,
            "type": form.r#type,
            "status": form.status,
            "design": form.design,
            "created_at": form.created_at.map(|dt| chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(dt, chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
            "updated_at": form.updated_at.map(|dt| chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(dt, chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        });
        let mut res = Json(form_json).into_response();
        set_no_cache(&mut res);
        res
    } else {
        (axum::http::StatusCode::NOT_FOUND, "Form not found").into_response()
    }
}

pub async fn add_form_entry(
    State(state): State<Arc<AppState>>,
    member: Option<Extension<CurrentMember>>,
    Form(payload): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let form_code = payload.get("hidden_code");
    if form_code.is_none() {
        return (axum::http::StatusCode::BAD_REQUEST, "Missing hidden_code").into_response();
    }
    let form_code = form_code.unwrap();

    if !crate::validation::validate_code(form_code) {
        return (axum::http::StatusCode::BAD_REQUEST, "Invalid code").into_response();
    }

    if let Some(email) = payload.get("email") {
        if !email.is_empty() {
            if !crate::validation::validate_email(email) {
                return (axum::http::StatusCode::BAD_REQUEST, "Invalid email").into_response();
            }
        }
    }

    let form: Option<CartanzaForm> = query_as!(
        CartanzaForm,
        r#"SELECT id as "id!", name, code, design as "design: serde_json::Value", created_at, updated_at, status, type as "type" FROM cartanza_forms WHERE code = ?"#,
        form_code
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let form = match form {
        Some(f) => f,
        None => return (axum::http::StatusCode::NOT_FOUND, "Form not found").into_response(),
    };

    // Check if form is active
    if form.status.as_deref() != Some("active") {
        return (axum::http::StatusCode::FORBIDDEN, "Form is not active").into_response();
    }

    let mut content = json!({});
    content["name"] = json!(form.name.clone().unwrap_or_default());

    for (k, v) in &payload {
        if k.starts_with("hidden_") {
            content[k.trim_start_matches("hidden_")] = json!(sanitize_input(v));
        }
    }

    if let Some(fields) = form
        .design
        .as_ref()
        .and_then(|d: &serde_json::Value| d.get("fields"))
        .and_then(|f: &serde_json::Value| f.as_array())
    {
        let mut new_fields: Vec<serde_json::Value> = fields.clone();
        for field in new_fields.iter_mut() {
            if let Some(obj) = field.as_object_mut() {
                obj.remove("last");
                obj.remove("classes");
                obj.remove("styles");
                obj.remove("placeholder");

                let code = obj
                    .get("code")
                    .and_then(|c: &serde_json::Value| c.as_str())
                    .unwrap_or("");
                let val = payload.get(code);

                if obj.get("type").and_then(|t: &serde_json::Value| t.as_str()) == Some("checkbox")
                {
                    obj.insert("value".to_string(), json!(val == Some(&"on".to_string())));
                } else {
                    obj.insert(
                        "value".to_string(),
                        json!(sanitize_input(val.unwrap_or(&"".to_string()))),
                    );
                }
            }
        }
        content["fields"] = json!(new_fields);
    }

    // Handle RSVP token if present in content
    if let Some(rsvp_token) = content.get("rsvp_token").and_then(|v| v.as_str()) {
        let _ = query!(
            "UPDATE cartanza_orders SET rsvp_status = 'registered' WHERE token = ?",
            rsvp_token
        )
        .execute(&state.db)
        .await;
    }

    let member_id = member.map(|Extension(m)| m.0.id);
    let email = payload.get("email").cloned();
    let new_id = generate_id();
    let now = Utc::now().naive_utc();

    let result = query!(
        "INSERT INTO cartanza_form_entries (id, forms_id, member_id, email, content, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        new_id, form.id, member_id, email, content, now
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(_) => {
            let entry = CartanzaFormEntry {
                id: new_id,
                forms_id: form.id,
                member_id,
                email,
                content,
                created_at: now,
            };

            let mut res = Json(entry).into_response();
            set_no_cache(&mut res);
            res
        }
        Err(e) => (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorMap {
                status: 500,
                message: e.to_string(),
                description: "Database error".to_string(),
            }),
        )
            .into_response(),
    }
}
