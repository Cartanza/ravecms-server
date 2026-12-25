//! Component Model Linker for the RaveCMS plugin system.
//!
//! Builds a `wasmtime::component::Linker<PluginStoreData>` with:
//!   - WASI support
//!   - `ravecms:plugin/kv@0.1.0`   host import
//!   - `ravecms:plugin/http@0.1.0` host import
//!   - `ravecms:plugin/db@0.1.0`   host import

use anyhow::{Context, Result};
use wasmtime::component::Linker;
use wasmtime::Engine;

use super::store::PluginStoreData;
use super::{db as plugin_db, http_host, kv};

const IF_KV:   &str = "ravecms:plugin/kv@0.1.0";
const IF_HTTP: &str = "ravecms:plugin/http@0.1.0";
const IF_DB:   &str = "ravecms:plugin/db@0.1.0";
const IF_SETTINGS: &str = "ravecms:plugin/settings@0.1.0";

/// Build a fully-configured `Linker<PluginStoreData>` for the given `Engine`.
pub fn build_linker(engine: &Engine) -> Result<Linker<PluginStoreData>> {
    let mut linker: Linker<PluginStoreData> = Linker::new(engine);

    // ── WASI (core only; outbound HTTP must go through ravecms:plugin/http) ─
    wasmtime_wasi::p2::add_to_linker_async(&mut linker)
        .context("adding WASI to plugin linker")?;

    // ── ravecms:plugin/kv ───────────────────────────────────────────────────────
    register_kv(&mut linker)?;

    // ── ravecms:plugin/http ─────────────────────────────────────────────────────
    register_http(&mut linker)?;

    // ── ravecms:plugin/db ───────────────────────────────────────────────────────
    register_db(&mut linker)?;

    // ── ravecms:plugin/settings ─────────────────────────────────────────────────
    register_settings(&mut linker)?;

    Ok(linker)
}

// ---------------------------------------------------------------------------
// KV interface
// ---------------------------------------------------------------------------
fn register_kv(linker: &mut Linker<PluginStoreData>) -> Result<()> {
    let mut inst = linker
        .instance(IF_KV)
        .with_context(|| format!("registering {}", IF_KV))?;

    // get: func(key: string) -> option<string>
    inst.func_wrap_async("get", move |store: wasmtime::StoreContextMut<'_, PluginStoreData>, (key,): (String,)| {
        let db = store.data().db.clone();
        let plugin_name = store.data().plugin_name.clone();
        Box::new(async move {
            let result = kv::kv_get(&db, &plugin_name, &key).await.unwrap_or(None);
            Ok((result,))
        })
    }).context("linking kv.get")?;

    // set: func(key: string, value: string) -> result<_, string>
    inst.func_wrap_async("set", move |store: wasmtime::StoreContextMut<'_, PluginStoreData>, (key, value): (String, String)| {
        let db = store.data().db.clone();
        let plugin_name = store.data().plugin_name.clone();
        Box::new(async move {
            let res: Result<(), String> = kv::kv_set(&db, &plugin_name, &key, &value)
                .await
                .map_err(|e| e.to_string());
            Ok((res,))
        })
    }).context("linking kv.set")?;

    // delete: func(key: string) -> result<_, string>
    inst.func_wrap_async("delete", move |store: wasmtime::StoreContextMut<'_, PluginStoreData>, (key,): (String,)| {
        let db = store.data().db.clone();
        let plugin_name = store.data().plugin_name.clone();
        Box::new(async move {
            let res: Result<(), String> = kv::kv_delete(&db, &plugin_name, &key)
                .await
                .map_err(|e| e.to_string());
            Ok((res,))
        })
    }).context("linking kv.delete")?;

    // list-keys: func(prefix: string) -> list<string>
    inst.func_wrap_async("list-keys", move |store: wasmtime::StoreContextMut<'_, PluginStoreData>, (prefix,): (String,)| {
        let db = store.data().db.clone();
        let plugin_name = store.data().plugin_name.clone();
        Box::new(async move {
            let keys = kv::kv_list_keys(&db, &plugin_name, &prefix)
                .await
                .unwrap_or_default();
            Ok((keys,))
        })
    }).context("linking kv.list-keys")?;

    Ok(())
}

