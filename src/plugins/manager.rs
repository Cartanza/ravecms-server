use anyhow::{Context, Result};
use reqwest::Client;
use sqlx::mysql::MySqlPool;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::sync::RwLock;
use wasmtime::{Engine, component::{Component, Linker}};

use super::{linker as plugin_linker, manifest::PluginManifest, pool::PluginPool, store};
use crate::services::settings_cache::SettingsCache;

// ---------------------------------------------------------------------------
// LoadedPlugin
// ---------------------------------------------------------------------------

/// An AOT-compiled plugin ready for instantiation.
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    /// AOT-compiled Component. Instantiation is fast after first compile.
    pub component: Component,
    /// Path to the plugin directory (migrations, assets).
    pub plugin_dir: PathBuf,
}

pub struct PluginMetrics {
    pub loaded_count: usize,
    pub used_slots: usize,
    pub total_slots: usize,
}

// ---------------------------------------------------------------------------
// PluginManager
// ---------------------------------------------------------------------------

/// The central plugin registry.
///
/// Shared via `Arc<PluginManager>` in `AppState`. All mutable state (the
/// plugin map) is protected by a `RwLock` for concurrent reads.
pub struct PluginManager {
    /// When true, no Wasmtime Engine or Linker is created and all operations
    /// are no-ops.  Set via `DISABLE_PLUGINS=true`.
    disabled: bool,

    /// Loaded, compiled plugins keyed by their `plugin.name`.
    plugins: RwLock<HashMap<String, Arc<LoadedPlugin>>>,

    /// Shared Engine (async + component model). `None` when disabled.
    engine: Option<RwLock<Option<Arc<Engine>>>>,

    /// Pre-built Linker with all host functions registered. `None` when disabled.
    linker: Option<RwLock<Option<Arc<Linker<store::PluginStoreData>>>>>,

    /// HTTP client for outbound plugin requests (initialized lazily on first plugin invocation
    /// so containers without plugins never load the TLS root CA bundle into RAM).
    http_client: OnceLock<Client>,

    /// Global memory / concurrency pool.
    pool: Arc<PluginPool>,

    /// Settings cache for reading site settings.
    settings: Arc<SettingsCache>,
}

