#![recursion_limit = "256"]
#[cfg(target_os = "linux")]
use tikv_jemallocator::Jemalloc;

#[cfg(target_os = "linux")]
#[global_allocator]
static GLOBAL: Jemalloc = Jemalloc;

#[cfg(target_os = "linux")]
extern crate tikv_jemalloc_ctl;

use axum::{
    body::Body,
    extract::{Extension, Path, State},
    http::{header, StatusCode, Request},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    middleware::{self, Next},
    Router,
};
use handlebars::Handlebars;
use std::sync::OnceLock;
use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions};
use std::env;
use std::time::Duration;
use std::sync::Arc;
use tower_http::services::ServeDir;
use tower_http::compression::CompressionLayer;
use tower_sessions::{Expiry, SessionManagerLayer};
use tower_sessions::cookie::{Key, SameSite};
use tower_sessions_sqlx_store_chrono::MySqlStore;
use rand::RngCore;
use tower_http::cors::{CorsLayer, Any};
use axum::extract::DefaultBodyLimit;

mod config_loader;
mod helpers;
mod models;
mod routes;
use routes::admin;
mod api;
mod plugins;
mod services;
mod validation;

tokio::task_local! {
    pub static CSRF_TOKEN: String;
}

static DB_POOL: OnceLock<MySqlPool> = OnceLock::new();

pub fn set_db_pool(pool: MySqlPool) {
    DB_POOL.set(pool).ok();
}

pub fn get_db_pool() -> Option<&'static MySqlPool> {
    DB_POOL.get()
}

pub use models::AppState; // Re-export for convenience or use crate::models::AppState

 pub fn register_helpers(hbs: &mut Handlebars<'static>) {
     hbs.register_helper("match", Box::new(helpers::match_helper));
     hbs.register_helper("foreach", Box::new(helpers::foreach_helper));
     hbs.register_helper("excerpt", Box::new(helpers::excerpt_helper));
     hbs.register_helper("img_url", Box::new(helpers::img_url_helper));
     hbs.register_helper("asset", Box::new(helpers::asset_helper));
     hbs.register_helper("navigation", Box::new(helpers::navigation_helper));
     hbs.register_helper("admin_navigation", Box::new(helpers::admin_navigation_helper));
     hbs.register_helper("is", Box::new(helpers::is_helper));
     hbs.register_helper("meta_title", Box::new(helpers::meta_title_helper));
     hbs.register_helper("body_class", Box::new(helpers::body_class_helper));
     hbs.register_helper("comments", Box::new(helpers::comments_helper));
     hbs.register_helper("content", Box::new(helpers::content_helper));
     hbs.register_helper("date", Box::new(helpers::date_helper));
     hbs.register_helper("ghost_head", Box::new(helpers::ghost_head_helper));
     hbs.register_helper("ghost_foot", Box::new(helpers::ghost_foot_helper));
     hbs.register_helper("link_class", Box::new(helpers::link_class_helper));
     hbs.register_helper("post_class", Box::new(helpers::post_class_helper));
     hbs.register_helper("reading_time", Box::new(helpers::reading_time_helper));
     hbs.register_helper("comment_count", Box::new(helpers::comment_count_helper));
     hbs.register_helper("url", Box::new(helpers::url_helper));
     hbs.register_helper("concat", Box::new(helpers::concat_helper));
     hbs.register_helper("link", Box::new(helpers::link_helper));
     hbs.register_helper("encode", Box::new(helpers::encode::encode_helper));
     hbs.register_helper("formatPrice", Box::new(helpers::format_price_helper));
     hbs.register_helper("eq", Box::new(helpers::eq_helper));
     hbs.register_helper("ne", Box::new(helpers::ne_helper));
     hbs.register_helper("gt", Box::new(helpers::gt_helper));
     hbs.register_helper("lt", Box::new(helpers::lt_helper));
     hbs.register_helper("length", Box::new(helpers::length_helper));
     hbs.register_helper("or", Box::new(helpers::or_helper));
     hbs.register_helper("and", Box::new(helpers::and_helper));
     hbs.register_helper("block", Box::new(helpers::block_helper));
     hbs.register_helper("contentFor", Box::new(helpers::content_for_helper));
     hbs.register_helper("not", Box::new(helpers::not_helper));
     hbs.register_helper("product_types_by_id", Box::new(helpers::product_types_by_id_helper));
     hbs.register_helper("product_vendors_by_id", Box::new(helpers::product_vendors_by_id_helper));
     hbs.register_helper("includes", Box::new(helpers::includes_helper));
     hbs.register_helper("starts_with", Box::new(helpers::starts_with_helper));
     hbs.register_helper("product_image_url", Box::new(helpers::product_image_url_helper));
     hbs.register_helper("setting", Box::new(helpers::setting_helper));
     hbs.register_helper("json", Box::new(helpers::to_json_helper));
     hbs.register_helper("limit", Box::new(helpers::limit::LimitHelper));
     hbs.register_helper("get", Box::new(helpers::get_helper));
     hbs.register_helper("page_url", Box::new(helpers::page_url_helper));
     hbs.register_helper("pagination", Box::new(helpers::pagination_helper));
     hbs.register_helper("t", Box::new(helpers::t_helper));
     hbs.register_helper("truncate", Box::new(helpers::truncate_helper));
  }

/// Recursively registers all `.hbs` files under `root` with a given prefix.
/// e.g. root="./content/emails", prefix="emails" → registers "emails/invite-user", "emails/order_new", etc.
fn register_dir_with_prefix(
    hbs: &mut Handlebars<'static>,
    root: &std::path::Path,
    current: &std::path::Path,
    prefix: &str,
) {
    if let Ok(entries) = std::fs::read_dir(current) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Skip node_modules
                if path.file_name().map_or(false, |s| s == "node_modules") {
                    continue;
                }
                register_dir_with_prefix(hbs, root, &path, prefix);
            } else if path.is_file() && path.extension().map_or(false, |s| s == "hbs") {
                if let Ok(rel_path) = path.strip_prefix(root) {
                    if let Some(name_str) = rel_path.with_extension("").to_str() {
                        let normalized = name_str.replace('\\', "/");
                        let name = format!("{}/{}", prefix, normalized);
                        if let Err(e) = hbs.register_template_file(&name, &path) {
                            eprintln!("Failed to register {} template {}: {}", prefix, name, e);
                        }
                    }
                }
            }
        }
    }
}

pub fn register_system_templates(hbs: &mut Handlebars<'static>) {
    // Register shared email templates (theme-independent) with "emails/" prefix
    let email_root = std::path::Path::new("./content/emails");
    if email_root.exists() {
        register_dir_with_prefix(hbs, email_root, email_root, "emails");
    }

    // Register internal helper templates (no prefix)
    let helper_tpl_root = std::path::Path::new("./src/helpers/tpl");
    if helper_tpl_root.exists() {
        register_dir_without_prefix(hbs, helper_tpl_root, helper_tpl_root);
    }
}

/// Build the admin Handlebars registry lazily on first `/ghost` or admin email render.
/// Keeps ~1.24 MB of admin `.hbs` ASTs (~6-12 MB RSS) out of RAM for storefront-only containers.
pub fn build_admin_handlebars() -> Handlebars<'static> {
    let mut hbs = Handlebars::new();
    register_helpers(&mut hbs);

    let admin_root = std::path::Path::new("./admin");
    if admin_root.exists() {
        register_dir_with_prefix(&mut hbs, admin_root, admin_root, "admin");
    }

    let helper_tpl_root = std::path::Path::new("./src/helpers/tpl");
    if helper_tpl_root.exists() {
        register_dir_without_prefix(&mut hbs, helper_tpl_root, helper_tpl_root);
    }

    hbs
}

fn register_dir_without_prefix(
    hbs: &mut Handlebars<'static>,
    root: &std::path::Path,
    current: &std::path::Path,
) {
    if let Ok(entries) = std::fs::read_dir(current) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                register_dir_without_prefix(hbs, root, &path);
            } else if path.is_file() && path.extension().map_or(false, |s| s == "hbs") {
                if let Ok(rel_path) = path.strip_prefix(root) {
                    if let Some(name_str) = rel_path.with_extension("").to_str() {
                        let name = name_str.replace('\\', "/");
                        if let Err(e) = hbs.register_template_file(&name, &path) {
                            eprintln!("Failed to register helper template {}: {}", name, e);
                        }
                    }
                }
            }
        }
    }
}

pub fn register_theme_templates(hbs: &mut Handlebars<'static>, active_theme: &str) {
    let theme_path_str = format!("./content/themes/{}", active_theme);
    let theme_path = std::path::Path::new(&theme_path_str);
    
    // Instead of hbs.register_templates_directory, we do a manual walk to exclude node_modules
    if theme_path.exists() {
        register_theme_dir_recursive(hbs, theme_path, theme_path);
    }
}

fn register_theme_dir_recursive(
    hbs: &mut Handlebars<'static>,
    root: &std::path::Path,
    current: &std::path::Path,
) {
    if let Ok(entries) = std::fs::read_dir(current) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Skip node_modules
                if path.file_name().map_or(false, |s| s == "node_modules") {
                    continue;
                }
                register_theme_dir_recursive(hbs, root, &path);
            } else if path.is_file() && path.extension().map_or(false, |s| s == "hbs") {
                if let Ok(rel_path) = path.strip_prefix(root) {
                    if let Some(name_str) = rel_path.with_extension("").to_str() {
                        let name = name_str.replace('\\', "/");
                        if let Err(e) = hbs.register_template_file(&name, &path) {
                            eprintln!("Failed to register theme template {}: {}", name, e);
                        }
                    }
                }
            }
        }
    }
}

pub fn register_all_templates(hbs: &mut Handlebars<'static>, active_theme: &str) {
    let start = std::time::Instant::now();
    register_helpers(hbs);

    let system_start = std::time::Instant::now();
    register_system_templates(hbs);
    let system_time = system_start.elapsed();

    let theme_start = std::time::Instant::now();
    register_theme_templates(hbs, active_theme);
    let theme_time = theme_start.elapsed();

    let total_time = start.elapsed();
    if total_time.as_millis() > 10 {
        println!("PERF [register_all_templates]: total={:?}, system={:?}, theme={:?}", total_time, system_time, theme_time);
    }
}

