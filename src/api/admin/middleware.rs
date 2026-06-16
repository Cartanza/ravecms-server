use axum::{
    http::{StatusCode, Method, HeaderMap},
    response::{Response, IntoResponse},
    middleware::Next,
    extract::{Request, State},
};
use tower_sessions::Session;
use crate::models::{AppState, ApiKey};
use std::sync::Arc;
use jsonwebtoken::{decode, DecodingKey, Validation, Algorithm};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    // Standard claims
    aud: Option<String>, // Audience (optional)
    exp: usize, // Expiration time
    iat: usize, // Issued at
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub enum AdminAuthContext {
    User { user_id: String, user: crate::models::User },
    Integration { api_key: ApiKey },
}

impl AdminAuthContext {
    pub fn actor(&self) -> (String, crate::models::ActorType) {
        match self {
            AdminAuthContext::User { user_id, .. } => (user_id.clone(), crate::models::ActorType::User),
            AdminAuthContext::Integration { api_key } => (api_key.id.clone(), crate::models::ActorType::Integration),
        }
    }
}

pub async fn auth_admin_api(
    State(state): State<Arc<AppState>>,
    session: Session,
    headers: HeaderMap,
    mut req: Request,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    let method = req.method().clone();

    // 0. Ensure CSRF token exists in session
    let csrf_stored: String = match session.get::<String>("csrf_token").await.unwrap_or(None) {
        Some(token) => token,
        None => {
            let new_token = data_encoding::HEXLOWER.encode(&rand::random::<[u8; 32]>());
            let _ = session.insert("csrf_token", &new_token).await;
            new_token
        }
    };

    // Wrap the rest of the request in the CSRF token scope so templates can access it
    crate::CSRF_TOKEN.scope(csrf_stored.clone(), async move {
        // 0.1 CSRF advisory check for state-changing requests.
        // Primary CSRF protection is via SameSite=Lax session cookies, which prevent
        // cross-origin POST requests from sending the session cookie at all.
        // Token-based validation is logged as advisory for future hardening — once all
        // admin JS/HTMX paths consistently send x-csrf-token, this can be made blocking.
        if let Ok(Some(_)) = session.get::<String>("user_id").await {
            if method == Method::POST || method == Method::PUT || method == Method::DELETE || method == Method::PATCH {
                let header_token = headers.get("x-csrf-token")
                    .and_then(|h| h.to_str().ok());
                
                if header_token != Some(&csrf_stored) {
                    tracing::debug!("CSRF token not present for {} {} (SameSite=Lax provides protection)", method, path);
                }
            }
        }
        
        // 1. Check for User Session (Standard Admin Access)
        if let Ok(Some(user_id)) = session.get::<String>("user_id").await {
            let user = sqlx::query_as::<_, crate::models::User>("SELECT * FROM users WHERE id = ?")
                .bind(&user_id)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten();

            if let Some(user) = user {
                // RBAC: Check permissions
                if let Some((object_type, action_type)) = get_required_permission(&req) {
                    if !state.permission_service.has_permission(&user_id, object_type, action_type).await {
                        tracing::warn!("Permission Denied for user {} on {}:{}", user_id, object_type, action_type);
                        return StatusCode::FORBIDDEN.into_response();
                    }
                }

                req.extensions_mut().insert(AdminAuthContext::User { user_id, user });
                return next.run(req).await;
            }
        }
        
        // 2. Check for Bearer Token (Integration/API Key Access)
        if let Some(auth_header) = headers.get("Authorization") {
            if let Ok(auth_str) = auth_header.to_str() {
                if auth_str.starts_with("Ghost ") {
                    let token = &auth_str[6..];
                    
                    let header = match jsonwebtoken::decode_header(token) {
                        Ok(h) => h,
                        Err(_) => return StatusCode::UNAUTHORIZED.into_response(),
                    };

                    let kid = match header.kid {
                        Some(k) => k,
                        None => return StatusCode::UNAUTHORIZED.into_response(),
                    };

                    let api_key_result = sqlx::query_as::<_, ApiKey>("SELECT * FROM api_keys WHERE id = ? AND type = 'admin'")
                        .bind(&kid)
                        .fetch_optional(&state.db)
                        .await;

                    if let Ok(Some(api_key)) = api_key_result {
                        let secret_bytes = match data_encoding::HEXLOWER.decode(api_key.secret.as_bytes()) {
                            Ok(b) => b,
                            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(), 
                        };

                        let mut validation = Validation::new(Algorithm::HS256);
                        validation.validate_aud = false;

                        match decode::<Claims>(
                            token, 
                            &DecodingKey::from_secret(&secret_bytes), 
                            &validation
                        ) {
                            Ok(_) => {
                                if !is_request_allowed_for_integration(&req) {
                                    return StatusCode::NOT_IMPLEMENTED.into_response(); // 501
                                }

                                req.extensions_mut().insert(AdminAuthContext::Integration { api_key });
                                return next.run(req).await;
                            }
                            Err(_) => return StatusCode::UNAUTHORIZED.into_response(),
                        }
                    }
                }
            }
        }

        tracing::debug!("auth_admin_api redirecting unauthenticated request to signin");
        let is_htmx = headers.contains_key("hx-request");
        
        if path.contains("/api/admin") {
            StatusCode::UNAUTHORIZED.into_response()
        } else if is_htmx {
            let mut headers = HeaderMap::new();
            headers.insert("HX-Redirect", "/ghost/signin".parse().unwrap());
            (StatusCode::OK, headers).into_response()
        } else {
            axum::response::Redirect::temporary("/ghost/signin").into_response()
        }
    }).await
}


