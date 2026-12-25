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
pub const PLUGIN_TABLE_LIMIT_ELEMENTS: usize = 10_000;
/// Maximum epoch ticks before a plugin invocation is interrupted (50 * 100ms = 5s).
pub const PLUGIN_EPOCH_DEADLINE_TICKS: u64 = 50;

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
        let delta = desired.saturating_sub(current);
        let next_total = self.allocated.saturating_add(delta);
        if next_total > PLUGIN_MEMORY_LIMIT_BYTES {
            tracing::warn!(
                "Plugin memory limit exceeded: requested {} bytes cumulative (cap {})",
                next_total,
                PLUGIN_MEMORY_LIMIT_BYTES
            );
            return Ok(false);
        }
        self.allocated = next_total;
        Ok(true)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> Result<bool> {
        if desired > PLUGIN_TABLE_LIMIT_ELEMENTS {
            tracing::warn!(
                "Plugin table limit exceeded: requested {} elements (cap {})",
                desired,
                PLUGIN_TABLE_LIMIT_ELEMENTS
            );
            return Ok(false);
        }
        Ok(true)
    }
}

// ---------------------------------------------------------------------------
// WasiView impl — required by wasmtime_wasi
// ---------------------------------------------------------------------------

impl wasmtime_wasi::WasiView for PluginStoreData {
    fn ctx(&mut self) -> wasmtime_wasi::WasiCtxView<'_> {
        wasmtime_wasi::WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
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

    let data = PluginStoreData {
        wasi,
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
    store.set_epoch_deadline(PLUGIN_EPOCH_DEADLINE_TICKS);

    Ok(store)
}