pub fn calculate_custom_settings(
    config: &serde_json::Value,
    all_typed_settings: &serde_json::Value,
) -> serde_json::Value {
    let mut custom_values = serde_json::Map::new();

    if let Some(config_custom) = config.get("custom").and_then(|c| c.as_object()) {
        if let Some(all_settings_obj) = all_typed_settings.as_object() {
            for (k, v) in config_custom {
                let db_val = all_settings_obj.get(k);

                // Use default if DB value is missing or is an empty string (when a default exists)
                let is_empty_string = db_val.and_then(|val| val.as_str()).map(|s| s.is_empty()).unwrap_or(false);
                let is_null = db_val.map(|val| val.is_null()).unwrap_or(false);

                if db_val.is_none() || is_empty_string || is_null {
                    if let Some(default_val) = v.get("default") {
                        custom_values.insert(k.clone(), default_val.clone());
                    } else if let Some(val) = db_val {
                        custom_values.insert(k.clone(), val.clone());
                    }
                } else if let Some(val) = db_val {
                    custom_values.insert(k.clone(), val.clone());
                }
            }
        }
    }
    serde_json::Value::Object(custom_values)
}

fn is_valid_locale_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 12
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn load_single_locale_sync(theme_name: &str, lang: &str) -> Option<serde_json::Value> {
    if !is_valid_locale_code(lang) {
        return None;
    }
    let path = format!("./content/themes/{}/locales/{}.json", theme_name, lang);
    let content = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&content).ok()
}

/// Load only the site's configured locale (plus `"en"` fallback) at startup.
/// Other locale files are loaded on demand to save memory across hundreds of containers.
pub fn load_initial_locales(
    theme_name: &str,
    site_lang: Option<&str>,
) -> std::collections::HashMap<String, serde_json::Value> {
    let mut locales = std::collections::HashMap::new();
    if let Some(en) = load_single_locale_sync(theme_name, "en") {
        locales.insert("en".to_string(), en);
    }
    if let Some(lang) = site_lang {
        let trimmed = lang.trim();
        if !trimmed.is_empty() && trimmed != "en" {
            if let Some(json) = load_single_locale_sync(theme_name, trimmed) {
                locales.insert(trimmed.to_string(), json);
            } else if trimmed.len() >= 2 {
                let prefix = &trimmed[..2];
                if prefix != "en" {
                    if let Some(json) = load_single_locale_sync(theme_name, prefix) {
                        locales.insert(prefix.to_string(), json);
                    }
                }
            }
        }
    }
    locales
}

async fn resolve_locale_dict(state: &AppState, locale: Option<&str>) -> serde_json::Value {
    // Parse first language tag from Accept-Language (e.g. "fr-FR,fr;q=0.9,en;q=0.8" -> "fr-FR" / "fr")
    let primary_tag = locale
        .and_then(|l| l.split([',', ';']).next())
        .map(|s| s.trim())
        .filter(|s| is_valid_locale_code(s));

    if let Some(tag) = primary_tag {
        let short = if tag.len() >= 2 { &tag[..2] } else { tag };
        {
            let locales_lock = state.locales.read().await;
            if let Some(dict) = locales_lock.get(tag) {
                return dict.clone();
            }
            if let Some(dict) = locales_lock.get(short) {
                return dict.clone();
            }
        }

        // Lazy-load locale file on demand if it exists on disk (bounded by real files in theme)
        let active_theme = state
            .settings
            .get_string("active_theme")
            .await
            .unwrap_or(None)
            .unwrap_or_else(|| "source".to_string());

        for candidate in [tag, short] {
            if candidate == "en" || !is_valid_locale_code(candidate) {
                continue;
            }
            let path = format!("./content/themes/{}/locales/{}.json", active_theme, candidate);
            if let Ok(content) = tokio::fs::read_to_string(&path).await {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                    let mut locales_lock = state.locales.write().await;
                    locales_lock.insert(candidate.to_string(), json.clone());
                    return json;
                }
            }
        }
    }

    let locales_lock = state.locales.read().await;
    locales_lock
        .get("en")
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

pub async fn render_template<T: serde::Serialize>(
    state: &AppState,
    template_name: &str,
    data: T,
    user: Option<models::User>,
    member: Option<models::Member>,
    preview: Option<crate::models::PreviewData>,
) -> String {
    render_template_with_locale(state, template_name, data, user, member, preview, None).await
}

static CURRENCIES_CACHE: tokio::sync::OnceCell<Vec<models::Currency>> =
    tokio::sync::OnceCell::const_new();
static BLOCK_PLACEHOLDER_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"<!-- __BLOCK_\w+__ -->").unwrap());
static IS_HTTPS_SITE: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    std::env::var("GHOST_URL")
        .map(|u| u.starts_with("https://"))
        .unwrap_or(false)
});

