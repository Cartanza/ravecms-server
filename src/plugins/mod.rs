/// Ghost Plugin System
///
/// Architecture:
/// - `manifest`    — parses plugin.toml files
/// - `manager`     — owns the shared Engine + Linker, handles AOT compilation
/// - `store`       — per-request Wasmtime Store with enforced resource limits
/// - `linker`      — builds the Component Model Linker with all host functions
/// - `kv`          — KV host functions (backed by `plugin_kv` MySQL table)
/// - `http_host`   — outbound HTTP host functions (reqwest, capability-gated)
/// - `db`          — SQL host functions with AST-level namespace enforcement
/// - `migrations`  — runs plugin migration SQL files on install
/// - `pool`        — global semaphore for total concurrent plugin memory cap

pub mod db;
pub mod http_host;
pub mod jobs;
pub mod kv;
pub mod linker;
pub mod manager;
pub mod manifest;
pub mod migrations;
pub mod pool;
pub mod store;
pub mod watcher;

pub use manager::PluginManager;
