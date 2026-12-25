//! Settings cache service.
//! 
//! In-memory cache for site settings with async loading.
//! Provides fast access to settings without repeated database queries.

use sqlx::mysql::MySqlPool;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::models::Setting;

pub type SettingsResult<T> = Result<T, String>;

pub fn is_sensitive_template_setting(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    matches!(
        k.as_str(),
        "stripe_secret_key"
            | "stripe_connect_secret_key"
            | "members_stripe_webhook_secret"
            | "theme_session_secret"
            | "admin_session_secret"
            | "ghost_private_key"
            | "members_private_key"
            | "members_email_auth_secret"
            | "smtp_pass"
            | "mailgun_api_key"
            | "openai_api_key"
            | "printify_api_token"
            | "printify_webhook_secret"
            | "printful_api_token"
            | "printful_webhook_secret"
            | "password"
            | "commerce_password"
            | "db_hash"
    ) || k.ends_with("_secret")
        || k.ends_with("_secret_key")
        || k.ends_with("_private_key")
        || k.ends_with("_api_token")
}

struct SettingsSnapshot {
    raw: HashMap<String, Setting>,
    all_strings: serde_json::Value,
    public_settings: serde_json::Value,
    all_typed: serde_json::Value,
    by_group: HashMap<String, serde_json::Value>,
    public_site: serde_json::Value,
    internal_site: serde_json::Value,
    public_commerce: serde_json::Value,
}

impl SettingsSnapshot {
    fn empty() -> Self {
        Self {
            raw: HashMap::new(),
            all_strings: serde_json::Value::Object(serde_json::Map::new()),
            public_settings: serde_json::Value::Object(serde_json::Map::new()),
            all_typed: serde_json::Value::Object(serde_json::Map::new()),
            by_group: HashMap::new(),
            public_site: serde_json::Value::Object(serde_json::Map::new()),
            internal_site: serde_json::Value::Object(serde_json::Map::new()),
            public_commerce: serde_json::Value::Object(serde_json::Map::new()),
        }
    }

