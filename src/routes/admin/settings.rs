//! Admin settings route - Site settings pages.
//! 
//! Handles admin settings pages for site configuration.

use crate::models::*;
use crate::render_template;
use axum::{
    extract::{State, Extension},
    http::HeaderMap,
    response::{Html, IntoResponse},
};
use crate::api::admin::middleware::AdminAuthContext;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Serialize)]
struct SimpleItem {
    id: String,
    name: String,
    slug: String,
}

pub async fn general_settings(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user = match auth {
        AdminAuthContext::User { user, .. } => Some(user),
        _ => None,
    };
    let settings = sqlx::query_as!(
        Setting,
        r#"SELECT id as "id!", `group` as "group!", `key` as "key!", value, type as "type!", flags FROM settings WHERE `group` IN ('site', 'openai', 'members', 'portal', 'email', 'codeinjection', 'printify', 'printful', 'editor')"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let donation_settings = sqlx::query_as!(
        Setting,
        r#"SELECT id as "id!", `group` as "group!", `key` as "key!", value, type as "type!", flags FROM settings WHERE `group` = 'donations'"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let donations_amount = donation_settings.iter()
        .find(|s| s.key == "donations_suggested_amount")
        .and_then(|s| s.value.as_ref())
        .cloned()
        .unwrap_or_else(|| "500".to_string());
    let donations_currency = donation_settings.iter()
        .find(|s| s.key == "donations_currency")
        .and_then(|s| s.value.as_ref())
        .cloned()
        .unwrap_or_else(|| "USD".to_string());

    let labels = sqlx::query_as!(
        SimpleItem,
        "SELECT id, name, slug FROM labels"
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let products = sqlx::query_as!(
        SimpleItem,
        "SELECT id, name, slug FROM products"
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let all_users = sqlx::query!(
        r#"
        SELECT u.id, u.name, u.slug, u.email, u.profile_image, r.name as role_name
        FROM users u
        LEFT JOIN roles_users ru ON u.id = ru.user_id
        LEFT JOIN roles r ON ru.role_id = r.id
        ORDER BY u.name ASC
        "#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let all_users_count = all_users.len();

    // Separate owner from other users
    let mut owner_user = None;
    let mut staff_users = Vec::new();
    // Simplified logic: first user with role 'Owner' is owner, others are staff
    // In Ghost, there is only one Owner.
    for u in all_users {
        if u.role_name.as_deref() == Some("Owner") {
            owner_user = Some(u);
        } else {
            staff_users.push(u);
        }
    }

    let invites = sqlx::query!(
        r#"
        SELECT i.id, i.email, i.status, r.name as role_name
        FROM invites i
        LEFT JOIN roles r ON i.role_id = r.id
        ORDER BY i.created_at DESC
        "#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let roles = sqlx::query!(
        r#"SELECT id, name, description FROM roles WHERE name IN ('Administrator', 'Editor', 'Author', 'Contributor') ORDER BY name ASC"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut admins = Vec::new();
    let mut editors = Vec::new();
    let mut authors = Vec::new();
    let mut contributors = Vec::new();

    for u in staff_users {
        match u.role_name.as_deref() {
             Some("Administrator") => admins.push(u),
             Some("Editor") => editors.push(u),
             Some("Author") => authors.push(u),
             Some("Contributor") => contributors.push(u),
             _ => {} 
        }
    }

    let admins_json: Vec<_> = admins.iter().map(|u| json!({
        "id": u.id,
        "name": u.name,
        "slug": u.slug,
        "email": u.email,
        "profile_image": u.profile_image,
        "role_name": u.role_name
    })).collect();

    let editors_json: Vec<_> = editors.iter().map(|u| json!({
        "id": u.id,
        "name": u.name,
        "slug": u.slug,
        "email": u.email,
        "profile_image": u.profile_image,
        "role_name": u.role_name
    })).collect();

    let authors_json: Vec<_> = authors.iter().map(|u| json!({
        "id": u.id,
        "name": u.name,
        "slug": u.slug,
        "email": u.email,
        "profile_image": u.profile_image,
        "role_name": u.role_name
    })).collect();

    let contributors_json: Vec<_> = contributors.iter().map(|u| json!({
        "id": u.id,
        "name": u.name,
        "slug": u.slug,
        "email": u.email,
        "profile_image": u.profile_image,
        "role_name": u.role_name
    })).collect();

    let owner_json = owner_user.map(|u| json!({
        "id": u.id,
        "name": u.name,
        "slug": u.slug,
        "email": u.email,
        "profile_image": u.profile_image,
        "role_name": u.role_name
    }));

    let invites_json: Vec<_> = invites.iter().map(|i| json!({
        "id": i.id,
        "email": i.email,
        "status": i.status,
        "role_name": i.role_name
    })).collect();

    let roles_list_json: Vec<_> = roles.iter().map(|r| json!({
        "id": r.id,
        "name": r.name,
        "description": r.description
    })).collect();

    let navigation = settings.iter()
        .find(|s| s.key == "navigation")
        .and_then(|s| s.value.as_ref())
        .cloned()
        .unwrap_or_else(|| "[]".to_string());

    let secondary_navigation = settings.iter()
        .find(|s| s.key == "secondary_navigation")
        .and_then(|s| s.value.as_ref())
        .cloned()
        .unwrap_or_else(|| "[]".to_string());

    let staff_limit = std::env::var("HOST_SETTINGS_LIMIT_STAFF")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);

    let data = json!({
        "site_settings": settings,
        "labels": labels,
        "products": products,
        "labels_json": serde_json::to_string(&labels).unwrap_or_else(|_| "[]".to_string()),
        "products_json": serde_json::to_string(&products).unwrap_or_else(|_| "[]".to_string()),
        "navigation_json": navigation,
        "secondary_navigation_json": secondary_navigation,
        "donations_amount": donations_amount,
        "donations_currency": donations_currency,
        "owner_user": owner_json,
        "admins": admins_json,
        "editors": editors_json,
        "authors": authors_json,
        "contributors": contributors_json,
        "invites": invites_json,
        "invites_count": invites.len(),
        "roles": roles_list_json,
        "roles_json": serde_json::to_string(&roles_list_json).unwrap_or_else(|_| "[]".to_string()),
        "staff_limit": staff_limit,
        "staff_is_limited": staff_limit > 0 && (all_users_count + invites.len()) >= staff_limit as usize,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/settings/general"
    } else {
        "admin/templates/settings/general_layout"
    };

    let rendered = render_template(&state, template, data, user, None, None).await;
    Html(rendered)
}


pub async fn update_settings(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    axum::extract::Form(form): axum::extract::Form<HashMap<String, String>>,
) -> impl IntoResponse {
    for (key, value) in form {
        let _ = sqlx::query!(
            "UPDATE settings SET value = ? WHERE `key` = ?",
            value, key
        )
        .execute(&state.db)
        .await;
    }
    
    // Reload settings cache
    let _ = state.settings.load_settings().await;

    let mut h = HeaderMap::new();
    h.insert("hx-request", "true".parse().unwrap());
    let mut response = general_settings(State(state), Extension(auth), h).await.into_response();
    response.headers_mut().insert("HX-Trigger", "settingsUpdated".parse().unwrap());
    response
}

pub async fn portal_settings(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user = match auth {
        AdminAuthContext::User { user, .. } => Some(user),
        _ => None,
    };
    let settings = sqlx::query_as!(
        Setting,
        r#"SELECT id as "id!", `group` as "group!", `key` as "key!", value, type as "type!", flags FROM settings"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let mut tiers = sqlx::query_as::<_, Tier>("SELECT id, name, slug, active, welcome_page_url, visibility, trial_days, description, type, currency, monthly_price, yearly_price, created_at, updated_at, monthly_price_id, yearly_price_id, NULL as expiry_at FROM products")
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

    for tier in &mut tiers {
        let benefits_result = sqlx::query_scalar::<_, String>(
            "SELECT b.name FROM benefits b INNER JOIN products_benefits pb ON b.id = pb.benefit_id WHERE pb.product_id = ? ORDER BY pb.sort_order ASC"
        )
        .bind(&tier.id)
        .fetch_all(&state.db)
        .await;

        if let Ok(b) = benefits_result {
            if !b.is_empty() {
                tier.benefits = Some(b);
            }
        }
    }

    let data = json!({
        "settings": settings,
        "tiers": tiers,
        "tiers_json": serde_json::to_string(&tiers).unwrap_or_else(|_| "[]".to_string()),
        "is_editor": true,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/settings/portal"
    } else {
        "admin/templates/settings/portal_layout"
    };

    let rendered = render_template(&state, template, data, user, None, None).await;
    Html(rendered)
}

pub async fn theme_settings(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AdminAuthContext>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user = match auth {
        AdminAuthContext::User { user, .. } => Some(user),
        _ => None,
    };
    let active_theme = state.settings.get_string("active_theme").await.unwrap_or(None).unwrap_or_else(|| "source".to_string());
    
    let loader = crate::services::themes::ThemeLoader::new();
    let themes_result: anyhow::Result<Vec<crate::services::themes::loader::ThemeInfo>> = loader.list_themes(&active_theme).await;
    let themes = match themes_result {
        Ok(t) => t,
        Err(_) => vec![],
    };
    
    let custom_settings = state.custom_settings.read().await.clone();
    let all_settings = state.settings.get_all_typed().await;

    // Fetch published pages for homepage selector
    let pages = sqlx::query!(
        r#"SELECT id, title, slug FROM posts WHERE type = 'page' AND status = 'published' ORDER BY title ASC"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let pages_json: Vec<_> = pages.iter().map(|p| json!({
        "id": p.id,
        "title": p.title,
        "slug": p.slug
    })).collect();

    // Current homepage settings
    let homepage_type = state.settings.get_string("homepage_type").await.unwrap_or(None).unwrap_or_else(|| "posts".to_string());
    let homepage_page_slug = state.settings.get_string("homepage_page_slug").await.unwrap_or(None).unwrap_or_default();
    
    let data = json!({
        "active_theme": active_theme,
        "themes": themes,
        "custom_settings": custom_settings,
        "all_settings": all_settings,
        "is_editor": true,
        "pages": pages_json,
        "homepage_type": homepage_type,
        "homepage_page_slug": homepage_page_slug,
    });
    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/settings/theme"
    } else {
        "admin/templates/settings/theme_layout"
    };

    let rendered = render_template(&state, template, data, user, None, None).await;
    Html(rendered)
}