pub async fn render_template_with_locale<T: serde::Serialize>(
    state: &AppState,
    template_name: &str,
    data: T,
    user: Option<models::User>,
    member: Option<models::Member>,
    preview: Option<crate::models::PreviewData>,
    locale: Option<String>,
) -> String {
    let start = std::time::Instant::now();
    let is_admin_tpl = template_name.starts_with("admin/");
    let is_internal_template = is_admin_tpl || template_name.starts_with("emails/");

    if let Some(ref p) = preview {
        tracing::debug!("Preview data: {:?}", p);
    }

    // Single lock read for pre-computed, pre-sanitized site/settings/commerce bundle
    let (mut site, settings, commerce) = state.settings.get_render_bundle(is_internal_template).await;

    // Plugin data for admin sidebar (skip entirely on frontend/email templates)
    let sidebar_data: Vec<serde_json::Value> = if is_admin_tpl {
        let sidebar_plugins = state.plugin_manager.plugins_with_hook("sidebar_item").await;
        sidebar_plugins
            .into_iter()
            .map(|lp| {
                serde_json::json!({
                    "name": lp.manifest.plugin.name,
                    "version": lp.manifest.plugin.version,
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    // Cached static currency list (only used in admin templates)
    let all_currencies = if is_admin_tpl {
        CURRENCIES_CACHE
            .get_or_init(|| async {
                sqlx::query_as!(
                    crate::models::Currency,
                    r#"SELECT id as "id!", name, symbol, iso_code as "iso_code!" FROM cartanza_currencies ORDER BY name ASC"#
                )
                .fetch_all(&state.db)
                .await
                .unwrap_or_default()
            })
            .await
            .clone()
    } else {
        Vec::new()
    };

    let setup_time = start.elapsed();

    // Apply preview overrides only when previewing
    if let Some(ref p) = preview {
        if let serde_json::Value::Object(ref mut map) = site {
            map.insert("_preview".to_string(), serde_json::Value::Bool(true));
            if let Some(ref c) = p.accent_color {
                map.insert("accent_color".to_string(), serde_json::Value::String(c.clone()));
            }
            if let Some(ref d) = p.description {
                map.insert("description".to_string(), serde_json::Value::String(d.clone()));
            }
            if let Some(ref title) = p.title {
                map.insert("title".to_string(), serde_json::Value::String(title.clone()));
            }
            if let Some(ref icon) = p.icon {
                map.insert("icon".to_string(), serde_json::Value::String(icon.clone()));
            }
            if let Some(ref logo) = p.logo {
                map.insert("logo".to_string(), serde_json::Value::String(logo.clone()));
            }
            if let Some(ref cover) = p.cover_image {
                map.insert("cover_image".to_string(), serde_json::Value::String(cover.clone()));
            }
            if let Some(ref ann) = p.announcement_content {
                map.insert("announcement_content".to_string(), serde_json::Value::String(ann.clone()));
            }
            if let Some(ref ann_bg) = p.announcement_background {
                map.insert("announcement_background".to_string(), serde_json::Value::String(ann_bg.clone()));
            }
            if let Some(ref ann_vis) = p.announcement_visibility {
                map.insert(
                    "announcement_visibility".to_string(),
                    serde_json::from_str::<serde_json::Value>(ann_vis)
                        .unwrap_or(serde_json::Value::String(ann_vis.to_owned())),
                );
            }
            tracing::debug!("Site after preview overrides: {:?}", map);
        }
    }

    let current_locales = resolve_locale_dict(state, locale.as_deref()).await;

    let mut full_data = serde_json::to_value(data).unwrap_or(serde_json::Value::Null);
    if let serde_json::Value::Object(ref mut map) = full_data {
        map.insert("site".to_string(), site.clone());
        map.insert("@site".to_string(), site.clone());
        map.insert("@blog".to_string(), site);
        map.insert("settings".to_string(), settings);
        map.insert("commerce".to_string(), commerce);
        if is_admin_tpl {
            map.insert("currencies".to_string(), serde_json::json!(all_currencies));
            map.insert("sidebar_plugins".to_string(), serde_json::Value::Array(sidebar_data));
        }
        map.insert("__locales".to_string(), current_locales);

        if let Ok(token) = crate::CSRF_TOKEN.try_with(|t| t.clone()) {
            map.insert("csrf_token".to_string(), serde_json::Value::String(token));
        }

        if let Some(m) = member {
            let m_val = if let Some(existing) = map.get("member") {
                existing.clone()
            } else {
                serde_json::json!(m)
            };
            
            if !map.contains_key("member") {
                map.insert("member".to_string(), m_val.clone());
            }
            map.insert("@member".to_string(), m_val);
        }

        if let Some(u) = user {
            map.insert("session_user".to_string(), serde_json::json!(u));
        }

        let mut custom = state.custom_settings.read().await.clone();

        // Apply preview overrides to custom settings
        if let Some(ref p) = preview {
            if let Some(ref custom_preview) = p.custom {
                if let (serde_json::Value::Object(ref mut dest), serde_json::Value::Object(ref src)) = (&mut custom, custom_preview) {
                    for (k, v) in src {
                        let converted = match v {
                            serde_json::Value::String(s) if s == "true" => serde_json::Value::Bool(true),
                            serde_json::Value::String(s) if s == "false" => serde_json::Value::Bool(false),
                            _ => v.clone(),
                        };
                        dest.insert(k.clone(), converted);
                    }
                }
            }
        }

        map.insert("custom".to_string(), custom);
        map.insert("config".to_string(), state.config.read().await.clone());
        map.insert("default_config".to_string(), state.default_config.clone());
    }

    let hbs_start = std::time::Instant::now();

    let mut rendered = if is_admin_tpl {
        // Lazily compile admin templates on first admin request
        {
            let needs_init = state.admin_hbs.read().await.is_none();
            if needs_init {
                let mut admin_lock = state.admin_hbs.write().await;
                if admin_lock.is_none() {
                    tracing::info!("Lazily compiling admin Handlebars templates...");
                    *admin_lock = Some(build_admin_handlebars());
                }
            }
        }
        let admin_read = state.admin_hbs.read().await;
        let hbs_ref = admin_read.as_ref().expect("admin_hbs initialized");
        crate::helpers::block_content::clear_blocks();
        match hbs_ref.render(template_name, &full_data) {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("Render error for admin template '{}': {}", template_name, e);
                if state.is_dev {
                    return format!("Render error: {}", e);
                } else {
                    return "Internal Server Error".to_string();
                }
            }
        }
    } else {
        let hbs_read = state.hbs.read().await;
        // Clear thread-local blocks AFTER the last `.await` so another task cannot interleave
        crate::helpers::block_content::clear_blocks();
        match hbs_read.render(template_name, &full_data) {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("Render error for template '{}': {}", template_name, e);
                // Fallback for page templates if not found
                if template_name.starts_with("page-") {
                    hbs_read.render("page", &full_data).unwrap_or_else(|_| {
                        hbs_read.render("index", &full_data).expect("Failed to render fallback index")
                    })
                } else if state.is_dev {
                    return format!("Render error: {}", e);
                } else {
                    return "Internal Server Error".to_string();
                }
            }
        }
    };

    // Replace block placeholders with their corresponding content
    for (name, content) in crate::helpers::block_content::get_blocks() {
        rendered = rendered.replace(&format!("<!-- __BLOCK_{}__ -->", name), &content);
    }

    // Fast path: skip regex entirely if no unmatched block placeholders remain
    if rendered.contains("<!-- __BLOCK_") {
        rendered = BLOCK_PLACEHOLDER_RE.replace_all(&rendered, "").into_owned();
    }

    crate::helpers::block_content::clear_blocks(); // Clean memory

    let hbs_time = hbs_start.elapsed();

    let total_render_time = start.elapsed();
    if total_render_time.as_millis() > 50 {
        println!(
            "PERF [render_template: {}]: total={:?}, setup={:?}, hbs={:?}",
            template_name, total_render_time, setup_time, hbs_time
        );
    }
    rendered
}

pub async fn resized_images_handler(
    Path(full_path): Path<String>,
    request: Request<Body>,
) -> Response {
    if full_path.contains("..") || full_path.contains('\0') || full_path.contains("//") {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let requested_path = format!("content/images/{}", full_path);
    
    let mut resolved_path = None;

    // 1. Try to serve the requested resized image if it exists (non-blocking async check)
    if tokio::fs::try_exists(&requested_path).await.unwrap_or(false) {
        resolved_path = Some(requested_path);
    } else {
        // 2. Fallback to original image
        let segments: Vec<&str> = full_path.split('/').collect();
        let mut i = 0;
        
        // Skip specific Ghost-prefixing segments
        while i < segments.len() {
            let s = segments[i];
            let is_size_param = s.starts_with('w') && s[1..].chars().any(|c| c.is_ascii_digit());
            if is_size_param || s == "size" {
                i += 1;
            } else if s == "format" {
                i += 2;
            } else {
                break;
            }
        }
        
        let original_subpath = segments[i..].join("/");
        
        let search_paths = [
            format!("content/images/{}", original_subpath),
            format!("content/images/icon/{}", original_subpath),
            format!("content/images/products/{}", original_subpath),
        ];
        
        for fallback_path in search_paths {
            if tokio::fs::try_exists(&fallback_path).await.unwrap_or(false) {
                resolved_path = Some(fallback_path);
                break;
            }
        }
    }

    if let Some(path) = resolved_path {
        let service = tower_http::services::ServeFile::new(&path);
        match tower::ServiceExt::oneshot(service, request).await {
            Ok(res) => res.into_response(),
            Err(err) => {
                eprintln!("Failed to serve image asset: {}", err);
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

pub async fn theme_assets_handler(
    State(state): State<Arc<AppState>>,
    Path(path): Path<String>,
    request: Request<Body>,
) -> Response {
    if path.contains("..") || path.contains('\0') || path.contains("//") {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let active_theme = state
        .settings
        .get_string("active_theme")
        .await
        .unwrap_or(None)
        .unwrap_or_else(|| "source".to_string());
    
    let mut asset_path = format!("content/themes/{}/assets/{}", active_theme, path);
    
    // Remove query params if present in path
    if let Some(pos) = asset_path.find('?') {
        asset_path.truncate(pos);
    }

    let service = tower_http::services::ServeFile::new(&asset_path);
    match tower::ServiceExt::oneshot(service, request).await {
        Ok(res) => {
            if res.status() == StatusCode::NOT_FOUND {
                tracing::warn!("Theme asset not found: {}", asset_path);
            }
            res.into_response()
        },
        Err(err) => {
            tracing::error!("Failed to serve theme asset {}: {}", asset_path, err);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn load_custom_theme_settings_map(db: &sqlx::MySqlPool, theme_name: &str) -> serde_json::Value {
    let rows = sqlx::query!(
        "SELECT `key`, value, `type` FROM custom_theme_settings WHERE theme = ?",
        theme_name
    )
    .fetch_all(db)
    .await
    .unwrap_or_default();

    let mut db_custom_map = serde_json::Map::new();
    for row in rows {
        if let Some(val_str) = row.value {
            let json_val = match row.r#type.as_str() {
                "boolean" => {
                    let lower = val_str.to_lowercase();
                    serde_json::Value::Bool(lower == "true" || lower == "1" || lower == "yes")
                }
                "number" => {
                    if let Ok(i) = val_str.parse::<i64>() {
                        serde_json::Value::Number(i.into())
                    } else if let Ok(f) = val_str.parse::<f64>() {
                        if let Some(n) = serde_json::Number::from_f64(f) {
                            serde_json::Value::Number(n)
                        } else {
                            serde_json::Value::String(val_str)
                        }
                    } else {
                        serde_json::Value::String(val_str)
                    }
                }
                _ => serde_json::Value::String(val_str),
            };
            db_custom_map.insert(row.key, json_val);
        }
    }
    serde_json::Value::Object(db_custom_map)
}

pub async fn reload_theme_at(state: Arc<AppState>, theme_name: &str) -> Result<(), String> {
    if let Err(e) = state.settings.load_settings().await {
        return Err(format!("Failed to load settings: {}", e));
    }

    let config = config_loader::load_config(theme_name);
    let all_typed_settings = load_custom_theme_settings_map(&state.db, theme_name).await;
    let custom_settings = calculate_custom_settings(&config, &all_typed_settings);

    let mut hbs = Handlebars::new();
    register_all_templates(&mut hbs, theme_name);

    {
        let mut hbs_lock = state.hbs.write().await;
        *hbs_lock = hbs;
    }
    {
        let mut admin_hbs_lock = state.admin_hbs.write().await;
        *admin_hbs_lock = None;
    }
    {
        let mut config_lock = state.config.write().await;
        *config_lock = config;
    }
    {
        let mut custom_lock = state.custom_settings.write().await;
        *custom_lock = custom_settings;
    }
    let site_lang = state.settings.get_string("lang").await.unwrap_or(None);
    {
        let mut locales_lock = state.locales.write().await;
        *locales_lock = load_initial_locales(theme_name, site_lang.as_deref());
    }
    purge_public_html_cache().await;
    Ok(())
}

pub async fn reload_theme(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let active_theme = state
        .settings
        .get_string("active_theme")
        .await
        .unwrap_or(None)
        .unwrap_or_else(|| "source".to_string());

    match reload_theme_at(state, &active_theme).await {
        Ok(_) => (
            StatusCode::OK,
            format!("Theme reloaded successfully: {}", active_theme),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn ghost_preview_middleware(
    session: tower_sessions::Session,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let mut is_preview = false;
    if let Some(preview_header) = request.headers().get("x-ghost-preview").cloned() {
        // Only honor x-ghost-preview for authenticated admin sessions (prevents header XSS / cache poisoning)
        let is_admin = session
            .get::<String>("user_id")
            .await
            .ok()
            .flatten()
            .is_some();
        if is_admin {
            if let Ok(preview_str) = preview_header.to_str() {
                let mut data = crate::models::PreviewData::default();
                for (key, value) in url::form_urlencoded::parse(preview_str.as_bytes()) {
                    match key.as_ref() {
                        "c" => data.accent_color = Some(value.into_owned()),
                        "d" => data.description = Some(value.into_owned()),
                        "title" => data.title = Some(value.into_owned()),
                        "icon" => data.icon = Some(value.into_owned()),
                        "logo" => data.logo = Some(value.into_owned()),
                        "cover" => data.cover_image = Some(value.into_owned()),
                        "announcement" | "announcement_content" => data.announcement_content = Some(value.into_owned()),
                        "announcement_bg" | "announcement_background" => data.announcement_background = Some(value.into_owned()),
                        "announcement_vis" | "announcement_visibility" => data.announcement_visibility = Some(value.into_owned()),
                        "custom" => {
                            if let Ok(v) = serde_json::from_str(&value) {
                                data.custom = Some(v);
                            }
                        }
                        _ => {}
                    }
                }
                request.extensions_mut().insert(data);
                is_preview = true;
            }
        }
    }
    let mut response = next.run(request).await;
    if is_preview {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("no-store, private"),
        );
    }
    response
}

async fn ready_check_middleware(
    State(state): State<Arc<AppState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let path = request.uri().path();
    
    // Only block admin/plugin routes until ready
    let needs_ready = path.starts_with("/ghost/plugins/");
    
    if needs_ready && !state.ready.load(std::sync::atomic::Ordering::SeqCst) {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Server is starting up, please try again shortly",
        ).into_response();
    }
    
    next.run(request).await
}

async fn static_asset_cache_middleware(request: Request<Body>, next: Next) -> Response {
    let path_lower = request.uri().path().to_lowercase();
    let is_svg = path_lower.ends_with(".svg") || path_lower.ends_with(".svgz");
    let mut response = next.run(request).await;
    
    // Only set cache control for successful responses
    if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            header::HeaderValue::from_static("public, max-age=31536000"), // 1 year
        );
    }

    // Prevent inline script execution from uploaded SVG files served on the same origin
    if is_svg {
        response.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            header::HeaderValue::from_static("default-src 'none'; sandbox"),
        );
        response.headers_mut().insert(
            header::X_CONTENT_TYPE_OPTIONS,
            header::HeaderValue::from_static("nosniff"),
        );
    }
    
    response
}

/// Strictly byte-bounded, pre-compressed short-TTL HTML cache for anonymous public pages.
/// Runs OUTSIDE `CompressionLayer` so entries are stored already compressed (~6-7x less RAM
/// and zero compression CPU on cache hits). Set `PUBLIC_HTML_CACHE_MAX_BYTES=0` to disable
/// (e.g. when using an external CDN/reverse-proxy cache in front of hundreds of containers).
struct CachedHtmlEntry {
    inserted_at: std::time::Instant,
    body: axum::body::Bytes,
    content_encoding: Option<&'static str>,
}

struct PublicHtmlCache {
    entries: std::collections::HashMap<String, CachedHtmlEntry>,
    total_bytes: usize,
}

impl PublicHtmlCache {
    fn new() -> Self {
        Self {
            entries: std::collections::HashMap::new(),
            total_bytes: 0,
        }
    }

    fn sweep_expired(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let mut new_total = 0usize;
        self.entries.retain(|_, e| {
            if e.inserted_at.elapsed() < PUBLIC_HTML_CACHE_TTL {
                new_total += e.body.len();
                true
            } else {
                false
            }
        });
        self.total_bytes = new_total;
        if self.entries.is_empty() {
            self.entries.shrink_to_fit();
        }
    }

    fn clear_and_shrink(&mut self) {
        self.entries.clear();
        self.entries.shrink_to_fit();
        self.total_bytes = 0;
    }
}

static PUBLIC_HTML_CACHE: std::sync::LazyLock<tokio::sync::RwLock<PublicHtmlCache>> =
    std::sync::LazyLock::new(|| tokio::sync::RwLock::new(PublicHtmlCache::new()));
const PUBLIC_HTML_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(30);
const PUBLIC_HTML_CACHE_MAX_ENTRIES: usize = 64;
const PUBLIC_HTML_CACHE_MAX_ENTRY_BYTES: usize = 256 * 1024;
static PUBLIC_HTML_CACHE_MAX_BYTES: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| {
    std::env::var("PUBLIC_HTML_CACHE_MAX_BYTES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(2 * 1024 * 1024) // 2 MB default per container
});

pub async fn purge_public_html_cache() {
    let mut cache = PUBLIC_HTML_CACHE.write().await;
    cache.clear_and_shrink();
}

pub async fn sweep_public_html_cache() {
    let mut cache = PUBLIC_HTML_CACHE.write().await;
    cache.sweep_expired();
}

fn negotiate_cache_encoding(headers: &axum::http::HeaderMap) -> Option<&'static str> {
    let accept = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    // Skip caching unusual explicit q=0 exclusions to avoid encoding mismatches
    if accept.contains("q=0") {
        return None;
    }
    if accept.contains("br") {
        Some("br")
    } else if accept.contains("gzip") {
        Some("gzip")
    } else {
        Some("id")
    }
}

fn normalize_cache_lang(headers: &axum::http::HeaderMap) -> &'static str {
    let raw = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split([',', ';']).next())
        .map(|s| s.trim())
        .unwrap_or("");
    if raw.len() >= 2 && raw[..2].eq_ignore_ascii_case("en") {
        "en"
    } else if raw.is_empty() {
        "en"
    } else {
        "" // non-English handled via short owned prefix below
    }
}

fn build_html_cache_key(encoding: &str, headers: &axum::http::HeaderMap, path: &str) -> String {
    let fast_lang = normalize_cache_lang(headers);
    if !fast_lang.is_empty() {
        format!("{}:{}:{}", encoding, fast_lang, path)
    } else {
        let lang = headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split([',', ';']).next())
            .map(|s| s.trim())
            .filter(|s| s.len() >= 2 && s.as_bytes()[0].is_ascii_alphabetic() && s.as_bytes()[1].is_ascii_alphabetic())
            .map(|s| s[..2].to_ascii_lowercase())
            .unwrap_or_else(|| "en".to_string());
        format!("{}:{}:{}", encoding, lang, path)
    }
}

fn is_cacheable_public_path(path: &str) -> bool {
    if path == "/" || path == "/blog" || path == "/products" || path == "/collections" {
        return true;
    }
    let blocked_prefixes = [
        "/ghost", "/account", "/cart", "/checkout", "/order", "/members",
        "/affiliate", "/password", "/p/", "/email/", "/rsvp", "/form/",
        "/plugin", "/admin", "/stripe", "/fulfillment", "/api/",
    ];
    !blocked_prefixes.iter().any(|p| path.starts_with(p))
}

async fn public_page_cache_middleware(
    State(state): State<Arc<AppState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let max_bytes = *PUBLIC_HTML_CACHE_MAX_BYTES;
    if state.is_dev || max_bytes == 0 || request.method() != axum::http::Method::GET {
        return next.run(request).await;
    }

    let path = request.uri().path().to_string();
    if request.uri().query().is_some()
        || !is_cacheable_public_path(&path)
        || request.headers().contains_key("x-ghost-preview")
    {
        return next.run(request).await;
    }

    // Never serve cached HTML to requests carrying a session cookie (logged-in members or admins)
    let has_session_cookie = request
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .map(|c| c.contains("ghost-members-ssr="))
        .unwrap_or(false);
    if has_session_cookie {
        return next.run(request).await;
    }

    let Some(req_encoding) = negotiate_cache_encoding(request.headers()) else {
        return next.run(request).await;
    };
    let lookup_key = build_html_cache_key(req_encoding, request.headers(), &path);
    let req_headers_clone = request.headers().clone();

    // Fast path: cache hit (serves already-compressed bytes with zero compression CPU)
    {
        let cache = PUBLIC_HTML_CACHE.read().await;
        if let Some(entry) = cache.entries.get(&lookup_key) {
            if entry.inserted_at.elapsed() < PUBLIC_HTML_CACHE_TTL {
                let mut builder = Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                    .header(header::VARY, "Accept-Encoding, Accept-Language")
                    .header(header::CACHE_CONTROL, "public, max-age=30, stale-while-revalidate=120")
                    .header("x-ravecms-cache", "HIT");
                if let Some(enc) = entry.content_encoding {
                    builder = builder.header(header::CONTENT_ENCODING, enc);
                }
                return builder
                    .body(Body::from(entry.body.clone()))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        }
    }

    let response = next.run(request).await;
    let is_html = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.starts_with("text/html"))
        .unwrap_or(false);
    let has_set_cookie = response.headers().contains_key(header::SET_COOKIE);

    if response.status() == StatusCode::OK && is_html && !has_set_cookie {
        let actual_enc: Option<&'static str> = match response
            .headers()
            .get(header::CONTENT_ENCODING)
            .and_then(|v| v.to_str().ok())
        {
            Some("br") => Some("br"),
            Some("gzip") => Some("gzip"),
            None => None,
            Some(_) => return response,
        };
        let (mut parts, body) = response.into_parts();
        if let Ok(bytes) = axum::body::to_bytes(body, 4 * 1024 * 1024).await {
            let entry_size = bytes.len();
            if entry_size <= PUBLIC_HTML_CACHE_MAX_ENTRY_BYTES && entry_size <= max_bytes {
                let store_key = build_html_cache_key(actual_enc.unwrap_or("id"), &req_headers_clone, &path);
                let mut cache = PUBLIC_HTML_CACHE.write().await;
                if cache.entries.len() >= PUBLIC_HTML_CACHE_MAX_ENTRIES
                    || cache.total_bytes + entry_size > max_bytes
                {
                    cache.sweep_expired();
                    if cache.entries.len() >= PUBLIC_HTML_CACHE_MAX_ENTRIES
                        || cache.total_bytes + entry_size > max_bytes
                    {
                        cache.clear_and_shrink();
                    }
                }
                if let Some(prev) = cache.entries.insert(
                    store_key,
                    CachedHtmlEntry {
                        inserted_at: std::time::Instant::now(),
                        body: bytes.clone(),
                        content_encoding: actual_enc,
                    },
                ) {
                    cache.total_bytes = cache.total_bytes.saturating_sub(prev.body.len());
                }
                cache.total_bytes += entry_size;
            }
            parts.headers.entry(header::CACHE_CONTROL).or_insert_with(|| {
                header::HeaderValue::from_static("public, max-age=30, stale-while-revalidate=120")
            });
            parts.headers.insert(
                header::VARY,
                header::HeaderValue::from_static("Accept-Encoding, Accept-Language"),
            );
            parts.headers.insert("x-ravecms-cache", header::HeaderValue::from_static("MISS"));
            return Response::from_parts(parts, Body::from(bytes));
        }
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    response
}

async fn security_headers_middleware(request: Request<Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers
        .entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert_with(|| header::HeaderValue::from_static("nosniff"));
    headers
        .entry(header::X_FRAME_OPTIONS)
        .or_insert_with(|| header::HeaderValue::from_static("SAMEORIGIN"));
    headers
        .entry(header::REFERRER_POLICY)
        .or_insert_with(|| header::HeaderValue::from_static("strict-origin-when-cross-origin"));
    if *IS_HTTPS_SITE {
        headers
            .entry(header::STRICT_TRANSPORT_SECURITY)
            .or_insert_with(|| {
                header::HeaderValue::from_static("max-age=31536000; includeSubDomains")
            });
    }
    response
}

/// Fallback handler: if the URL has a trailing slash, redirect to the version
/// without it (308 Permanent Redirect preserves HTTP method). Otherwise, render
/// the standard 404 page. This is the correct place for global trailing-slash
/// handling in Axum because Router::layer() runs AFTER route matching.
async fn trailing_slash_or_not_found(
    State(state): State<Arc<AppState>>,
    member: Option<Extension<routes::CurrentMember>>,
    request: Request<Body>,
) -> Response {
    let path = request.uri().path();
    
    if path.ends_with('/') && path.len() > 1 {
        let new_path = path.trim_end_matches('/');
        let query = request.uri().query()
            .map(|q| format!("?{}", q))
            .unwrap_or_default();
        return Redirect::permanent(&format!("{}{}", new_path, query)).into_response();
    }
    
    // No trailing slash — genuine 404
    let locale = request.headers().get("accept-language")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());
    routes::render_error_with_locale(
        &state,
        StatusCode::NOT_FOUND,
        "Page not found",
        member.map(|m| m.0.0),
        locale,
    ).await
}

fn main() {
    // Cap default worker threads to 2 for high-density multi-container Docker deployments
    // (avoids spawning host-CPU-count threads & jemalloc arenas in cgroup-limited containers).
    // Override via TOKIO_WORKER_THREADS for high-concurrency dedicated instances.
    let default_threads = std::thread::available_parallelism()
        .map(|n| n.get().min(2))
        .unwrap_or(2);
    let worker_threads = std::env::var("TOKIO_WORKER_THREADS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(default_threads);
    let max_blocking_threads = std::env::var("TOKIO_MAX_BLOCKING_THREADS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(8);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads)
        .max_blocking_threads(max_blocking_threads)
        .enable_all()
        .build()
        .expect("Failed to build tokio runtime");

    runtime.block_on(async_main());
}

fn has_plugins(dir: &std::path::Path) -> bool {
    if let Ok(mut entries) = std::fs::read_dir(dir) {
        while let Some(Ok(entry)) = entries.next() {
            let path = entry.path();
            if path.is_dir() && path.join("plugin.wasm").exists() {
                return true;
            }
        }
    }
    false
}

async fn async_main() {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    // 1. Initialize the connection pool (The "Fast" part)
    dotenvy::dotenv().ok();

    let env = std::env::var("APP_ENV").unwrap_or_else(|_| "development".to_string());
    let is_dev = env == "development";
    tracing::info!("env: is_dev = {}", is_dev);

    let db_user = env::var("DATABASE_USER").expect("DATABASE_USER must be set").trim().to_string();
    let db_password = env::var("DATABASE_PASSWORD").expect("DATABASE_PASSWORD must be set");
    let db_host = env::var("DATABASE_HOST").expect("DATABASE_HOST must be set").trim().to_string();
    let db_port = env::var("DATABASE_PORT").expect("DATABASE_PORT must be set").trim().to_string();
    let db_name = env::var("DATABASE_NAME").expect("DATABASE_NAME must be set").trim().to_string();

    let db_url = format!(
        "mysql://{}:{}@{}:{}/{}",
        urlencoding::encode(&db_user),
        urlencoding::encode(&db_password),
        db_host,
        db_port,
        db_name
    );

    let pool_size = std::env::var("DATABASE_POOL_SIZE")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(4);
    
    let idle_timeout = std::env::var("DATABASE_IDLE_TIMEOUT")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_secs)
        .unwrap_or(Duration::from_secs(120));

    tracing::info!("Database pool size: {}, idle timeout: {:?}", pool_size, idle_timeout);

    let connect_options = db_url
        .parse::<MySqlConnectOptions>()
        .expect("Invalid MySQL connection URL")
        .statement_cache_capacity(50);

    let pool = MySqlPoolOptions::new()
        .max_connections(pool_size)
        .idle_timeout(idle_timeout)
        .connect_with(connect_options)
        .await
        .expect("Failed to connect to MySQL");

    set_db_pool(pool.clone());

    // 2. Run core migrations (ignore historical removed migration versions in existing DBs)
    let mut migrator = sqlx::migrate!();
    migrator.set_ignore_missing(true);
    if let Err(e) = migrator.run(&pool).await {
        tracing::warn!("Database migration warning (continuing startup): {:?}", e);
    }

    // 3. Bootstrap essential data (API keys, etc.)
    if let Err(e) = services::db_service::bootstrap_instance_data(&pool).await {
        tracing::error!("Failed to bootstrap instance data: {:?}", e);
    }

    let settings_service = Arc::new(services::settings_cache::SettingsCache::new(pool.clone()));
    settings_service
        .load_settings()
        .await
        .expect("Failed to load settings");

    let active_theme = settings_service
        .get_string("active_theme")
        .await
        .unwrap_or(None)
        .unwrap_or_else(|| "source".to_string());

    let default_config = config_loader::load_default_config();
    let config = config_loader::load_config(&active_theme);

    let mut hbs = Handlebars::new();
    register_all_templates(&mut hbs, &active_theme);

    let all_typed_settings = load_custom_theme_settings_map(&pool, &active_theme).await;
    let custom_settings = calculate_custom_settings(&config, &all_typed_settings);

    let mailer = Arc::new(services::mail_service::MailService::new(&settings_service).await);

    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let image_storage = Arc::new(services::image_storage::ImageStorage::new(ghost_url));

    let stats_service = Arc::new(services::stats_service::StatsService::new(pool.clone()));
    let member_events_service = Arc::new(services::member_events_service::MemberEventsService::new(pool.clone()));
    let brute_force_service = Arc::new(services::brute_force_service::BruteForceService::new(pool.clone()));
    let permission_service = Arc::new(services::permission_service::PermissionService::new(pool.clone()));
    let content_access_service = Arc::new(services::content_access_service::ContentAccessService::new(pool.clone()));

    // Initialise the WASM plugin system
    let disable_env = matches!(
        std::env::var("DISABLE_PLUGINS").as_deref(),
        Ok("true") | Ok("1") | Ok("yes")
    );
    let plugins_enabled = if disable_env {
        false
    } else {
        has_plugins(std::path::Path::new("./plugins"))
    };

    let plugin_manager = Arc::new(if plugins_enabled {
        plugins::PluginManager::new(settings_service.clone())
            .expect("Fatal: plugin manager initialisation failed")
    } else {
        plugins::PluginManager::new_disabled(settings_service.clone())
    });
    if plugins_enabled {
        // Ensure host-managed tables exist only when plugins are active
        if let Err(e) = plugins::migrations::ensure_migrations_table(&pool).await {
            tracing::warn!("Could not create plugin_migrations table: {:?}", e);
        }
        if let Err(e) = plugins::kv::ensure_kv_table(&pool).await {
            tracing::warn!("Could not create plugin_kv table: {:?}", e);
        }
    }

    let site_lang = settings_service.get_string("lang").await.unwrap_or(None);

    let state = Arc::new(AppState {
        db: pool.clone(),
        hbs: Arc::new(tokio::sync::RwLock::new(hbs)),
        admin_hbs: Arc::new(tokio::sync::RwLock::new(None)),
        is_dev,
        settings: settings_service.clone(),
        config: Arc::new(tokio::sync::RwLock::new(config)),
        default_config: default_config,
        custom_settings: Arc::new(tokio::sync::RwLock::new(custom_settings)),
        mailer,
        image_storage,
        stats_service,
        member_events_service,
        brute_force_service,
        permission_service,
        content_access_service,
        plugin_manager,
        locales: Arc::new(tokio::sync::RwLock::new(load_initial_locales(
            &active_theme,
            site_lang.as_deref(),
        ))),
        ready: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        fulfillment: {
            let mut registry = services::fulfillment::FulfillmentRegistry::new();
            // Pass the settings cache to the provider for dynamic configuration
            registry.register(Arc::new(services::fulfillment::printify::PrintifyProvider::new(settings_service.clone())));
            registry.register(Arc::new(services::fulfillment::printful::PrintfulProvider::new(settings_service.clone())));
            registry
        },
    });

    // Spawn session store migration in background (sharing the same pool)
    let session_pool = pool.clone();
    let session_db_name = db_name.clone();
    let session_handle = tokio::spawn(async move {
        let store = MySqlStore::new(session_pool)
        .with_schema_name(session_db_name)
        .expect("Failed to set schema name")
        .with_table_name("tower_sessions")
        .expect("Failed to set session table name");
        store.migrate().await.expect("Failed to migrate session store");
        store
    });

    // Spawn plugin loading, jobs, and watcher only when plugins are enabled
    // (avoids spawning an OS inotify thread per container when 0 plugins are installed)
    let plugin_state = state.clone();
    let plugins_dir = std::path::PathBuf::from("./plugins");
    let plugin_handle = tokio::spawn(async move {
        if plugin_state.plugin_manager.is_disabled() {
            return;
        }
        // Load plugins
        if let Err(e) = plugin_state.plugin_manager.load_all(&plugins_dir).await {
            tracing::warn!("Plugin loading encountered errors: {:?}", e);
        }
        
        // Run pending migrations
        let loaded = plugin_state.plugin_manager.all_sorted_by_priority().await;
        for lp in &loaded {
            if let Err(e) = plugins::migrations::run_migrations(
                &plugin_state.db,
                &lp.manifest.plugin.name,
                &lp.plugin_dir,
            ).await {
                tracing::warn!("Plugin '{}' migration failed: {:?}", lp.manifest.plugin.name, e);
            }
        }

        // Spawn plugin background jobs
        plugins::jobs::spawn_plugin_jobs(plugin_state.plugin_manager.clone(), plugin_state.db.clone()).await;

        // Start plugin filesystem watcher for hot-reloading
        let _ = plugins::watcher::start_watcher(
            plugin_state.plugin_manager.clone(),
            plugins_dir,
        ).await;
    });

    // Periodic 60s expiry sweep so idle containers release expired HTML/RSS/sitemap cache RAM
    tokio::spawn(async {
        let mut sweep_interval = tokio::time::interval(Duration::from_secs(60));
        sweep_interval.tick().await;
        loop {
            sweep_interval.tick().await;
            sweep_public_html_cache().await;
            routes::frontend::rss::sweep_expired_cache().await;
            routes::frontend::sitemap::sweep_expired_cache().await;
        }
    });

    // Start the cron scheduler in background
    let scheduler_state = state.clone();
    let scheduler_handle = tokio::spawn(async move {
        let _ = services::scheduler::create_scheduler(scheduler_state);
    });
    
    // Start cache monitoring task
    let monitor_state = state.clone();
    tokio::spawn(async move {
        let interval_mins = std::env::var("CACHE_MONITOR_INTERVAL_MINS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(30);
        
        let mut interval = tokio::time::interval(Duration::from_secs(interval_mins * 60));
        loop {
            interval.tick().await;
            
            let settings_len = monitor_state.settings.len().await;
            let theme_config = monitor_state.config.read().await;
            let custom_settings = monitor_state.custom_settings.read().await;
            let locales = monitor_state.locales.read().await;
            let hbs = monitor_state.hbs.read().await;
            let admin_templates_count = monitor_state
                .admin_hbs
                .read()
                .await
                .as_ref()
                .map(|h| h.get_templates().len())
                .unwrap_or(0);
            let (html_cache_entries, html_cache_bytes) = {
                let c = PUBLIC_HTML_CACHE.read().await;
                (c.entries.len(), c.total_bytes)
            };
            
            // Handlebars v6.0 provides a way to see templates
            let templates_count = hbs.get_templates().len();
            
            let plugin_metrics = monitor_state.plugin_manager.metrics().await;

            tracing::info!(
                "CACHE SUMMARY: [Settings: {}] [Templates: {} + Admin: {}] [Locales: {}] [HtmlCache: {} ({} KB)] [Custom: {}] [Theme Config: {} items] [Plugins: {}] [WASM Slots: {}/{}]",
                settings_len,
                templates_count,
                admin_templates_count,
                locales.len(),
                html_cache_entries,
                html_cache_bytes / 1024,
                if let serde_json::Value::Object(m) = &*custom_settings { m.len() } else { 0 },
                if let serde_json::Value::Object(m) = &*theme_config { m.len() } else { 0 },
                plugin_metrics.loaded_count,
                plugin_metrics.used_slots,
                plugin_metrics.total_slots
            );
            
            // Periodically log jemalloc stats to tracing on Linux
            #[cfg(target_os = "linux")]
            {
                // Note: epoch::advance() should be used to refresh the stats
                if let Ok(_) = tikv_jemalloc_ctl::epoch::advance() {
                    let allocated = tikv_jemalloc_ctl::stats::allocated::read().unwrap_or(0);
                    let resident = tikv_jemalloc_ctl::stats::resident::read().unwrap_or(0);
                    
                    tracing::info!(
                        "JEMALLOC SUMMARY: [Allocated: {} MB] [Resident: {} MB]", 
                        allocated / 1024 / 1024, 
                        resident / 1024 / 1024
                    );

                    // Dirty page reclamation is handled automatically by jemalloc
                    // via MALLOC_CONF=dirty_decay_ms:1000,muzzy_decay_ms:1000 (set in environment).
                }
            }
        }
    });

    // 4. Configure Session
    let session_secret = settings_service
        .get_string("theme_session_secret")
        .await
        .unwrap_or(None);
    
    let key_bytes = if let Some(secret) = session_secret {
        data_encoding::HEXLOWER.decode(secret.as_bytes()).unwrap_or_else(|_| {
            tracing::warn!("Failed to decode theme_session_secret as hex, using random fallback for this session only");
            let mut b = vec![0u8; 64];
            rand::thread_rng().fill_bytes(&mut b);
            b
        })
    } else {
        tracing::warn!("No theme_session_secret found in settings, using random fallback for this session only");
        let mut b = vec![0u8; 64];
        rand::thread_rng().fill_bytes(&mut b);
        b
    };
    
    // cookie crate's Key::from requires 64 bytes for signing + encryption support
    let mut session_key_bytes = [0u8; 64];
    let len = key_bytes.len().min(64);
    session_key_bytes[..len].copy_from_slice(&key_bytes[..len]);
    // If it's exactly 32 bytes (common for secrets), repeat it to reach 64
    if len == 32 {
        session_key_bytes[32..].copy_from_slice(&key_bytes[..32]);
    }
    let session_key = Key::from(&session_key_bytes);

    // Wait for session store to be ready
    let session_store = session_handle.await.expect("Session store task panicked");
    let ghost_url_for_secure = std::env::var("GHOST_URL").unwrap_or_default();
    let use_secure_cookies = ghost_url_for_secure.starts_with("https://");
    if !use_secure_cookies {
        tracing::info!("GHOST_URL is not HTTPS — session cookies will NOT have the Secure flag");
    }

    let session_layer = SessionManagerLayer::new(session_store)
        .with_name("ghost-members-ssr")
        .with_secure(use_secure_cookies)
        .with_same_site(SameSite::Lax)
        .with_expiry(Expiry::OnInactivity(session_time::Duration::days(30)))
        .with_signed(session_key);

    // Wait for plugins/scheduler to be ready in background so server can start
    let ready_state = state.clone();
    tokio::spawn(async move {
        let _ = plugin_handle.await;
        let _ = scheduler_handle.await;
        ready_state.ready.store(true, std::sync::atomic::Ordering::SeqCst);
    });

    if is_dev {
        let template_state = state.clone();
        tokio::spawn(async move {
            use notify::{Watcher, RecursiveMode, EventKind};
            let (tx, mut rx) = tokio::sync::mpsc::channel(100);
            
            let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if let Ok(event) = res {
                    let _ = tx.blocking_send(event);
                }
            }).expect("Failed to initialize template watcher");
            
            let _ = watcher.watch(std::path::Path::new("./content/themes"), RecursiveMode::Recursive);
            let _ = watcher.watch(std::path::Path::new("./admin/templates"), RecursiveMode::Recursive);
            let _ = watcher.watch(std::path::Path::new("./content/emails"), RecursiveMode::Recursive);
            
            tracing::info!("Template watcher started successfully.");
            
            let mut pending_rebuild = false;
            let debounce_duration = std::time::Duration::from_millis(250);

            loop {
                // If we are waiting to rebuild, use a timeout
                // If not, block indefinitely until the next event
                let event_opt = if pending_rebuild {
                    match tokio::time::timeout(debounce_duration, rx.recv()).await {
                        Ok(Some(evt)) => Some(evt),
                        Ok(None) => None, // Channel closed
                        Err(_) => {
                            // Timeout expired: no new events happened in the debounce window. time to rebuild!
                            tracing::info!("Template changes settled, rebuilding Handlebars registry...");
                            
                            let active_theme = template_state
                                .settings
                                .get_string("active_theme")
                                .await
                                .unwrap_or(None)
                                .unwrap_or_else(|| "source".to_string());
                                
                            let mut hbs = handlebars::Handlebars::new();
                            crate::register_all_templates(&mut hbs, &active_theme);
                            
                            let mut hbs_lock = template_state.hbs.write().await;
                            *hbs_lock = hbs;
                            let mut admin_hbs_lock = template_state.admin_hbs.write().await;
                            *admin_hbs_lock = None;
                            tracing::info!("Handlebars registry rebuilt.");
                            
                            pending_rebuild = false;
                            continue;
                        }
                    }
                } else {
                    rx.recv().await
                };

                match event_opt {
                    Some(event) => {
                        match event.kind {
                            EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_) => {
                                let is_runnable = event.paths.iter().any(|p| {
                                    p.extension().map_or(false, |ext| ext == "hbs")
                                });
                                if is_runnable {
                                    pending_rebuild = true;
                                }
                            }
                            _ => {}
                        }
                    }
                    None => break, // Channel closed
                }
            }
            drop(watcher);
        });
    }

    let static_routes: Router<Arc<AppState>> = Router::new()
        .nest_service("/ghost/assets", ServeDir::new("admin/assets"))
        .route("/content/images/size/{*path}", get(resized_images_handler))
        .route("/content/images/format/{*path}", get(resized_images_handler))
        .nest_service("/content/images", ServeDir::new("content/images"))
        .nest_service("/public", ServeDir::new("content/public"))
        .route("/assets/{*path}", get(theme_assets_handler))
        .route("/favicon.ico", get(routes::favicon_ico))
        .layer(middleware::from_fn(static_asset_cache_middleware))
        .layer(CompressionLayer::new().quality(tower_http::CompressionLevel::Fastest));

    // Stateless public/machine routes bypass session DB lookups, load_member, and affiliate tracking
    let stateless_routes: Router<Arc<AppState>> = Router::new()
        .nest("/ghost/api/content", content_api_router(state.clone()))
        .route("/stripe/webhook", post(routes::stripe_webhook))
        .route("/fulfillment/printify/webhook", get(routes::fulfillment_webhooks::printify_webhook).post(routes::fulfillment_webhooks::printify_webhook))
        .route("/fulfillment/printful/webhook", get(routes::fulfillment_webhooks::printful_webhook).post(routes::fulfillment_webhooks::printful_webhook))
        .route("/tag/{slug}/rss", get(routes::tag_rss))
        .route("/author/{slug}/rss", get(routes::author_rss))
        .route("/rss", get(routes::main_rss))
        .route("/feed", get(routes::main_rss))
        .route("/robots.txt", get(routes::robots_txt))
        .route("/health", get(|| async { "OK" }))
        .route("/sitemap.xml", get(routes::sitemap_index))
        .route(
            "/sitemap-pages.xml",
            get(|state: State<Arc<AppState>>| async move {
                routes::sitemap_resource(state, Path("pages".to_string())).await
            }),
        )
        .route(
            "/sitemap-posts.xml",
            get(|state: State<Arc<AppState>>| async move {
                routes::sitemap_resource(state, Path("posts".to_string())).await
            }),
        )
        .route(
            "/sitemap-tags.xml",
            get(|state: State<Arc<AppState>>| async move {
                routes::sitemap_resource(state, Path("tags".to_string())).await
            }),
        )
        .route(
            "/sitemap-authors.xml",
            get(|state: State<Arc<AppState>>| async move {
                routes::sitemap_resource(state, Path("authors".to_string())).await
            }),
        )
        .route(
            "/sitemap-cartanzaproducts.xml",
            get(|state: State<Arc<AppState>>| async move {
                routes::sitemap_resource(state, Path("cartanzaproducts".to_string())).await
            }),
        )
        .route(
            "/sitemap-cartanzacollections.xml",
            get(|state: State<Arc<AppState>>| async move {
                routes::sitemap_resource(state, Path("cartanzacollections".to_string())).await
            }),
        )
        .layer(CompressionLayer::new().quality(tower_http::CompressionLevel::Fastest));

    let dynamic_routes: Router<Arc<AppState>> = Router::new()
        .nest("/ghost/api/admin", admin_api_router(state.clone())) // ADDED
        .nest("/plugin", api::plugins::routes())
        .nest("/ghost", admin_router(state.clone()))
        .route("/", get(routes::index))
        .route("/blog", get(routes::posts))
        .route("/collections", get(routes::collections))
        .route("/products", get(routes::products))
        .route("/products/page/{page}", get(routes::products_page))
        .route("/collections/{slug}", get(routes::collection))
        .route("/products/{slug}", get(routes::product))
        .route("/products/tags/{tag_slug}", get(routes::products_by_tag))
        .route("/members", get(routes::member_session_handler))
        .route("/account", get(routes::account))
        .route("/account/edit", post(routes::edit_member))
        .route("/account/order/{id}", get(routes::order_detail))
        .route("/account/address/new", get(routes::new_address).post(routes::create_address))
        .route(
            "/account/address/{id}",
            get(routes::address_detail).post(routes::save_address),
        )
        .route("/account/address", post(routes::create_address))
        .route("/members/api/member/", get(routes::member_api_handler))
        .route(
            "/members/api/session/",
            get(routes::get_identity_token).delete(routes::delete_session),
        )
        .route(
            "/members/api/subscriptions/{id}/",
            axum::routing::put(routes::update_subscription),
        )
        .route(
            "/members/api/create-stripe-checkout-session/",
            axum::routing::post(routes::create_stripe_checkout_session),
        )
        .route(
            "/members/api/update-email/",
            axum::routing::post(routes::update_email),
        )
        .route(
            "/members/api/integrity-token/",
            get(routes::create_integrity_token),
        )
        .route(
            "/members/api/send-magic-link/",
            axum::routing::post(routes::send_magic_link),
        )
        .route("/members/api/announcement", get(routes::announcement_handler))
        .route("/members/api/announcement/", get(routes::announcement_handler))
        .route("/settings", get(api::content::browse_settings))
        .route("/tiers", get(api::content::browse_tiers))
        .route("/newsletters", get(api::content::browse_newsletters))
        .route("/cart", get(routes::view_cart))
        .route("/cart/cart.js", get(routes::get_cart_json))
        .route("/cart/add.js", post(routes::add_to_cart))
        .route("/cart/update.js", post(routes::update_cart))
        .route("/checkout", get(routes::checkout_redirect))
        .route(
            "/checkout/{cart_guid}",
            get(routes::checkout_view).post(routes::checkout_post),
        )
        .route("/order/{cart_guid}", get(routes::order_view))
        .route("/checkout/clear/{cart_guid}", get(routes::checkout_clear))
        .route(
            "/order/{cart_guid}/download/{item_id}",
            get(routes::download),
        )
        .route("/affiliate", get(routes::affiliate))
        .route("/affiliate/edit", post(routes::edit_affiliate))
        .merge(crate::routes::frontend::affiliate_api::routes())
        .route("/form/get.js", get(routes::get_form))
        .route("/form/get.js/", get(routes::get_form))
        .route("/form/add.js", post(routes::add_form_entry))
        .route("/form/add.js/", post(routes::add_form_entry))
        .route("/rsvp/{slug}", get(routes::get_rsvp))
        .route(
            "/password",
            get(routes::get_password).post(routes::post_password),
        )
        .route(
            "/email/{uuid}",
            get(
                |state: State<Arc<AppState>>,
                path: Path<String>,
                preview: Option<Extension<crate::models::PreviewData>>,
                member: Option<Extension<routes::CurrentMember>>| async move {
                    routes::get_email(state, Path((path.0, None)), preview, member).await
                },
            ),
        )
        .route("/email/{uuid}/{options}", get(routes::get_email))
        .route(
            "/p/{uuid}",
            get(
                |state: State<Arc<AppState>>,
                path: Path<String>,
                preview: Option<Extension<crate::models::PreviewData>>,
                member: Option<Extension<routes::CurrentMember>>| async move {
                    routes::get_preview(state, Path((path.0, None)), preview, member).await
                },
            ),
        )
        .route("/p/{uuid}/{options}", get(routes::get_preview))
        .route("/tag/{slug}", get(routes::get_tag))
        .route("/tag/{slug}/page/{page}", get(routes::get_tag_page))
        .route("/tag/{slug}/edit", get(routes::get_tag_edit))
        .route("/author/{slug}", get(routes::get_author))
        .route("/author/{slug}/page/{page}", get(routes::get_author_page))
        .route("/author/{slug}/edit", get(routes::get_author_edit))
        .route("/{slug}", get(routes::post))
        .layer(middleware::from_fn_with_state(state.clone(), routes::frontend::affiliate_tracking_middleware))
        .layer(middleware::from_fn_with_state(state.clone(), ready_check_middleware))
        .layer(middleware::from_fn(ghost_preview_middleware))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            routes::load_member,
        ))
        .layer(session_layer)
        // Compression runs INSIDE public_page_cache_middleware so cached HTML is stored
        // pre-compressed (~6-7x less RAM per cached page and zero compression CPU on HIT).
        .layer(CompressionLayer::new().quality(tower_http::CompressionLevel::Fastest))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            public_page_cache_middleware,
        ));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = stateless_routes
        .merge(dynamic_routes)
        .merge(static_routes)
        .fallback(trailing_slash_or_not_found)
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(axum::middleware::from_fn(|req: axum::extract::Request, next: axum::middleware::Next| async move {
            tracing::debug!("HTTP Request: {} {}", req.method(), req.uri());
            next.run(req).await
        }))
        .layer(cors)
        .layer(DefaultBodyLimit::max(10 * 1024 * 1024)) // 10MB limit
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    tracing::info!("Server listening on 0.0.0.0:3000");
    
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .unwrap();
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(unix)]
    let quit = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::quit())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    #[cfg(not(unix))]
    let quit = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => { println!("Received SIGINT (Ctrl+C)"); },
        _ = terminate => { println!("Received SIGTERM (Terminate)"); },
        _ = quit => { println!("Received SIGQUIT (Quit)"); },
    }

    tracing::info!("Shutdown signal received, starting graceful shutdown...");
    // Force flush stdout for container logs
    use std::io::Write;
    let _ = std::io::stdout().flush();
}