fn get_required_permission(req: &Request) -> Option<(&'static str, &'static str)> {
    let method = req.method();
    let path = req.uri().path();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    
    // Find index of "admin" to find the entity
    let admin_idx = segments.iter().position(|&s| s == "admin")?;
    let entity = segments.get(admin_idx + 1)?;

    let object_type = match *entity {
        "db" => "db",
        "site" => "setting", 
        "explore" => "explore",
        "posts" => "post",
        "pages" => "post", 
        "tags" => "tag",
        "users" => "user",
        "offers" => "offer",
        "tiers" => "product",
        "members" => "member",
        "newsletters" => "newsletter",
        "settings" => "setting",
        "roles" => "role",
        "invites" => "invite",
        "webhooks" => "webhook",
        "integrations" => "integration",
        "api_keys" => "api_key",
        "actions" => "action",
        "labels" => "label",
        "images" => "post", // Images are usually related to posts or settings
        "files" => "post",
        "media" => "post",
        "oembed" => "post",
        "config" => "setting",
        _ => return None,
    };

    let action_type = match *method {
        Method::GET => {
            // Check if there's an ID after the entity (e.g., /posts/123)
            if segments.len() > admin_idx + 2 {
                let sub_segment = segments[admin_idx+2];
                // If it's a known non-ID action like 'browse', use browse
                if sub_segment == "browse" || sub_segment == "export" {
                    "browse"
                } else {
                    "read"
                }
            } else {
                "browse"
            }
        }
        Method::POST => "add",
        Method::PUT | Method::PATCH => "edit",
        Method::DELETE => "destroy",
        _ => return None,
    };

    Some((object_type, action_type))
}

fn is_request_allowed_for_integration(req: &Request) -> bool {
    // Current logic uses a whitelist of allowed entities/methods for Integrations.
    // For now, let's keep it restrictive as it was, or just check if it has A required permission.
    
    let method = req.method();
    let path = req.uri().path();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    
    let entity = match segments.iter().position(|&s| s == "admin").and_then(|i| segments.get(i + 1)) {
        Some(e) => *e,
        None => return false,
    };
    
    match entity {
        "site" => matches!(method, &Method::GET),
        "posts" => matches!(method, &Method::GET | &Method::PUT | &Method::DELETE | &Method::POST),
        "pages" => matches!(method, &Method::GET | &Method::PUT | &Method::DELETE | &Method::POST),
        "images" => matches!(method, &Method::POST),
        "webhooks" => matches!(method, &Method::POST | &Method::PUT | &Method::DELETE),
        "actions" => matches!(method, &Method::GET),
        "tags" => matches!(method, &Method::GET | &Method::PUT | &Method::DELETE | &Method::POST),
        "labels" => matches!(method, &Method::GET | &Method::PUT | &Method::DELETE | &Method::POST),
        "users" => matches!(method, &Method::GET),
        "roles" => matches!(method, &Method::GET),
        "invites" => matches!(method, &Method::POST),
        "themes" => matches!(method, &Method::POST | &Method::PUT),
        "members" => matches!(method, &Method::GET | &Method::PUT | &Method::DELETE | &Method::POST),
        "tiers" => matches!(method, &Method::GET | &Method::PUT | &Method::POST),
        "offers" => matches!(method, &Method::GET | &Method::PUT | &Method::POST),
        "newsletters" => matches!(method, &Method::GET | &Method::PUT | &Method::POST),
        "config" => matches!(method, &Method::GET),
        "explore" => matches!(method, &Method::GET),
        "schedules" => matches!(method, &Method::PUT),
        "files" => matches!(method, &Method::POST),
        "media" => matches!(method, &Method::POST),
        "db" => matches!(method, &Method::POST),
        "settings" => matches!(method, &Method::GET),
        "oembed" => matches!(method, &Method::GET),
        _ => false 
    }
}

