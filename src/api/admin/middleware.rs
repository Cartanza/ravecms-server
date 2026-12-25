use axum::{
    http::{StatusCode, Method, HeaderMap},
    response::{Response, IntoResponse},
    middleware::Next,
    extract::{OriginalUri, Request, State},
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
    OriginalUri(original_uri): OriginalUri,
    mut req: Request,
    next: Next,
) -> Response {
    // Use OriginalUri because Axum's `Router::nest("/ghost", ...)` and
    // `Router::nest("/ghost/api/admin", ...)` strip the prefix from `req.uri()`.
    let path = original_uri.path().to_string();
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
                // Reject inactive/locked staff accounts
                if user.status != "active" {
                    let _ = session.remove::<String>("user_id").await;
                    tracing::warn!("Inactive user {} attempted admin access (status={})", user_id, user.status);
                    return StatusCode::FORBIDDEN.into_response();
                }

                // RBAC: Check permissions (fail-closed for unmapped routes)
                if !is_self_service_staff_route(&method, &path) {
                    match get_required_permission(&method, &path) {
                        Some((object_type, action_type)) => {
                            if !state.permission_service.has_permission(&user_id, object_type, action_type).await {
                                tracing::warn!("Permission Denied for user {} on {}:{}", user_id, object_type, action_type);
                                return StatusCode::FORBIDDEN.into_response();
                            }
                        }
                        None => {
                            tracing::warn!("RBAC fail-closed: unmapped route {} {}", method, path);
                            return StatusCode::FORBIDDEN.into_response();
                        }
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
                            Ok(token_data) => {
                                // Enforce max 5-minute Admin API JWT lifetime (exp - iat <= 300s)
                                // and reject unexpected aud values if present
                                let claims = &token_data.claims;
                                if claims.exp.saturating_sub(claims.iat) > 300 {
                                    tracing::warn!("Rejected Admin API JWT with excessive lifetime");
                                    return StatusCode::UNAUTHORIZED.into_response();
                                }
                                if let Some(ref aud) = claims.aud {
                                    if aud != "/admin/" && aud != "/v3/admin/" && aud != "/v4/admin/" && aud != "/v5/admin/" {
                                        tracing::warn!("Rejected Admin API JWT with unexpected aud '{}'", aud);
                                        return StatusCode::UNAUTHORIZED.into_response();
                                    }
                                }
                                if !is_request_allowed_for_integration(&method, &path) {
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


fn is_self_service_staff_route(method: &Method, raw_path: &str) -> bool {
    let path = raw_path.trim_end_matches('/');
    // Routes accessible to any active authenticated staff member (dashboard, own account, own session)
    matches!(
        (method, path),
        (&Method::GET, "/ghost")
            | (&Method::GET, "/ghost/dashboard")
            | (&Method::GET, "/ghost/site")
            | (&Method::GET, "/ghost/account")
            | (&Method::GET, "/ghost/api/admin/site")
            | (&Method::GET, "/ghost/api/admin/session")
            | (&Method::DELETE, "/ghost/api/admin/session")
            | (&Method::GET, "/ghost/api/admin/users/me")
            | (&Method::PUT, "/ghost/api/admin/users/password")
    )
}

fn get_required_permission(method: &Method, path: &str) -> Option<(&'static str, &'static str)> {
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    // 1. Admin JSON API routes: /ghost/api/admin/<entity>/...
    if let Some(admin_idx) = segments.iter().position(|&s| s == "admin") {
        let entity = segments.get(admin_idx + 1)?;

        let object_type = match *entity {
            "db" => "db",
            "site" | "config" => "setting",
            "explore" => "explore",
            "posts" | "pages" | "images" | "files" | "media" | "oembed" | "snippets" => "post",
            "tags" => "tag",
            "users" => "user",
            "offers" => "offer",
            "tiers" => "product",
            "members" => "member",
            "newsletters" => "newsletter",
            "settings" | "custom_theme_settings" | "plugins" | "authentication"
            | "fulfillment" | "cartanzasettings" | "cartanzafulfillment"
            | "cartanzaservices" | "cartanzaorders" | "cartanzacustomers"
            | "cartanzaproducts" | "cartanzacollections" | "cartanzadiscounts"
            | "cartanzaaffiliates" | "cartanzaaffiliatepayouts" | "cartanzaforms"
            | "types" | "vendors" | "stats" | "currencies" => "setting",
            "themes" => "theme",
            "roles" => "role",
            "invites" => "invite",
            "webhooks" => "webhook",
            "integrations" => "integration",
            "api_keys" | "keys" => "api_key",
            "actions" => "action",
            "labels" => "label",
            _ => return None,
        };

        let action_type = match *method {
            Method::GET => {
                if segments.len() > admin_idx + 2 {
                    let sub_segment = segments[admin_idx + 2];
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

        // For settings-mapped administrative endpoints, Ghost's permission table uses
        // `setting:browse` / `setting:read` / `setting:edit` (not `setting:add` / `setting:destroy`).
        let action_type = if object_type == "setting" && matches!(action_type, "add" | "destroy") {
            "edit"
        } else {
            action_type
        };

        return Some((object_type, action_type));
    }

    // 2. Admin UI routes: /ghost/<section>/...
    if segments.first().copied() == Some("ghost") {
        let section = *segments.get(1)?;
        let object_type = match section {
            "posts" | "post" | "pages" | "page" => "post",
            "tags" | "tag" => "tag",
            "members" => "member",
            "newsletters" => "newsletter",
            "settings" | "forms" | "commerce" | "plugins" => "setting",
            _ => return None,
        };

        let action_type = match *method {
            Method::GET => "browse",
            Method::POST | Method::PUT | Method::PATCH => "edit",
            Method::DELETE => {
                if object_type == "setting" { "edit" } else { "destroy" }
            }
            _ => return None,
        };

        return Some((object_type, action_type));
    }

    None
}

fn is_request_allowed_for_integration(method: &Method, path: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_self_service_staff_routes() {
        assert!(is_self_service_staff_route(&Method::GET, "/ghost"));
        assert!(is_self_service_staff_route(&Method::GET, "/ghost/"));
        assert!(is_self_service_staff_route(&Method::GET, "/ghost/dashboard"));
        assert!(is_self_service_staff_route(&Method::GET, "/ghost/site"));
        assert!(is_self_service_staff_route(&Method::GET, "/ghost/account"));
        assert!(is_self_service_staff_route(&Method::GET, "/ghost/api/admin/users/me/"));
        assert!(is_self_service_staff_route(&Method::PUT, "/ghost/api/admin/users/password"));
        assert!(!is_self_service_staff_route(&Method::GET, "/ghost/settings"));
    }

    #[test]
    fn test_rbac_route_mapping() {
        assert_eq!(
            get_required_permission(&Method::GET, "/ghost/posts"),
            Some(("post", "browse"))
        );
        assert_eq!(
            get_required_permission(&Method::POST, "/ghost/commerce/products/new"),
            Some(("setting", "edit"))
        );
        assert_eq!(
            get_required_permission(&Method::GET, "/ghost/api/admin/stats/member_count"),
            Some(("setting", "read"))
        );
        assert_eq!(
            get_required_permission(&Method::GET, "/ghost/api/admin/currencies"),
            Some(("setting", "browse"))
        );
        assert_eq!(
            get_required_permission(&Method::POST, "/ghost/api/admin/posts"),
            Some(("post", "add"))
        );
        assert_eq!(
            get_required_permission(&Method::GET, "/ghost/unknown_route"),
            None
        );
    }
}

