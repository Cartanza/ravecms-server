use crate::models::AppState;
use crate::render_template;
use axum::{
    extract::{Form, Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// GET /ghost/plugins
// Lists all loaded plugins and their status.
// ---------------------------------------------------------------------------
pub async fn list_plugins(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let plugins = state.plugin_manager.all_sorted_by_priority().await;

    let plugin_list: Vec<serde_json::Value> = plugins
        .iter()
        .map(|p| {
            json!({
                "name": p.manifest.plugin.name,
                "title": p.manifest.plugin.title.as_ref().unwrap_or(&p.manifest.plugin.name),
                "version": p.manifest.plugin.version,
                "description": p.manifest.plugin.description,
                "author": p.manifest.plugin.author,
                "sidebar_item": p.manifest.hooks.sidebar_item,
                "post_transform": p.manifest.hooks.post_transform,
                "background_jobs": p.manifest.hooks.background_jobs,
                "priority": p.manifest.hooks.priority,
                "data_permissions": p.manifest.permissions.data,
                "http_outbound": p.manifest.http_outbound_allowed(),
            })
        })
        .collect();

    let data = json!({ "plugins": plugin_list });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/plugins/list"
    } else {
        "admin/templates/plugins/index"
    };

    Html(render_template(&state, template, data, None, None, None).await)
}

/// Strip executable HTML/JS constructs from plugin-rendered admin fragments
/// to prevent a compromised WASM plugin from running script in the admin origin.
fn sanitize_plugin_html(input: &str) -> String {
    use regex::Regex;
    use std::sync::LazyLock;

    static DANGEROUS_BLOCKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?is)<(script|iframe|object|embed|style|svg|math|base|meta|link|formaction)\b[^>]*>.*?</(script|iframe|object|embed|style|svg|math|base|meta|link|formaction)>"
        ).unwrap()
    });
    static DANGEROUS_TAGS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)</?(script|iframe|object|embed|svg|math|base|meta|link)\b[^>]*>").unwrap()
    });
    static EVENT_HANDLERS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)\s+on[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)"#).unwrap()
    });
    static BAD_SCHEMES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)\b(href|src|action|formaction)\s*=\s*(["']?)\s*(?:javascript|vbscript|data):"#).unwrap()
    });

    let out = DANGEROUS_BLOCKS.replace_all(input, "");
    let out = DANGEROUS_TAGS.replace_all(&out, "");
    let out = EVENT_HANDLERS.replace_all(&out, "");
    BAD_SCHEMES.replace_all(&out, "$1=$2#blocked:").into_owned()
}

// ---------------------------------------------------------------------------
// GET /ghost/plugins/:name/panel
// Calls the plugin's render-admin-panel export and wraps it in the admin chrome.
// ---------------------------------------------------------------------------
pub async fn plugin_panel(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    headers: HeaderMap,
) -> Response {
    // Validate the plugin exists and registers the sidebar_item hook
    let lp = match state.plugin_manager.get(&name).await {
        Some(lp) if lp.manifest.hooks.sidebar_item => lp,
        Some(_) => {
            return (StatusCode::NOT_FOUND, "Plugin does not expose an admin panel").into_response();
        }
        None => {
            return (StatusCode::NOT_FOUND, format!("Plugin '{}' not found", name)).into_response();
        }
    };

    // Call the plugin's render-admin-panel
    let html_fragment = match state
        .plugin_manager
        .invoke_render_admin_panel(&name, "main", &state.db)
        .await
    {
        Ok(html) => sanitize_plugin_html(&html),
        Err(e) => {
            tracing::error!("Plugin '{}' panel error: {:?}", name, e);
            format!(
                "<div class='plugin-error'><strong>Plugin error:</strong> {}</div>",
                handlebars::html_escape(&e.to_string())
            )
        }
    };

    let data = json!({
        "plugin_name": name,
        "plugin_title": lp.manifest.plugin.title
            .clone()
            .unwrap_or_else(|| name.clone()),
        "panel_html": html_fragment,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/plugins/panel"
    } else {
        "admin/templates/plugins/panel_index"
    };

    Html(render_template(&state, template, data, None, None, None).await).into_response()
}

// ---------------------------------------------------------------------------
// POST /ghost/plugins/:name/save
// HTMX form submission → validate via plugin, then persist via KV store.
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
pub struct PluginSaveForm {
    /// The plugin receives the complete form as JSON; the key-value pairs are
    /// also written to the KV store so the plugin can read them via `kv.get()`.
    #[serde(flatten)]
    pub fields: std::collections::HashMap<String, String>,
}

pub async fn plugin_save(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Form(form): Form<PluginSaveForm>,
) -> Response {
    // Ensure plugin exists
    if state.plugin_manager.get(&name).await.is_none() {
        return (StatusCode::NOT_FOUND, format!("Plugin '{}' not found", name)).into_response();
    }

    let payload_json = serde_json::to_string(&form.fields).unwrap_or_else(|_| "{}".to_string());

    // 1. Validate via plugin
    let validation_result = state
        .plugin_manager
        .invoke_validate(&name, &payload_json, &state.db)
        .await;

    match validation_result {
        Ok(error_html) if !error_html.is_empty() => {
            // Plugin returned a validation error HTML fragment (sanitized to prevent admin XSS)
            return Html(sanitize_plugin_html(&error_html)).into_response();
        }
        Err(e) => {
            tracing::error!("Plugin '{}' validate() failed: {:?}", name, e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Plugin validation error").into_response();
        }
        _ => {}
    }

    // 2. Persist all form fields to the plugin KV store
    for (k, v) in &form.fields {
        if let Err(e) = crate::plugins::kv::kv_set(&state.db, &name, k, v).await {
            tracing::warn!("Plugin '{}' kv_set '{}' failed: {:?}", name, k, e);
        }
    }

    // 3. Return success trigger for HTMX
    let mut response = Html(format!(
        "<div class='plugin-save-success' id='plugin-{}-status'>Settings saved.</div>",
        name
    ))
    .into_response();
    response
        .headers_mut()
        .insert("HX-Trigger", "pluginSaved".parse().unwrap());
    response
}

// ---------------------------------------------------------------------------
// POST /ghost/plugins/:name/uninstall
// Rolls back all plugin-owned database tables and removes migration records.
// ---------------------------------------------------------------------------
pub async fn plugin_uninstall(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Response {
    if state.plugin_manager.get(&name).await.is_none() {
        return (StatusCode::NOT_FOUND, format!("Plugin '{}' not found", name)).into_response();
    }

    match crate::plugins::migrations::rollback_plugin(&state.db, &name).await {
        Ok(_) => {
            // Remove from memory so it disappears from the UI immediately
            state.plugin_manager.unload_plugin(&name).await;

            tracing::info!("Plugin '{}' uninstalled and rolled back.", name);
            let mut resp = Html(format!(
                "<div class='plugin-uninstall-ok'>Plugin '{}' uninstalled.</div>",
                name
            ))
            .into_response();
            resp.headers_mut()
                .insert("HX-Trigger", "pluginUninstalled".parse().unwrap());
            resp
        }
        Err(e) => {
            tracing::error!("Plugin '{}' uninstall error: {:?}", name, e);
            (StatusCode::INTERNAL_SERVER_ERROR, format!("Uninstall failed: {}", e)).into_response()
        }
    }
}