fn content_api_router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    Router::new()
        .route("/posts", get(api::content::browse_posts))
        .route("/posts/", get(api::content::browse_posts))
        .route("/posts/{id}", get(api::content::read_post_by_id))
        .route("/posts/slug/{slug}", get(api::content::read_post_by_slug))
        .route("/pages", get(api::content::browse_pages))
        .route("/pages/", get(api::content::browse_pages))
        .route("/pages/{id}", get(api::content::read_page_by_id))
        .route("/pages/slug/{slug}", get(api::content::read_page_by_slug))
        .route("/authors", get(api::content::browse_authors))
        .route("/authors/", get(api::content::browse_authors))
        .route("/authors/{id}", get(api::content::read_author_by_id))
        .route("/authors/slug/{slug}", get(api::content::read_author_by_slug))
        .route("/tags", get(api::content::browse_tags))
        .route("/tags/", get(api::content::browse_tags))
        .route("/tags/{id}", get(api::content::read_tag_by_id))
        .route("/tags/slug/{slug}", get(api::content::read_tag_by_slug))
        .route("/settings", get(api::content::browse_settings))
        .route("/settings/", get(api::content::browse_settings))
        .route("/newsletters", get(api::content::browse_newsletters))
        .route("/newsletters/", get(api::content::browse_newsletters))
        .route("/tiers", get(api::content::browse_tiers))
        .route("/tiers/", get(api::content::browse_tiers))
        .route("/offers", get(api::content::browse_offers))
        .route("/offers/", get(api::content::browse_offers))
        .route("/offers/{id}", get(api::content::read_offer_by_id))
        .route("/offers/{id}/", get(api::content::read_offer_by_id))
        .route("/collections/{id}", get(api::content::read_collection_by_id))
        .route(
            "/collections/slug/{slug}",
            get(api::content::read_collection_by_slug),
        )
        .route(
            "/recommendations",
            get(api::content::browse_recommendations),
        )
        .route(
            "/recommendations/",
            get(api::content::browse_recommendations),
        )
        .route("/cartanzaproducts", get(api::content::browse_products))
        .route("/cartanzaproducts/", get(api::content::browse_products))
        .layer(axum::middleware::from_fn_with_state(
            state,
            api::middleware::auth_content_api_key,
        ))
}