    fn parse_typed(setting: &Setting, value: &str) -> serde_json::Value {
        match setting.r#type.as_str() {
            "array" | "object" => serde_json::from_str(value)
                .unwrap_or_else(|_| serde_json::Value::String(value.to_string())),
            "boolean" => {
                let lower = value.to_lowercase();
                serde_json::Value::Bool(lower == "true" || lower == "1" || lower == "yes")
            }
            "number" => {
                if let Ok(i) = value.parse::<i64>() {
                    serde_json::Value::Number(i.into())
                } else if let Ok(f) = value.parse::<f64>() {
                    serde_json::Number::from_f64(f)
                        .map(serde_json::Value::Number)
                        .unwrap_or_else(|| serde_json::Value::String(value.to_string()))
                } else {
                    serde_json::Value::String(value.to_string())
                }
            }
            _ => serde_json::Value::String(value.to_string()),
        }
    }

    fn build_site_object(
        groups: &HashMap<String, serde_json::Map<String, serde_json::Value>>,
        content_api_key: Option<&str>,
        is_internal: bool,
    ) -> serde_json::Value {
        let ghost_url = crate::helpers::get_site_url();
        let base_site_url = ghost_url.trim_end_matches('/');

        let mut map = groups.get("site").cloned().unwrap_or_default();
        map.insert("url".to_string(), serde_json::Value::String(ghost_url.clone()));

        for k in ["logo", "icon", "cover_image"] {
            if let Some(path) = map.get(k).and_then(|v| v.as_str()) {
                if !path.is_empty() {
                    let mut clean_url = path.replace("__GHOST_URL__", base_site_url);
                    if let Some(pos) = clean_url.find("/content/images/") {
                        clean_url = format!("{}{}", base_site_url, &clean_url[pos..]);
                    } else if !clean_url.starts_with("http://") && !clean_url.starts_with("https://") {
                        clean_url = format!("{}/{}", base_site_url, clean_url.trim_start_matches('/'));
                    }
                    map.insert(k.to_string(), serde_json::Value::String(clean_url));
                }
            }
        }

        for group_name in ["commerce", "members"] {
            if let Some(g) = groups.get(group_name) {
                for (k, v) in g {
                    if is_internal || !is_sensitive_template_setting(k) {
                        map.insert(k.clone(), v.clone());
                    }
                }
            }
        }

        if is_internal {
            for group_name in ["private", "email"] {
                if let Some(g) = groups.get(group_name) {
                    for (k, v) in g {
                        if !is_sensitive_template_setting(k) {
                            map.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
        } else if let Some(private_map) = groups.get("private") {
            if let Some(is_priv) = private_map.get("is_private") {
                map.insert("is_private".to_string(), is_priv.clone());
            }
        }

        for group_name in ["analytics", "comments", "announcement", "editor"] {
            if let Some(g) = groups.get(group_name) {
                for (k, v) in g {
                    map.insert(k.clone(), v.clone());
                }
            }
        }

        if let Some(key) = content_api_key {
            map.insert(
                "content_api_key".to_string(),
                serde_json::Value::String(key.to_string()),
            );
        }

        let signup_access = map
            .get("members_signup_access")
            .and_then(|v| v.as_str())
            .unwrap_or("none");
        let members_enabled = signup_access != "none";
        let members_invite_only = signup_access == "invite";

        map.insert(
            "members_enabled".to_string(),
            serde_json::Value::Bool(members_enabled),
        );
        map.insert(
            "members_invite_only".to_string(),
            serde_json::Value::Bool(members_invite_only),
        );

        if !map.contains_key("stripe_publishable_key") {
            if let Ok(key) = std::env::var("stripe_publishable_key") {
                map.insert(
                    "stripe_publishable_key".to_string(),
                    serde_json::Value::String(key),
                );
            }
        }

        serde_json::Value::Object(map)
    }

    fn from_rows(
        rows: Vec<Setting>,
        cartanza_rows: Vec<Setting>,
        content_api_key: Option<String>,
    ) -> Self {
        let mut raw = HashMap::with_capacity(rows.len() + cartanza_rows.len());
        for setting in rows {
            raw.insert(setting.key.clone(), setting);
        }
        for setting in cartanza_rows {
            raw.insert(setting.key.clone(), setting);
        }

        let mut all_strings_map = serde_json::Map::with_capacity(raw.len());
        let mut public_settings_map = serde_json::Map::with_capacity(raw.len());
        let mut all_typed_map = serde_json::Map::with_capacity(raw.len());
        let mut groups: HashMap<String, serde_json::Map<String, serde_json::Value>> =
            HashMap::new();

        for setting in raw.values() {
            if let Some(value) = &setting.value {
                let str_val = serde_json::Value::String(value.clone());
                all_strings_map.insert(setting.key.clone(), str_val.clone());
                if !is_sensitive_template_setting(&setting.key) {
                    public_settings_map.insert(setting.key.clone(), str_val);
                }
                let typed = Self::parse_typed(setting, value);
                all_typed_map.insert(setting.key.clone(), typed.clone());
                groups
                    .entry(setting.group.clone())
                    .or_default()
                    .insert(setting.key.clone(), typed);
            }
        }

        let public_site = Self::build_site_object(&groups, content_api_key.as_deref(), false);
        let internal_site = Self::build_site_object(&groups, content_api_key.as_deref(), true);

        let mut public_commerce_map = serde_json::Map::new();
        if let Some(c) = groups.get("commerce") {
            for (k, v) in c {
                if !is_sensitive_template_setting(k) {
                    public_commerce_map.insert(k.clone(), v.clone());
                }
            }
        }

        let by_group = groups
            .into_iter()
            .map(|(k, m)| (k, serde_json::Value::Object(m)))
            .collect();

        Self {
            raw,
            all_strings: serde_json::Value::Object(all_strings_map),
            public_settings: serde_json::Value::Object(public_settings_map),
            all_typed: serde_json::Value::Object(all_typed_map),
            by_group,
            public_site,
            internal_site,
            public_commerce: serde_json::Value::Object(public_commerce_map),
        }
    }
}

pub struct SettingsCache {
    pool: MySqlPool,
    snapshot: Arc<RwLock<SettingsSnapshot>>,
}

impl SettingsCache {
    pub fn new(pool: MySqlPool) -> Self {
        SettingsCache {
            pool,
            snapshot: Arc::new(RwLock::new(SettingsSnapshot::empty())),
        }
    }

    pub async fn load_settings(&self) -> SettingsResult<()> {
        let rows_fut = async {
            sqlx::query_as::<_, Setting>(
                "SELECT id, `group`, `key`, value, type, flags FROM settings",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| format!("Failed to load settings: {}", e))
        };

        let cartanza_fut = async {
            sqlx::query_as::<_, Setting>(
                "SELECT id, `group`, `key`, value, type, CAST(NULL AS CHAR) as flags FROM cartanza_settings",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| format!("Failed to load cartanza_settings: {}", e))
        };

        let api_key_fut = async {
            Ok::<Option<String>, String>(
                sqlx::query_scalar::<_, String>(
                    "SELECT secret FROM api_keys WHERE type = 'content' AND integration_id IN (SELECT id FROM integrations WHERE slug = 'ghost-internal-frontend') LIMIT 1",
                )
                .fetch_optional(&self.pool)
                .await
                .ok()
                .flatten(),
            )
        };

        let (rows, cartanza_rows, content_api_key) =
            tokio::try_join!(rows_fut, cartanza_fut, api_key_fut)?;

        // Pre-compute all group, site, & typed JSON snapshots outside the write lock
        let new_snapshot = SettingsSnapshot::from_rows(rows, cartanza_rows, content_api_key);
        let mut guard = self.snapshot.write().await;
        *guard = new_snapshot;

        Ok(())
    }

    /// Returns pre-computed `(site, settings, commerce)` for template rendering in a single read lock.
    pub async fn get_render_bundle(
        &self,
        is_internal: bool,
    ) -> (serde_json::Value, serde_json::Value, serde_json::Value) {
        let snap = self.snapshot.read().await;
        if is_internal {
            (
                snap.internal_site.clone(),
                snap.all_strings.clone(),
                snap.by_group
                    .get("commerce")
                    .cloned()
                    .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())),
            )
        } else {
            (
                snap.public_site.clone(),
                snap.public_settings.clone(),
                snap.public_commerce.clone(),
            )
        }
    }

    pub async fn get_string(&self, key: &str) -> SettingsResult<Option<String>> {
        let snap = self.snapshot.read().await;
        if let Some(setting) = snap.raw.get(key) {
            return Ok(setting.value.clone());
        }
        Ok(None)
    }

    pub async fn get_bool(&self, key: &str) -> SettingsResult<bool> {
        let value = self.get_string(key).await?;
        match value {
            Some(v) => {
                let lower = v.to_lowercase();
                Ok(lower == "true" || lower == "1" || lower == "yes")
            }
            None => Ok(false),
        }
    }

    pub async fn get_int(&self, key: &str) -> SettingsResult<i64> {
        let value = self.get_string(key).await?;
        match value {
            Some(v) => v
                .parse::<i64>()
                .map_err(|e| format!("Failed to parse '{}' as i64: {}", v, e)),
            None => Ok(0),
        }
    }

    pub async fn get_float(&self, key: &str) -> SettingsResult<f64> {
        let value = self.get_string(key).await?;
        match value {
            Some(v) => v
                .parse::<f64>()
                .map_err(|e| format!("Failed to parse '{}' as f64: {}", v, e)),
            None => Ok(0.0),
        }
    }

    pub async fn get_raw(&self, key: &str) -> SettingsResult<Option<Setting>> {
        let snap = self.snapshot.read().await;
        Ok(snap.raw.get(key).cloned())
    }

    pub async fn get_all(&self) -> serde_json::Value {
        let snap = self.snapshot.read().await;
        snap.all_strings.clone()
    }

    pub async fn get_group(&self, group_name: &str) -> serde_json::Value {
        let snap = self.snapshot.read().await;
        snap.by_group
            .get(group_name)
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()))
    }

    pub async fn get_all_typed(&self) -> serde_json::Value {
        let snap = self.snapshot.read().await;
        snap.all_typed.clone()
    }

    pub async fn len(&self) -> usize {
        let snap = self.snapshot.read().await;
        snap.raw.len()
    }
}
