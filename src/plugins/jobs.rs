use sqlx::mysql::MySqlPool;
use std::sync::Arc;
use tokio::time::{interval, Duration};

use super::manager::PluginManager;

// ---------------------------------------------------------------------------
// Manifest job extension
// ---------------------------------------------------------------------------
// plugin.toml [jobs] section (per background-job entry):
//   [[jobs]]
//   id       = "daily-cleanup"
//   interval = "3600"   # seconds
// ---------------------------------------------------------------------------

/// A single background job declared by a plugin.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct PluginJob {
    pub id: String,
    /// Run interval in seconds.
    pub interval_secs: u64,
}

// ---------------------------------------------------------------------------
// Spawning
// ---------------------------------------------------------------------------

/// Spawn background job tasks for every plugin that has `background_jobs = true`
/// and declares at least one `[[jobs]]` entry in its manifest config.
///
/// Each job gets its own `tokio::spawn` + interval loop.
/// Jobs are soft-cancelled when the process exits (no graceful shutdown signal
/// needed since these are purely background tasks with no user-facing impact).
pub async fn spawn_plugin_jobs(
    manager: Arc<PluginManager>,
    db: MySqlPool,
) {
    let plugins = manager.plugins_with_hook("background_jobs").await;

    for lp in plugins {
        // Parse [[jobs]] from the plugin's config JSON
        let jobs: Vec<PluginJob> = lp
            .manifest
            .config
            .get("jobs")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();

        if jobs.is_empty() {
            tracing::debug!(
                "Plugin '{}' has background_jobs=true but no [[jobs]] entries.",
                lp.manifest.plugin.name
            );
            continue;
        }

        for job in jobs {
            let plugin_name = lp.manifest.plugin.name.clone();
            let mgr = manager.clone();
            let db2 = db.clone();
            let job_id = job.id.clone();
            let secs = job.interval_secs;

            tokio::spawn(async move {
                tracing::info!(
                    "Plugin '{}': scheduling job '{}' every {}s",
                    plugin_name, job_id, secs
                );

                // Initial delay: stagger startup so all jobs don't fire simultaneously
                let jitter = rand::random::<u64>() % secs.max(1);
                tokio::time::sleep(Duration::from_secs(jitter)).await;

                let mut ticker = interval(Duration::from_secs(secs));
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

                loop {
                    ticker.tick().await;
                    if let Err(e) = mgr.invoke_background_job(&plugin_name, &job_id, &db2).await {
                        tracing::error!(
                            "Plugin '{}' job '{}' failed: {:?}",
                            plugin_name, job_id, e
                        );
                    } else {
                        tracing::debug!(
                            "Plugin '{}' job '{}' completed.",
                            plugin_name, job_id
                        );
                    }
                }
            });
        }
    }
}

