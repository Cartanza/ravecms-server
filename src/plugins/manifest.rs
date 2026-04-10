use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Parsed representation of a plugin's `plugin.toml`.
///
/// Example plugin.toml:
/// ```toml
/// [plugin]
/// name    = "analytics"
/// version = "0.1.0"
///
/// [hooks]
/// sidebar_item     = true
/// post_transform   = true
/// background_jobs  = false
/// priority         = 50        # lower runs first in pipelines; default 100
///
/// [permissions]
/// data = ["posts:read", "members:read"]   # ravecms-query permissions
/// http = ["outbound"]                      # outbound HTTP allowed
///
/// [config]
/// track_bots = false
/// retention_days = 90
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub plugin: PluginInfo,
    #[serde(default)]
    pub hooks: HookConfig,
    #[serde(default)]
    pub permissions: PermissionConfig,
    /// Arbitrary plugin config forwarded as JSON to `plugin::init()`.
    /// Stored as a raw TOML table and converted to JSON for the plugin.
    #[serde(default)]
    pub config: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    /// Machine-readable name. Must be lowercase, alphanumeric + hyphens.
    /// Determines the `plugin_{name}_*` table namespace.
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookConfig {
    /// Plugin renders an admin sidebar item and panel.
    #[serde(default)]
    pub sidebar_item: bool,
    /// Plugin participates in the post_transform pipeline.
    #[serde(default)]
    pub post_transform: bool,
    /// Plugin participates in the product_transform pipeline.
    #[serde(default)]
    pub product_transform: bool,
    /// Plugin registers background/cron jobs.
    #[serde(default)]
    pub background_jobs: bool,
    /// Pipeline priority. Lower numbers run first. Default 100.
    #[serde(default = "HookConfig::default_priority")]
    pub priority: u32,
}

impl HookConfig {
    fn default_priority() -> u32 {
        100
    }
}

impl Default for HookConfig {
    fn default() -> Self {
        Self {
            sidebar_item: false,
            post_transform: false,
            product_transform: false,
            background_jobs: false,
            priority: 100,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PermissionConfig {
    /// Core Ghost tables this plugin may read via `db.ravecms-query()`.
    /// Accepted values: "posts:read", "members:read", "tags:read", "users:read"
    #[serde(default)]
    pub data: Vec<String>,
    /// Outbound HTTP capability. Include `["outbound"]` to enable `http.fetch()`.
    #[serde(default)]
    pub http: Vec<String>,
}

impl PluginManifest {
    /// Parse a `plugin.toml` from the given file path.
    pub fn from_file(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("reading plugin manifest: {}", path.display()))?;
        let manifest: PluginManifest = toml::from_str(&raw)
            .with_context(|| format!("parsing plugin manifest: {}", path.display()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Parse from a raw TOML string (used in tests).
    pub fn from_str(raw: &str) -> Result<Self> {
        let manifest: PluginManifest = toml::from_str(raw).context("parsing plugin manifest")?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Validate that the manifest name follows the allowed character set.
    fn validate(&self) -> Result<()> {
        let name = &self.plugin.name;
        if name.is_empty() {
            anyhow::bail!("Plugin name must not be empty");
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            anyhow::bail!(
                "Plugin name '{}' is invalid: only lowercase letters, digits, and hyphens allowed",
                name
            );
        }
        Ok(())
    }

    /// Returns the table namespace prefix for this plugin: `plugin_{name}_`
    pub fn table_prefix(&self) -> String {
        format!("plugin_{}_", self.plugin.name)
    }

    /// Returns true if the plugin has declared permission to read the given
    /// Ghost data type (e.g. "posts:read").
    pub fn has_data_permission(&self, permission: &str) -> bool {
        self.permissions.data.iter().any(|p| p == permission)
    }

    /// Returns true if outbound HTTP is permitted.
    pub fn http_outbound_allowed(&self) -> bool {
        self.permissions.http.iter().any(|p| p == "outbound")
    }

    /// Returns the config section serialised as a JSON string for passing to
    /// `plugin::init()`.
    pub fn config_json(&self) -> String {
        serde_json::to_string(&self.config).unwrap_or_else(|_| "{}".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_minimal_manifest() {
        let toml = r#"
[plugin]
name = "my-plugin"
version = "0.1.0"
"#;
        let m = PluginManifest::from_str(toml).unwrap();
        assert_eq!(m.plugin.name, "my-plugin");
        assert_eq!(m.table_prefix(), "plugin_my-plugin_");
        assert_eq!(m.hooks.priority, 100);
    }

    #[test]
    fn full_manifest() {
        let toml = r#"
[plugin]
name    = "analytics"
version = "1.2.3"
description = "Page view analytics"

[hooks]
sidebar_item   = true
post_transform = false
priority       = 50

[permissions]
data = ["posts:read", "members:read"]
http = ["outbound"]

[config]
track_bots = false
retention_days = 90
"#;
        let m = PluginManifest::from_str(toml).unwrap();
        assert!(m.hooks.sidebar_item);
        assert_eq!(m.hooks.priority, 50);
        assert!(m.has_data_permission("posts:read"));
        assert!(!m.has_data_permission("users:read"));
        assert!(m.http_outbound_allowed());
    }

    #[test]
    fn invalid_name_rejected() {
        let toml = r#"
[plugin]
name = "My Plugin!"
version = "0.1.0"
"#;
        assert!(PluginManifest::from_str(toml).is_err());
    }
}
