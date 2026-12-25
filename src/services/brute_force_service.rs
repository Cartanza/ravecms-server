use sqlx::MySqlPool;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct BruteForceService {
    db: MySqlPool,
}

impl BruteForceService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    /// Checks if a request for a given key is allowed and registers the attempt.
    /// Returns (is_allowed, remaining_delay_ms).
    pub async fn check_and_register(&self, key: &str, max_attempts: i32, initial_delay_ms: i64) -> (bool, i64) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("Time went backwards")
            .as_millis() as i64;

        let record = sqlx::query!(
            "SELECT firstRequest, lastRequest, lifetime, count FROM brute WHERE `key` = ?",
            key
        )
        .fetch_optional(&self.db)
        .await
        .ok()
        .flatten();

        match record {
            Some(r) if now > r.lifetime => {
                // Expired lockout window: reset counter to 1
                let _ = sqlx::query(
                    "UPDATE brute SET firstRequest = ?, lastRequest = ?, count = 1, lifetime = ? WHERE `key` = ?"
                )
                .bind(now)
                .bind(now)
                .bind(now + 3600000)
                .bind(key)
                .execute(&self.db)
                .await;

                (true, 0)
            }
            Some(r) => {
                let count = r.count.saturating_add(1);
                // Bounded exponential backoff: cap exponent at 20 to prevent overflow/wraparound
                let delay = if count > max_attempts {
                    let exponent = ((count - max_attempts) as u32).saturating_sub(1).min(20);
                    initial_delay_ms.saturating_mul(1_i64 << exponent)
                } else {
                    0
                };

                let time_since_last = now.saturating_sub(r.lastRequest);
                if time_since_last < delay {
                    return (false, delay - time_since_last);
                }

                // Update record
                let _ = sqlx::query!(
                    "UPDATE brute SET lastRequest = ?, count = ?, lifetime = ? WHERE `key` = ?",
                    now,
                    count,
                    now + 3600000, // 1 hour lifetime extension
                    key
                )
                .execute(&self.db)
                .await;

                (true, 0)
            }
            None => {
                // Create new record
                let _ = sqlx::query!(
                    "INSERT INTO brute (`key`, firstRequest, lastRequest, lifetime, count) VALUES (?, ?, ?, ?, ?)",
                    key,
                    now,
                    now,
                    now + 3600000,
                    1
                )
                .execute(&self.db)
                .await;

                (true, 0)
            }
        }
    }

    /// Resets the brute force counter for a given key (e.g., after successful login).
    pub async fn reset(&self, key: &str) {
        let _ = sqlx::query!("DELETE FROM brute WHERE `key` = ?", key)
            .execute(&self.db)
            .await;
    }
}