impl PluginManager {
    fn build_http_client() -> Client {
        Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| Client::new())
    }

    fn http_client(&self) -> Client {
        self.http_client.get_or_init(Self::build_http_client).clone()
    }

    /// Create a fully-enabled manager. Wasmtime Engine and Linker will be initialized lazily.
    pub fn new(settings: Arc<SettingsCache>) -> Result<Self> {
        Ok(Self {
            disabled: false,
            plugins: RwLock::new(HashMap::new()),
            engine: Some(RwLock::new(None)),
            linker: Some(RwLock::new(None)),
            http_client: OnceLock::new(),
            pool: Arc::new(PluginPool::from_env()),
            settings,
        })
    }

    /// Create a disabled no-op manager. No Wasmtime Engine or TLS client is created,
    /// saving ~15-20 MB of resident memory. All operations return empty results.
    pub fn new_disabled(settings: Arc<SettingsCache>) -> Self {
        tracing::info!("Plugin system disabled — Wasmtime Engine and plugin HTTP client will NOT be initialised.");
        Self {
            disabled: true,
            plugins: RwLock::new(HashMap::new()),
            engine: None,
            linker: None,
            http_client: OnceLock::new(),
            pool: Arc::new(PluginPool::from_env()),
            settings,
        }
    }

    async fn ensure_initialized(&self) -> Result<()> {
        if self.disabled {
            anyhow::bail!("Plugin system is disabled");
        }

        let engine_lock = self.engine.as_ref().expect("engine lock present");

        // Try a quick read lock
        {
            let r = engine_lock.read().await;
            if r.is_some() {
                return Ok(());
            }
        }

        // Acquire write lock to initialize
        let mut engine_guard = engine_lock.write().await;
        if engine_guard.is_none() {
            tracing::info!("Initializing Wasmtime Engine and Linker (lazy)...");
            let mut config = wasmtime::Config::new();
            config.wasm_component_model(true);
            config.async_support(true);
            config.epoch_interruption(true);
            let engine = Arc::new(Engine::new(&config).context("creating plugin Engine")?);

            // Background epoch ticker so runaway/infinite-loop WASM plugins are interrupted
            let tick_engine = Arc::downgrade(&engine);
            tokio::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_millis(100));
                loop {
                    interval.tick().await;
                    match tick_engine.upgrade() {
                        Some(eng) => eng.increment_epoch(),
                        None => break,
                    }
                }
            });

            let linker = Arc::new(
                plugin_linker::build_linker(&engine).context("building plugin Linker")?
            );

            *engine_guard = Some(engine);

            let linker_lock = self.linker.as_ref().expect("linker lock present");
            let mut linker_guard = linker_lock.write().await;
            *linker_guard = Some(linker);
        }

        Ok(())
    }

    async fn get_engine(&self) -> Result<Arc<Engine>> {
        self.ensure_initialized().await?;
        let lock = self.engine.as_ref().expect("engine lock present").read().await;
        lock.clone().context("Engine missing after initialization")
    }

    async fn get_linker(&self) -> Result<Arc<Linker<store::PluginStoreData>>> {
        self.ensure_initialized().await?;
        let lock = self.linker.as_ref().expect("linker lock present").read().await;
        lock.clone().context("Linker missing after initialization")
    }

    /// Returns true if the plugin system is disabled.
    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    // ── Loading ───────────────────────────────────────────────────────────────

    /// Scan `plugins_dir` for sub-directories containing `plugin.toml` +
    /// `plugin.wasm`, compile them, and register them.
    pub async fn load_all(&self, plugins_dir: &Path) -> Result<()> {
        if self.disabled { return Ok(()); }
        if !plugins_dir.exists() {
            tracing::info!("Plugin directory {:?} does not exist — no plugins loaded.", plugins_dir);
            return Ok(());
        }

        let mut entries = tokio::fs::read_dir(plugins_dir)
            .await
            .with_context(|| format!("reading plugin directory {:?}", plugins_dir))?;

        while let Some(entry) = entries.next_entry().await? {
            let dir = entry.path();
            if !dir.is_dir() { continue; }

            let toml_path = dir.join("plugin.toml");
            let wasm_path = dir.join("plugin.wasm");

            if !toml_path.exists() || !wasm_path.exists() {
                tracing::debug!("Skipping {:?}: missing plugin.toml or plugin.wasm", dir);
                continue;
            }

            match self.compile_plugin(&dir, &toml_path, &wasm_path).await {
                Ok(lp) => {
                    let name = lp.manifest.plugin.name.clone();
                    tracing::info!("Loaded plugin '{}' v{}", name, lp.manifest.plugin.version);
                    let mut guard = self.plugins.write().await;
                    guard.insert(name, Arc::new(lp));
                }
                Err(e) => {
                    tracing::error!("Failed to load plugin at {:?}: {:?}", dir, e);
                }
            }
        }

        Ok(())
    }

    /// Compile a single plugin from disk.
    async fn compile_plugin(
        &self,
        plugin_dir: &Path,
        toml_path: &Path,
        wasm_path: &Path,
    ) -> Result<LoadedPlugin> {
        let manifest = PluginManifest::from_file(toml_path)?;

        let wasm_bytes = tokio::fs::read(wasm_path)
            .await
            .with_context(|| format!("reading {:?}", wasm_path))?;

        let engine = self.get_engine().await?;
        let engine_clone = engine.clone();
        let plugin_name = manifest.plugin.name.clone();
        let wasm_path_owned = wasm_path.to_path_buf();
        let component = tokio::task::spawn_blocking(move || {
            Component::from_binary(&engine_clone, &wasm_bytes)
        })
        .await
        .context("WASM compilation task panicked")?
        .with_context(|| {
            format!(
                "AOT-compiling plugin '{}' from {:?}",
                plugin_name, wasm_path_owned
            )
        })?;

        Ok(LoadedPlugin {
            manifest,
            component,
            plugin_dir: plugin_dir.to_owned(),
        })
    }

    /// Hot-reload a single plugin.
    pub async fn reload_plugin(&self, name: &str, plugins_dir: &Path) -> Result<()> {
        if self.disabled { anyhow::bail!("Plugin system is disabled"); }
        if name.is_empty()
            || name.len() > 100
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            anyhow::bail!("Invalid plugin name '{}'", name);
        }

        let dir = plugins_dir.join(name);
        let canon_root = std::fs::canonicalize(plugins_dir)
            .with_context(|| format!("canonicalizing plugins dir {:?}", plugins_dir))?;
        let canon_dir = std::fs::canonicalize(&dir)
            .with_context(|| format!("canonicalizing plugin dir {:?}", dir))?;
        if !canon_dir.starts_with(&canon_root) || canon_dir == canon_root {
            anyhow::bail!("Plugin path escapes plugins directory");
        }

        let new_plugin = self
            .compile_plugin(&canon_dir, &canon_dir.join("plugin.toml"), &canon_dir.join("plugin.wasm"))
            .await
            .with_context(|| format!("hot-reloading plugin '{}'", name))?;

        let manifest_name = new_plugin.manifest.plugin.name.clone();
        self.plugins.write().await.insert(manifest_name.clone(), Arc::new(new_plugin));
        tracing::info!("Hot-reloaded plugin '{}' (component swap)", manifest_name);
        Ok(())
    }

    /// Full system reload: creates a fresh Engine and Linker, 
    /// then recompiles every plugin. Existing invocations using the old
    /// Engine/Linker complete normally.
    pub async fn full_reload(&self, plugins_dir: &Path) -> Result<()> {
        if self.disabled { anyhow::bail!("Plugin system is disabled"); }
        tracing::info!("Starting full plugin system reload (Engine swap)...");
        
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        config.async_support(true);
        config.epoch_interruption(true);
        let new_engine = Arc::new(Engine::new(&config)?);
        let tick_engine = Arc::downgrade(&new_engine);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_millis(100));
            loop {
                interval.tick().await;
                match tick_engine.upgrade() {
                    Some(eng) => eng.increment_epoch(),
                    None => break,
                }
            }
        });
        let new_linker = Arc::new(plugin_linker::build_linker(&new_engine)?);

        // We must recompile all plugins against the NEW engine
        let mut new_plugins = HashMap::new();
        let plugin_names: Vec<String> = self.plugins.read().await.keys().cloned().collect();

        for name in plugin_names {
            let dir = plugins_dir.join(&name);
            let toml_path = dir.join("plugin.toml");
            let wasm_path = dir.join("plugin.wasm");

            if !tokio::fs::try_exists(&toml_path).await.unwrap_or(false)
                || !tokio::fs::try_exists(&wasm_path).await.unwrap_or(false)
            {
                continue;
            }

            let manifest = PluginManifest::from_file(&toml_path)?;
            let wasm_bytes = tokio::fs::read(&wasm_path).await?;
            let eng = new_engine.clone();
            let component = tokio::task::spawn_blocking(move || {
                Component::from_binary(&eng, &wasm_bytes)
            })
            .await
            .context("WASM compilation task panicked")??;
            
            new_plugins.insert(name, Arc::new(LoadedPlugin {
                manifest,
                component,
                plugin_dir: dir,
            }));
        }

        // Swap everything atomically
        {
            let mut p_guard = self.plugins.write().await;
            let mut e_guard = self.engine.as_ref().expect("engine present").write().await;
            let mut l_guard = self.linker.as_ref().expect("linker present").write().await;
            
            *p_guard = new_plugins;
            *e_guard = Some(new_engine);
            *l_guard = Some(new_linker);
        }

        tracing::info!("Full plugin system reload complete. Engine swapped.");
        Ok(())
    }

    /// Unload a plugin from the registry.
    pub async fn unload_plugin(&self, name: &str) {
        self.plugins.write().await.remove(name);
        tracing::info!("Unloaded plugin '{}'", name);
    }

    // ── Registry queries ──────────────────────────────────────────────────────

    pub async fn metrics(&self) -> PluginMetrics {
        let loaded = self.plugins.read().await.len();
        let total = self.pool.size();
        let available = self.pool.available_permits();
        
        PluginMetrics {
            loaded_count: loaded,
            used_slots: total.saturating_sub(available),
            total_slots: total,
        }
    }

    pub async fn get(&self, name: &str) -> Option<Arc<LoadedPlugin>> {
        self.plugins.read().await.get(name).cloned()
    }

    /// All plugins sorted ascending by hook priority (lower = runs first).
    pub async fn all_sorted_by_priority(&self) -> Vec<Arc<LoadedPlugin>> {
        let guard = self.plugins.read().await;
        let mut v: Vec<_> = guard.values().cloned().collect();
        v.sort_by_key(|p| p.manifest.hooks.priority);
        v
    }

    /// Plugins that have a given hook registered, sorted by priority.
    pub async fn plugins_with_hook(&self, hook: &str) -> Vec<Arc<LoadedPlugin>> {
        self.all_sorted_by_priority()
            .await
            .into_iter()
            .filter(|p| match hook {
                "sidebar_item"   => p.manifest.hooks.sidebar_item,
                "post_transform" => p.manifest.hooks.post_transform,
                "product_transform" => p.manifest.hooks.product_transform,
                "background_jobs"=> p.manifest.hooks.background_jobs,
                _ => false,
            })
            .collect()
    }

    // ── Invocation helpers ────────────────────────────────────────────────────

    /// Build a fresh store for one plugin invocation.
    async fn make_store(&self, lp: &LoadedPlugin, db: &MySqlPool) -> Result<wasmtime::Store<store::PluginStoreData>> {
        if self.disabled { anyhow::bail!("Plugin system is disabled"); }
        let permit = self.pool.acquire().await?;
        let engine = self.get_engine().await?;
        store::build_store(
            &engine,
            db.clone(),
            self.http_client(),
            lp.manifest.plugin.name.clone(),
            lp.manifest.permissions.clone(),
            self.settings.clone(),
            permit,
        )
    }

    /// Call a plugin's `render-admin-panel` export.
    ///
    /// Returns the HTML fragment to be wrapped by the admin bridge.
    /// Returns an empty string if the plugin is not loaded or not a sidebar plugin.
    pub async fn invoke_render_admin_panel(
        &self,
        plugin_name: &str,
        page_id: &str,
        db: &MySqlPool,
    ) -> Result<String> {
        let lp = self.get(plugin_name).await
            .with_context(|| format!("plugin '{}' not found", plugin_name))?;

        if !lp.manifest.hooks.sidebar_item {
            anyhow::bail!("Plugin '{}' does not register the sidebar_item hook", plugin_name);
        }

        let mut store = self.make_store(&lp, db).await?;
        let linker = self.get_linker().await?;
        let instance = linker
            .instantiate_async(&mut store, &lp.component)
            .await
            .with_context(|| format!("instantiating plugin '{}'", plugin_name))?;

        // Find and call the `render-admin-panel` export.
        // The Component Model exports are addressed by name within the `plugin` interface.
        let render_fn = instance
            .get_func(&mut store, "render-admin-panel")
            .with_context(|| format!("plugin '{}' is missing render-admin-panel export", plugin_name))?;

        let page_id_val = wasmtime::component::Val::String(page_id.to_string());
        let mut results = vec![wasmtime::component::Val::Bool(false)]; // placeholder, type resolved at runtime

        render_fn
            .call_async(&mut store, &[page_id_val], &mut results)
            .await
            .with_context(|| format!("calling render-admin-panel on plugin '{}'", plugin_name))?;

        // Result is result<string, string> → unwrap
        match results.into_iter().next() {
            Some(wasmtime::component::Val::Result(Ok(Some(inner)))) => {
                if let wasmtime::component::Val::String(s) = *inner {
                    Ok(s)
                } else {
                    Ok(String::new())
                }
            }
            Some(wasmtime::component::Val::Result(Err(Some(err)))) => {
                if let wasmtime::component::Val::String(e) = *err {
                    anyhow::bail!("Plugin '{}' render-admin-panel error: {}", plugin_name, e);
                }
                anyhow::bail!("Plugin '{}' render-admin-panel returned an error", plugin_name);
            }
            _ => Ok(String::new()),
        }
    }

    /// Run the transform pipeline across all registered plugins for a given hook
    /// in priority order. Each plugin receives the output of the previous.
    /// 
    /// `hook` should be "post_transform" or "product_transform"
    pub async fn invoke_transform_pipeline(&self, hook: &str, html: String, db: &MySqlPool) -> Result<String> {
        let plugins = self.plugins_with_hook(hook).await;
        let mut current = html;

        for lp in &plugins {
            match self.run_transform(hook, &lp, &current, db).await {
                Ok(transformed) => current = transformed,
                Err(e) => {
                    tracing::error!(
                        "Plugin '{}' {} failed (skipping): {:?}",
                        lp.manifest.plugin.name, hook, e
                    );
                }
            }
        }

        Ok(current)
    }

    /// Run the post_transform pipeline (backward compatible).
    pub async fn invoke_post_transform_pipeline(&self, html: String, db: &MySqlPool) -> Result<String> {
        self.invoke_transform_pipeline("post_transform", html, db).await
    }

    /// Run the product_transform pipeline.
    pub async fn invoke_product_transform_pipeline(&self, html: String, db: &MySqlPool) -> Result<String> {
        self.invoke_transform_pipeline("product_transform", html, db).await
    }

    async fn run_transform(&self, hook: &str, lp: &LoadedPlugin, html: &str, db: &MySqlPool) -> Result<String> {
        let mut store = self.make_store(lp, db).await?;
        let linker = self.get_linker().await?;
        let instance = linker
            .instantiate_async(&mut store, &lp.component)
            .await?;

        // Map hook name to export function name
        let export_name = match hook {
            "post_transform" => "transform-post-content",
            "product_transform" => "transform-product-content",
            _ => "transform-post-content",
        };

        let transform_fn = instance
            .get_func(&mut store, export_name)
            .with_context(|| format!(
                "plugin '{}' missing {} export",
                lp.manifest.plugin.name, export_name
            ))?;

        let html_val = wasmtime::component::Val::String(html.to_string());
        let mut results = vec![wasmtime::component::Val::Bool(false)];

        transform_fn
            .call_async(&mut store, &[html_val], &mut results)
            .await?;

        match results.into_iter().next() {
            Some(wasmtime::component::Val::Result(Ok(Some(inner)))) => {
                if let wasmtime::component::Val::String(s) = *inner {
                    return Ok(s);
                }
                Ok(html.to_string())
            }
            Some(wasmtime::component::Val::Result(Err(Some(err)))) => {
                if let wasmtime::component::Val::String(e) = *err {
                    anyhow::bail!("{}", e);
                }
                anyhow::bail!("Plugin transform error");
            }
            _ => Ok(html.to_string()),
        }
    }

    /// Call a plugin's `validate` export with a JSON payload.
    /// Returns an empty string on success or an error HTML fragment on failure.
    pub async fn invoke_validate(
        &self,
        plugin_name: &str,
        payload: &str,
        db: &MySqlPool,
    ) -> Result<String> {
        let lp = self.get(plugin_name).await
            .with_context(|| format!("plugin '{}' not found", plugin_name))?;

        let mut store = self.make_store(&lp, db).await?;
        let linker = self.get_linker().await?;
        let instance = linker
            .instantiate_async(&mut store, &lp.component)
            .await?;

        let validate_fn = instance
            .get_func(&mut store, "validate")
            .with_context(|| format!("plugin '{}' missing validate export", plugin_name))?;

        let payload_val = wasmtime::component::Val::String(payload.to_string());
        let mut results = vec![wasmtime::component::Val::Bool(false)];

        validate_fn
            .call_async(&mut store, &[payload_val], &mut results)
            .await?;

        match results.into_iter().next() {
            Some(wasmtime::component::Val::Result(Ok(_))) => Ok(String::new()),
            Some(wasmtime::component::Val::Result(Err(Some(inner)))) => {
                if let wasmtime::component::Val::String(e) = *inner {
                    return Ok(e); // return error HTML fragment
                }
                Ok(String::new())
            }
            _ => Ok(String::new()),
        }
    }

    /// Call a plugin's `run-background-job` export.
    pub async fn invoke_background_job(
        &self,
        plugin_name: &str,
        job_id: &str,
        db: &MySqlPool,
    ) -> Result<()> {
        let lp = self.get(plugin_name).await
            .with_context(|| format!("plugin '{}' not found", plugin_name))?;

        let mut store = self.make_store(&lp, db).await?;
        let linker = self.get_linker().await?;
        let instance = linker
            .instantiate_async(&mut store, &lp.component)
            .await?;

        let job_fn = instance
            .get_func(&mut store, "run-background-job")
            .with_context(|| format!("plugin '{}' missing run-background-job export", plugin_name))?;

        let job_id_val = wasmtime::component::Val::String(job_id.to_string());
        let mut results = vec![wasmtime::component::Val::Bool(false)];

        job_fn
            .call_async(&mut store, &[job_id_val], &mut results)
            .await?;

        match results.into_iter().next() {
            Some(wasmtime::component::Val::Result(Ok(_))) => Ok(()),
            Some(wasmtime::component::Val::Result(Err(Some(inner)))) => {
                if let wasmtime::component::Val::String(e) = *inner {
                    anyhow::bail!("Job failed: {}", e);
                }
                anyhow::bail!("Job failed with unknown error");
            }
            _ => Ok(()),
        }
    }

    /// Call a plugin's `headless-api` export.
    pub async fn invoke_headless_api(
        &self,
        plugin_name: &str,
        path: &str,
        body: &str,
        ip: &str,
        db: &MySqlPool,
    ) -> Result<String> {
        let lp = self.get(plugin_name).await
            .with_context(|| format!("plugin '{}' not found", plugin_name))?;

        let mut store = self.make_store(&lp, db).await?;
        let linker = self.get_linker().await?;
        let instance = linker
            .instantiate_async(&mut store, &lp.component)
            .await?;

        let headless_fn = instance
            .get_func(&mut store, "headless-api")
            .with_context(|| format!("plugin '{}' missing headless-api export", plugin_name))?;

        let path_val = wasmtime::component::Val::String(path.to_string());
        let body_val = wasmtime::component::Val::String(body.to_string());
        let ip_val = wasmtime::component::Val::String(ip.to_string());
        let mut results = vec![wasmtime::component::Val::Bool(false)];

        headless_fn
            .call_async(&mut store, &[path_val, body_val, ip_val], &mut results)
            .await?;

        match results.into_iter().next() {
            Some(wasmtime::component::Val::Result(Ok(Some(inner)))) => {
                if let wasmtime::component::Val::String(s) = *inner {
                    Ok(s)
                } else {
                    Ok(String::new())
                }
            }
            Some(wasmtime::component::Val::Result(Err(Some(err)))) => {
                if let wasmtime::component::Val::String(e) = *err {
                    anyhow::bail!("{}", e);
                }
                anyhow::bail!("Headless API error");
            }
            _ => Ok(String::new()),
        }
    }
}

impl Default for PluginManager {
    fn default() -> Self {
        panic!("PluginManager::new(settings) must be called explicitly")
    }
}
