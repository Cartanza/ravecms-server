use anyhow::Result;
use reqwest::Client;
use sqlx::mysql::MySqlPool;
use std::sync::Arc;
use tokio::sync::OwnedSemaphorePermit;
use wasmtime::{Engine, Store};
use wasmtime_wasi::WasiCtxBuilder;

use super::manifest::PermissionConfig;
use crate::services::settings_cache::SettingsCache;

/// Per-request resource limits.
/// These are enforced structurally by Wasmtime's `ResourceLimiter`.
pub const PLUGIN_MEMORY_LIMIT_BYTES: usize = 128 * 1024 * 1024; // 128 MB

// ---------------------------------------------------------------------------
// PluginStoreData — host-side context injected into every Store
// ---------------------------------------------------------------------------

/// Host-side state stored inside a Wasmtime `Store`.
///
/// Each plugin invocation creates a fresh `Store` (and therefore fresh linear
/// memory) — there is no state shared between invocations.
///
/// Whenever a host function (kv, http, db) is called from inside WASM, the
/// closure receives `StoreContextMut<PluginStoreData>` and can access all
/// of these fields.
pub struct PluginStoreData {
    // WASI bookkeeping (required by wasmtime_wasi)
    pub wasi: wasmtime_wasi::WasiCtx,
    pub http_ctx: wasmtime_wasi_http::WasiHttpCtx,
    pub table: wasmtime_wasi::ResourceTable,

    // Memory limiter
    pub limits: StoreLimiter,

    // Host context available to all host functions ──────────────────────────
    /// Database pool for KV and DB host functions.
    pub db: MySqlPool,
    /// Shared HTTP client for outbound requests.
    pub http_client: Client,
    /// The name of the currently-executing plugin (namespace enforcement).
    pub plugin_name: String,
    /// Permissions declared in the plugin's plugin.toml.
    pub permissions: PermissionConfig,
    /// Settings cache for reading site settings.
    pub settings: Arc<SettingsCache>,
    /// Holds our slot in the global PluginPool.
    /// Dropped automatically when the Store is dropped.
    pub _permit: OwnedSemaphorePermit,
}

// ---------------------------------------------------------------------------
// ResourceLimiter — enforces the 32 MB per-plugin memory cap
// ---------------------------------------------------------------------------

pub struct StoreLimiter {
    allocated: usize,
}

impl StoreLimiter {
    pub fn new() -> Self {
        Self { allocated: 0 }
    }
}

impl Default for StoreLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl wasmtime::ResourceLimiter for StoreLimiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> Result<bool> {
        if desired > PLUGIN_MEMORY_LIMIT_BYTES {
            tracing::warn!(
                "Plugin memory limit exceeded: requested {} bytes (cap {})",
                desired,
                PLUGIN_MEMORY_LIMIT_BYTES
            );
            return Ok(false);
        }
        self.allocated = desired;
        let _ = current;
        Ok(true)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        _desired: usize,
        _maximum: Option<usize>,
    ) -> Result<bool> {
        Ok(true)
    }
}

// ---------------------------------------------------------------------------
// WasiView impl — required by wasmtime_wasi
// ---------------------------------------------------------------------------

impl wasmtime_wasi::WasiView for PluginStoreData {
    fn ctx(&mut self) -> &mut wasmtime_wasi::WasiCtx {
        &mut self.wasi
    }
    fn table(&mut self) -> &mut wasmtime_wasi::ResourceTable {
        &mut self.table
    }
}

impl wasmtime_wasi_http::WasiHttpView for PluginStoreData {
    fn ctx(&mut self) -> &mut wasmtime_wasi_http::WasiHttpCtx {
        &mut self.http_ctx
    }
    fn table(&mut self) -> &mut wasmtime_wasi::ResourceTable {
        &mut self.table
    }
}

// ---------------------------------------------------------------------------
// build_store — factory used by PluginManager per invocation
// ---------------------------------------------------------------------------

/// Build a fresh `Store<PluginStoreData>` for a single plugin invocation.
pub fn build_store(
    engine: &Engine,
    db: MySqlPool,
    http_client: Client,
    plugin_name: String,
    permissions: PermissionConfig,
    settings: Arc<SettingsCache>,
    permit: OwnedSemaphorePermit,
) -> Result<Store<PluginStoreData>> {
    let table = wasmtime_wasi::ResourceTable::new();
    let wasi = WasiCtxBuilder::new().inherit_stderr().build();
    let http_ctx = wasmtime_wasi_http::WasiHttpCtx::new();

    let data = PluginStoreData {
        wasi,
        http_ctx,
        table,
        limits: StoreLimiter::new(),
        db,
        http_client,
        plugin_name,
        permissions,
        settings,
        _permit: permit,
    };

    let mut store = Store::new(engine, data);
    store.limiter(|state| &mut state.limits);

    Ok(store)
}
