use anyhow::{Context, Result};
use sqlx::mysql::MySqlPool;

// ---------------------------------------------------------------------------
// Table bootstrap
// ---------------------------------------------------------------------------

/// Ensure the `plugin_kv` table exists. Called once at startup.
pub async fn ensure_kv_table(db: &MySqlPool) -> Result<()> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS `plugin_kv` (
            id          VARCHAR(24)  NOT NULL,
            plugin_name VARCHAR(128) NOT NULL,
            k           VARCHAR(255) NOT NULL COMMENT 'key (reserved word avoided)',
            v           TEXT,
            created_at  DATETIME     NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at  DATETIME     NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            UNIQUE KEY uq_plugin_kv (plugin_name, k)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4
        "#,
    )
    .execute(db)
    .await
    .context("creating plugin_kv table")?;
    Ok(())
}

// ---------------------------------------------------------------------------
// CRUD operations
// ---------------------------------------------------------------------------

/// Read a value. Returns `None` if the key does not exist.
pub async fn kv_get(db: &MySqlPool, plugin_name: &str, key: &str) -> Result<Option<String>> {
    let row: Option<Option<String>> = sqlx::query_scalar(
        "SELECT v FROM plugin_kv WHERE plugin_name = ? AND k = ?",
    )
    .bind(plugin_name)
    .bind(key)
    .fetch_optional(db)
    .await
    .context("kv_get")?;

    Ok(row.flatten())
}

/// Upsert a value.
pub async fn kv_set(db: &MySqlPool, plugin_name: &str, key: &str, value: &str) -> Result<()> {
    if value.len() > 1024 * 1024 {
        anyhow::bail!("KV value exceeds 1MB limit for key '{}'", key);
    }
    let id = crate::models::generate_object_id();
    sqlx::query(
        r#"
        INSERT INTO plugin_kv (id, plugin_name, k, v)
        VALUES (?, ?, ?, ?)
        ON DUPLICATE KEY UPDATE v = VALUES(v), updated_at = NOW()
        "#,
    )
    .bind(id)
    .bind(plugin_name)
    .bind(key)
    .bind(value)
    .execute(db)
    .await
    .context("kv_set")?;
    Ok(())
}

/// Delete a key. No-op if the key does not exist.
pub async fn kv_delete(db: &MySqlPool, plugin_name: &str, key: &str) -> Result<()> {
    sqlx::query("DELETE FROM plugin_kv WHERE plugin_name = ? AND k = ?")
        .bind(plugin_name)
        .bind(key)
        .execute(db)
        .await
        .context("kv_delete")?;
    Ok(())
}

/// List all keys for this plugin that start with `prefix`.
pub async fn kv_list_keys(db: &MySqlPool, plugin_name: &str, prefix: &str) -> Result<Vec<String>> {
    let pattern = format!("{}%", prefix);
    let keys: Vec<String> = sqlx::query_scalar(
        "SELECT k FROM plugin_kv WHERE plugin_name = ? AND k LIKE ? ORDER BY k",
    )
    .bind(plugin_name)
    .bind(pattern)
    .fetch_all(db)
    .await
    .context("kv_list_keys")?;
    Ok(keys)
}
