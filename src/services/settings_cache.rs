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

pub struct SettingsCache {
    pool: MySqlPool,
    settings: Arc<RwLock<HashMap<String, Setting>>>,
}

impl SettingsCache {
    pub fn new(pool: MySqlPool) -> Self {
        SettingsCache {
            pool,
            settings: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn load_settings(&self) -> SettingsResult<()> {
        let rows: Vec<Setting> = sqlx::query_as!(
            Setting,
            r#"
            SELECT id, `group`, `key`, value, type, flags
            FROM settings
            "#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("Failed to load settings: {}", e))?;

        let cartanza_rows: Vec<Setting> = sqlx::query_as!(
            Setting,
            r#"
            SELECT id, `group`, `key`, value, type, CAST(NULL AS CHAR) as flags
            FROM cartanza_settings
            "#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| format!("Failed to load cartanza_settings: {}", e))?;

        let mut settings = self.settings.write().await;
        for setting in rows {
            settings.insert(setting.key.clone(), setting);
        }
        for setting in cartanza_rows {
            settings.insert(setting.key.clone(), setting);
        }

        Ok(())
    }

    pub async fn get_string(&self, key: &str) -> SettingsResult<Option<String>> {
        let settings = self.settings.read().await;
        if let Some(setting) = settings.get(key) {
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
        let settings = self.settings.read().await;
        Ok(settings.get(key).cloned())
    }

    pub async fn get_all(&self) -> serde_json::Value {
        let settings = self.settings.read().await;
        let mut result = serde_json::Map::new();
        for (_, setting) in settings.iter() {
            if let Some(value) = &setting.value {
                result.insert(
                    setting.key.clone(),
                    serde_json::Value::String(value.clone()),
                );
            }
        }
        serde_json::Value::Object(result)
    }

    pub async fn get_group(&self, group_name: &str) -> serde_json::Value {
        let settings = self.settings.read().await;
        let mut result = serde_json::Map::new();
        for (_, setting) in settings.iter() {
            if setting.group == group_name {
                if let Some(value) = &setting.value {
                    let json_val = match setting.r#type.as_str() {
                        "array" | "object" => serde_json::from_str(value)
                            .unwrap_or_else(|_| serde_json::Value::String(value.clone())),
                        "boolean" => {
                            let lower = value.to_lowercase();
                            serde_json::Value::Bool(
                                lower == "true" || lower == "1" || lower == "yes",
                            )
                        }
                        "number" => {
                            if let Ok(i) = value.parse::<i64>() {
                                serde_json::Value::Number(i.into())
                            } else if let Ok(f) = value.parse::<f64>() {
                                if let Some(n) = serde_json::Number::from_f64(f) {
                                    serde_json::Value::Number(n)
                                } else {
                                    serde_json::Value::String(value.clone())
                                }
                            } else {
                                serde_json::Value::String(value.clone())
                            }
                        }
                        _ => serde_json::Value::String(value.clone()),
                    };
                    result.insert(setting.key.clone(), json_val);
                }
            }
        }
        serde_json::Value::Object(result)
    }

    pub async fn get_all_typed(&self) -> serde_json::Value {
        let settings = self.settings.read().await;
        let mut result = serde_json::Map::new();
        for (_, setting) in settings.iter() {
            if let Some(value) = &setting.value {
                let json_val = match setting.r#type.as_str() {
                    "array" | "object" => serde_json::from_str(value)
                        .unwrap_or_else(|_| serde_json::Value::String(value.clone())),
                    "boolean" => {
                        let lower = value.to_lowercase();
                        serde_json::Value::Bool(lower == "true" || lower == "1" || lower == "yes")
                    }
                    "number" => {
                        if let Ok(i) = value.parse::<i64>() {
                            serde_json::Value::Number(i.into())
                        } else if let Ok(f) = value.parse::<f64>() {
                            if let Some(n) = serde_json::Number::from_f64(f) {
                                serde_json::Value::Number(n)
                            } else {
                                serde_json::Value::String(value.clone())
                            }
                        } else {
                            serde_json::Value::String(value.clone())
                        }
                    }
                    _ => serde_json::Value::String(value.clone()),
                };
                result.insert(setting.key.clone(), json_val);
            }
        }
        serde_json::Value::Object(result)
    }

    pub async fn len(&self) -> usize {
        let settings = self.settings.read().await;
        settings.len()
    }
}