// ---------------------------------------------------------------------------
// HTTP interface
// ---------------------------------------------------------------------------
fn register_http(linker: &mut Linker<PluginStoreData>) -> Result<()> {
    let mut inst = linker
        .instance(IF_HTTP)
        .with_context(|| format!("registering {}", IF_HTTP))?;

    // fetch: func(method, url, headers, body) -> result<(u16, headers, body), string>
    inst.func_wrap_async(
        "fetch",
        move |store: wasmtime::StoreContextMut<'_, PluginStoreData>,
              (method, url, headers, body): (String, String, Vec<(String, String)>, Option<String>)| {
            let http_client = store.data().http_client.clone();
            let has_outbound = store.data().permissions.http.iter().any(|p| p == "outbound");
            Box::new(async move {
                if !has_outbound {
                    return Ok((Err::<(u16, Vec<(String, String)>, String), String>(
                        "Plugin missing 'http:outbound' permission".into(),
                    ),));
                }
                let resp = http_host::http_fetch(&http_client, &method, &url, headers, body)
                    .await
                    .map(|r| (r.status, r.headers, r.body))
                    .map_err(|e| e.to_string());
                Ok((resp,))
            })
        },
    ).context("linking http.fetch")?;

    Ok(())
}

// ---------------------------------------------------------------------------
// DB interface
// ---------------------------------------------------------------------------
fn register_db(linker: &mut Linker<PluginStoreData>) -> Result<()> {
    let mut inst = linker
        .instance(IF_DB)
        .with_context(|| format!("registering {}", IF_DB))?;

    // query: func(sql: string, params: list<string>) -> result<string, string>
    inst.func_wrap_async("query", move |store: wasmtime::StoreContextMut<'_, PluginStoreData>, (sql, params): (String, Vec<String>)| {
        let db = store.data().db.clone();
        let plugin_name = store.data().plugin_name.clone();
        Box::new(async move {
            let res = plugin_db::plugin_query(&db, &plugin_name, &sql, &params)
                .await
                .map_err(|e| e.to_string());
            Ok((res,))
        })
    }).context("linking db.query")?;

    // ravecms-query: func(sql: string, params: list<string>) -> result<string, string>
    inst.func_wrap_async("ravecms-query", move |store: wasmtime::StoreContextMut<'_, PluginStoreData>, (sql, params): (String, Vec<String>)| {
        let db = store.data().db.clone();
        let plugin_name = store.data().plugin_name.clone();
        let perms: Vec<String> = store.data().permissions.data.clone();
        Box::new(async move {
            let res = plugin_db::ghost_query(&db, &plugin_name, &sql, &params, &perms)
                .await
                .map_err(|e| e.to_string());
            Ok((res,))
        })
    }).context("linking db.ravecms-query")?;

    Ok(())
}

/// Explicit allowlist of public, non-sensitive site settings readable by plugins.
const PLUGIN_ALLOWED_SETTINGS: &[&str] = &[
    "title",
    "description",
    "logo",
    "icon",
    "cover_image",
    "accent_color",
    "locale",
    "timezone",
    "navigation",
    "secondary_navigation",
    "meta_title",
    "meta_description",
    "facebook",
    "twitter",
    "active_theme",
    "commerce_currency",
    "members_signup_access",
];

// ---------------------------------------------------------------------------
// Settings interface
// ---------------------------------------------------------------------------
fn register_settings(linker: &mut Linker<super::store::PluginStoreData>) -> Result<()> {
    use super::store::PluginStoreData;

    let mut inst = linker
        .instance(IF_SETTINGS)
        .with_context(|| format!("registering {}", IF_SETTINGS))?;

    // get: func(key: string) -> option<string>
    inst.func_wrap_async("get", move |store: wasmtime::StoreContextMut<'_, PluginStoreData>, (key,): (String,)| {
        let settings = store.data().settings.clone();
        let plugin_name = store.data().plugin_name.clone();
        Box::new(async move {
            if !PLUGIN_ALLOWED_SETTINGS.contains(&key.as_str()) {
                tracing::warn!(
                    plugin = %plugin_name,
                    setting_key = %key,
                    "Blocked plugin access to non-allowlisted setting"
                );
                return Ok((None,));
            }
            let result = settings.get_string(&key).await.unwrap_or(None);
            Ok((result,))
        })
    }).context("linking settings.get")?;

    Ok(())
}
