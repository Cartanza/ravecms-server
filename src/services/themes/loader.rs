//! Theme loader - Handlebars template compilation.
//! 
//! Loads and compiles Handlebars templates from theme directories:
//! - Lists available themes
//! - Parses package.json for theme metadata
//! - Loads templates for rendering

use std::path::{PathBuf};
use tokio::fs;
use anyhow::{Result};
use serde::{Serialize, Deserialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct ThemeInfo {
    pub name: String,
    pub active: bool,
    pub package: Option<serde_json::Value>,
}

pub struct ThemeLoader {
    base_path: PathBuf,
}

impl ThemeLoader {
    pub fn new() -> Self {
        Self {
            base_path: PathBuf::from("./content/themes"),
        }
    }

    pub async fn list_themes(&self, active_theme: &str) -> Result<Vec<ThemeInfo>> {
        let mut themes = Vec::new();
        if let Ok(mut entries) = fs::read_dir(&self.base_path).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let file_name = entry.file_name().to_string_lossy().into_owned();
                if entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false) {
                    let package_path = entry.path().join("package.json");
                    let package = if package_path.exists() {
                        let content = fs::read_to_string(package_path).await.ok();
                        content.and_then(|c| serde_json::from_str(&c).ok())
                    } else {
                        None
                    };

                    themes.push(ThemeInfo {
                        name: file_name.clone(),
                        active: file_name == active_theme,
                        package,
                    });
                }
            }
        }
        Ok(themes)
    }

    pub async fn get_theme(&self, name: &str, active_theme: &str) -> Result<Option<ThemeInfo>> {
        let theme_path = self.base_path.join(name);
        if !theme_path.exists() || !theme_path.is_dir() {
            return Ok(None);
        }

        let package_path = theme_path.join("package.json");
        let package = if package_path.exists() {
            let content = fs::read_to_string(package_path).await.ok();
            content.and_then(|c| serde_json::from_str(&c).ok())
        } else {
            None
        };

        Ok(Some(ThemeInfo {
            name: name.to_string(),
            active: name == active_theme,
            package,
        }))
    }
}
