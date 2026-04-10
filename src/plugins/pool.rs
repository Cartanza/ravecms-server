use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use anyhow::Result;

/// Default maximum number of plugin invocations that may run concurrently.
/// Override with the `PLUGIN_POOL_SIZE` environment variable.
pub const DEFAULT_POOL_SIZE: usize = 16;

/// Global pool that controls how many plugin invocations may run at once.
///
/// Each invocation acquires one permit before building its `Store`. The permit
/// is held for the duration of the call and released when it is dropped.
/// This enforces the total memory footprint goal: at most
/// `pool_size × 32 MB` of plugin memory can be live at any moment.
pub struct PluginPool {
    semaphore: Arc<Semaphore>,
    size: usize,
}

impl PluginPool {
    pub fn new(size: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(size)),
            size,
        }
    }

    /// Create a pool from `PLUGIN_POOL_SIZE` env var or the default.
    pub fn from_env() -> Self {
        let size = std::env::var("PLUGIN_POOL_SIZE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_POOL_SIZE);
        tracing::info!("Plugin pool initialised with {} slots ({} MB max total)", size, size * 32);
        Self::new(size)
    }

    /// Acquire a slot. Waits if the pool is full.
    /// Dropping the returned permit releases the slot.
    pub async fn acquire(&self) -> Result<OwnedSemaphorePermit> {
        self.semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| anyhow::anyhow!("Plugin pool semaphore is closed"))
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn available_permits(&self) -> usize {
        self.semaphore.available_permits()
    }
}
