//! Theme activator - Theme switching.
//! 
//! Handles theme activation by updating the active_theme setting in database.

use sqlx::MySqlPool;
use anyhow::{Result, anyhow};
use chrono::Utc;

pub struct ThemeActivator {
    db: MySqlPool,
}

impl ThemeActivator {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn activate(&self, name: &str) -> Result<()> {
        let now = Utc::now().naive_utc();
        
        // In Ghost, active_theme is a setting
        let result = sqlx::query!(
            "UPDATE settings SET value = ?, updated_at = ? WHERE `key` = 'active_theme'",
            name, now
        )
        .execute(&self.db)
        .await?;

        if result.rows_affected() == 0 {
            // If it doesn't exist, maybe we should insert it or return error
            // Usually it should exist in a seeded DB
            return Err(anyhow!("Setting active_theme not found in database"));
        }

        // TODO: Clear cache if needed
        
        Ok(())
    }
}
