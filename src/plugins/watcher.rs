use anyhow::Result;
use notify::{Watcher, RecursiveMode, Event, EventKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::mpsc;
use crate::plugins::manager::PluginManager;

/// Start a filesystem watcher on the plugins directory.
/// When a `plugin.wasm` or `plugin.toml` is modified, it triggers a reload.
pub async fn start_watcher(
    plugin_manager: Arc<PluginManager>,
    plugins_dir: PathBuf,
) -> Result<()> {
    let (tx, mut rx) = mpsc::channel(10);
    
    // Create the notify watcher
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
        if let Ok(event) = res {
            let _ = tx.blocking_send(event);
        }
    })?;

    watcher.watch(&plugins_dir, RecursiveMode::Recursive)?;
    tracing::info!("Plugin watcher started on {:?}", plugins_dir);

    // Keep the watcher alive by moving it into a task that also processes events
    tokio::spawn(async move {
        // Move watcher in to keep it active
        let _watcher = watcher;
        
        while let Some(event) = rx.recv().await {
            match event.kind {
                EventKind::Modify(_) | EventKind::Create(_) => {
                    for path in event.paths {
                        if is_plugin_file(&path) {
                            if let Some(plugin_name) = extract_plugin_name(&path, &plugins_dir) {
                                tracing::info!("File change detected for plugin '{}', reloading...", plugin_name);
                                if let Err(e) = plugin_manager.reload_plugin(&plugin_name, &plugins_dir).await {
                                    tracing::error!("Failed to hot-reload plugin '{}': {:?}", plugin_name, e);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    });

    Ok(())
}

fn is_plugin_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name == "plugin.wasm" || name == "plugin.toml"
}

fn extract_plugin_name(path: &Path, base_dir: &Path) -> Option<String> {
    // Expected path: base_dir/{plugin_name}/plugin.wasm
    let relative = path.strip_prefix(base_dir).ok()?;
    let mut components = relative.components();
    let plugin_name = components.next()?.as_os_str().to_str()?;
    Some(plugin_name.to_string())
}