fn admin_api_router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    api::admin::routes()
        .route("/oembed", get(api::admin::oembed::get_oembed))
        .route("/oembed/", get(api::admin::oembed::get_oembed))
        .nest("/fulfillment", crate::routes::admin::fulfillment::routes())
        .route("/types", get(crate::routes::admin::products::list_product_types))
        .route("/types", post(crate::routes::admin::products::create_product_type_or_vendor))
        .route("/vendors", get(crate::routes::admin::products::list_product_vendors))
        .route("/vendors", post(crate::routes::admin::products::create_product_type_or_vendor))
        .layer(axum::middleware::from_fn_with_state(
            state,
            api::admin::middleware::auth_admin_api,
        ))
}

fn admin_router(state: Arc<AppState>) -> Router<Arc<AppState>> {
    let public_routes = Router::new()
        .route("/signin", get(admin::auth::get_signin).post(admin::auth::post_signin))
        .route("/signout", get(admin::auth::signout))
        .route("/signup", get(admin::signup::get_signup).post(admin::signup::post_signup))
        .route("/forgot", get(admin::auth::get_forgot).post(admin::auth::post_forgot))
        .route("/reset/{token}", get(admin::auth::get_reset).post(admin::auth::post_reset))
        .route("/reset/{token}/", get(admin::auth::get_reset).post(admin::auth::post_reset));


    let protected_routes = Router::new()
        .route("/", get(admin::index::index))
        .route("/dashboard", get(admin::index::index))
        .route("/site", get(admin::index::view_site))
        .route("/account", get(admin::index::view_account))
        .nest("/api/admin/stats", Router::new()
            .route("/member_count", get(admin::stats::member_count))
            .route("/customer_count", get(admin::stats::customer_count))
            .route("/order_count", get(admin::stats::order_count))
            .route("/order_by_month", get(admin::stats::order_by_month))
            .route("/mrr", get(admin::stats::mrr))
        )
        .route("/posts", get(admin::posts::list_posts))
        .route("/posts/bulk/publish", post(admin::posts::bulk_publish_posts_or_pages))
        .route("/posts/bulk/unpublish", post(admin::posts::bulk_unpublish_posts_or_pages))
        .route("/posts/{id}", get(admin::posts::edit_post).delete(admin::posts::delete_post))
        .route("/posts/{id}/edit", get(admin::posts::edit_post).post(admin::posts::update_post))
        .route("/posts/{id}/delete", post(admin::posts::delete_post))
        .route("/posts/{id}/copy", post(admin::posts::copy_post))
        .route("/post", get(admin::posts::new_post))
        .route("/post/{id}", get(admin::posts::edit_post).delete(admin::posts::delete_post))
        .route("/post/{id}/edit", get(admin::posts::edit_post).post(admin::posts::update_post))
        .route("/post/{id}/delete", post(admin::posts::delete_post))
        .route("/pages", get(admin::pages::list_pages))
        .route("/pages/bulk/publish", post(admin::posts::bulk_publish_posts_or_pages))
        .route("/pages/bulk/unpublish", post(admin::posts::bulk_unpublish_posts_or_pages))
        .route("/page", get(admin::posts::new_post))
        .route("/page/{id}", get(admin::posts::edit_post).delete(admin::posts::delete_post))
        .route("/page/{id}/edit", get(admin::posts::edit_post).post(admin::posts::update_post))
        .route("/page/{id}/delete", post(admin::posts::delete_post))
        .route("/tags", get(admin::tags::list_tags))
        .route("/tag/{id}/edit", get(admin::tags::edit_tag).post(admin::tags::update_tag))
        .route("/members", get(admin::members::list_members))
        .route("/members/{id}", get(admin::members::edit_member)
            .post(admin::members::update_member)
            .delete(admin::members::delete_member))
        .route("/members/{id}/edit", get(admin::members::edit_member).post(admin::members::update_member))
        .route("/members/{id}/impersonate", post(admin::members::impersonate_member))
        .route("/newsletters", get(admin::newsletters::list_newsletters))
        .route("/newsletters/{id}", get(admin::newsletters::edit_newsletter))
        .route("/newsletters/{id}/edit", get(admin::newsletters::edit_newsletter).post(admin::newsletters::update_newsletter))
        .route("/newsletters/{id}/archive", post(admin::newsletters::archive_newsletter))
        .route("/settings", get(admin::settings::general_settings).post(admin::settings::update_settings))
        .route("/settings/portal", get(admin::settings::portal_settings))
        .route("/settings/theme", get(admin::settings::theme_settings))
        .route("/settings/reload-theme", post(reload_theme))
        .route("/forms", get(admin::forms::forms_index))
        .route("/forms/forms", get(admin::forms::list_forms))
        .route("/forms/forms/{id}", get(admin::forms::get_form).post(admin::forms::update_form).delete(admin::forms::delete_form))
        .route("/forms/forms/{id}/entries", get(admin::forms::list_form_entries))
        .route("/forms/entries", get(admin::forms::list_all_entries))
        .route("/forms/entries/{id}", get(admin::forms::get_entry).delete(admin::forms::delete_entry))
        .route("/commerce/products", get(admin::products::list_products))
        .route("/commerce/products/new", get(admin::products::new_product).post(admin::products::create_product))
        .route("/commerce/products/bulk/publish", post(admin::products::bulk_publish_products))
        .route("/commerce/products/bulk/unpublish", post(admin::products::bulk_unpublish_products))
        .route("/commerce/products/{id}", get(admin::products::edit_product).delete(admin::products::delete_product))
        .route("/commerce/products/{id}/edit", post(admin::products::update_product))
        .route("/commerce/products/{id}/publish", post(admin::products::publish_product))
        .route("/commerce/products/{id}/unpublish", post(admin::products::unpublish_product))
        .route("/commerce/products/{id}/variants", post(admin::products::add_variant))
        .route("/commerce/products/{id}/variants/{variant_id}/image", post(admin::products::add_variant_image))
        .route("/commerce/products/{id}/variants/{variant_id}/image", axum::routing::delete(admin::products::delete_variant_image))
        .route("/commerce/products/{id}/images", post(admin::products::add_image))
        .route("/commerce/products/{id}/images/{image_id}", axum::routing::delete(admin::products::delete_image))
        .route("/commerce/products/{id}/images/{image_id}/featured", post(admin::products::make_image_featured))
        .route("/commerce/products/types", get(admin::products::list_product_types))
        .route("/commerce/products/types", post(admin::products::create_product_type_or_vendor))
        .route("/commerce/products/vendors", get(admin::products::list_product_vendors))
        .route("/commerce/products/vendors", post(admin::products::create_product_type_or_vendor))
        .route("/commerce/collections", get(admin::collections::list_collections))
        .route("/commerce/collections/new", get(admin::collections::new_collection))
        .route("/commerce/collections/new", post(admin::collections::create_collection))
        .route("/commerce/collections/bulk/publish", post(admin::collections::bulk_publish_collections))
        .route("/commerce/collections/bulk/unpublish", post(admin::collections::bulk_unpublish_collections))
        .route("/commerce/collections/{id}", get(admin::collections::edit_collection).delete(admin::collections::delete_collection))
        .route("/commerce/collections/{id}/edit", get(admin::collections::edit_collection))
        .route("/commerce/collections/{id}/edit", post(admin::collections::update_collection))
        .route("/commerce/orders", get(admin::orders::list_orders))
        .route("/commerce/orders/{id}", get(admin::orders::edit_order))
        .route("/commerce/orders/{id}/fulfill", post(admin::orders::fulfill_order))
        .route("/commerce/orders/{id}/cancel", post(admin::orders::cancel_order))
        .route("/commerce/orders/{id}/refund", post(admin::orders::refund_order))
        .route("/commerce/orders/{id}/edit-address", get(admin::orders::get_edit_address_modal))
        .route("/commerce/orders/{id}/save-address", post(admin::orders::save_address))
        .route("/commerce/customers", get(admin::customers::list_customers))
        .route("/commerce/customers/{id}", get(admin::customers::edit_customer))
        .route("/commerce/customers/{id}/edit", get(admin::customers::edit_customer).post(admin::customers::update_customer))
        .route("/commerce/discounts", get(admin::discounts::list_discounts))
        .route("/commerce/discounts/new", get(admin::discounts::new_discount))
        .route("/commerce/discounts/new", post(admin::discounts::create_discount))
        .route("/commerce/discounts/{id}", get(admin::discounts::edit_discount).delete(admin::discounts::delete_discount))
        .route("/commerce/discounts/{id}/edit", get(admin::discounts::edit_discount))
        .route("/commerce/discounts/{id}/edit", post(admin::discounts::update_discount))
        .route("/commerce/affiliates", get(admin::affiliates::list_affiliates))
        .route("/commerce/affiliates/new", get(admin::affiliates::new_affiliate))
        .route("/commerce/affiliates/new", post(admin::affiliates::create_affiliate))
        .route("/commerce/affiliates/{id}", get(admin::affiliates::edit_affiliate))
        .route("/commerce/affiliates/{id}/edit", get(admin::affiliates::edit_affiliate).post(admin::affiliates::update_affiliate))
        .route("/commerce/affiliates/{id}/payout", post(admin::affiliates::create_payout))
        .route("/commerce/affiliates/{affiliate_id}/payout/{payout_id}", axum::routing::delete(admin::affiliates::delete_payout))
        .route("/commerce/shipping", get(admin::shipping::get_shipping))
        .route("/commerce/shipping/new", get(admin::shipping::new_zone).post(admin::shipping::create_zone))
        .route("/commerce/shipping/{id}/edit", get(admin::shipping::edit_zone).post(admin::shipping::update_zone))
        .route("/commerce/shipping/{id}", axum::routing::delete(admin::shipping::delete_zone))
        .route("/commerce/taxes", get(admin::taxes::get_taxes))
        .route("/commerce/taxes/toggle", post(admin::taxes::toggle_taxes_global))
        .route("/commerce/taxes/new", get(admin::taxes::new_tax_rule).post(admin::taxes::create_tax_rule))
        .route("/commerce/taxes/{id}/edit", get(admin::taxes::edit_tax_rule).post(admin::taxes::update_tax_rule))
        .route("/commerce/taxes/{id}/toggle", post(admin::taxes::toggle_tax_rule))
        .route("/commerce/taxes/{id}", axum::routing::delete(admin::taxes::delete_tax_rule))
        .route("/commerce/fulfillment/sync", post(admin::fulfillment::sync_all_products))
        .route("/commerce/fulfillment/sync/{provider}", post(admin::fulfillment::sync_provider_products))
        .route("/commerce/fulfillment/register-webhooks/{provider}", post(admin::fulfillment::register_provider_webhooks))
        .route("/plugins", get(admin::plugins::list_plugins))
        .route("/plugins/{name}/panel", get(admin::plugins::plugin_panel))
        .route("/plugins/{name}/save", post(admin::plugins::plugin_save))
        .route("/plugins/{name}/uninstall", post(admin::plugins::plugin_uninstall))
        .route("/plugins/{name}/reload", post(api::admin::plugins::reload_plugin))
        .layer(axum::middleware::from_fn_with_state(
           state,
           api::admin::middleware::auth_admin_api,
        ));

    public_routes.merge(protected_routes)
}