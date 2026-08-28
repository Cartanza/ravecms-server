//! Theme storage - File system operations.
//! 
//! Handles theme file system operations:
//! - Scanning theme directories
//! - Reading/writing theme files
//! - Theme upload extraction

use std::path::{Path, PathBuf};
use tokio::fs;
use anyhow::{Result, anyhow};
use serde::{Serialize, Deserialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct ThemeFile {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub children: Option<Vec<ThemeFile>>,
}

pub struct ThemeStorage {
    base_path: PathBuf,
}

impl ThemeStorage {
    pub fn new() -> Self {
        Self {
            base_path: PathBuf::from("./content/themes"),
        }
    }

    pub async fn scan_directory(&self, theme_name: &str) -> Result<Vec<ThemeFile>> {
        let theme_path = self.base_path.join(theme_name);
        if !theme_path.exists() {
            return Err(anyhow!("Theme not found"));
        }

        let mut structure = Vec::new();
        
        // 1. Scan theme directory
        let theme_files = self.read_dir_recursive(&theme_path, "").await?;
        structure.push(ThemeFile {
            name: format!("Theme: {}", theme_name),
            path: "".to_string(),
            is_dir: true,
            children: Some(theme_files),
        });

        // 2. Scan content/images directory
        let images_path = PathBuf::from("./content/images");
        if images_path.exists() {
            let image_files = self.read_dir_recursive(&images_path, "content/images").await?;
            structure.push(ThemeFile {
                name: "Uploaded Images (content/images)".to_string(),
                path: "content/images".to_string(),
                is_dir: true,
                children: Some(image_files),
            });
        }

        Ok(structure)
    }

    fn read_dir_recursive<'a>(&'a self, full_path: &'a Path, relative_path: &'a str) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<ThemeFile>>> + Send + 'a>> {
        Box::pin(async move {
            let mut entries = fs::read_dir(full_path).await?;
        let mut files = Vec::new();

        while let Some(entry) = entries.next_entry().await? {
            let name = entry.file_name().to_string_lossy().into_owned();
            let entry_path = entry.path();
            let is_dir = entry.file_type().await?.is_dir();
            
            let rel_path = if relative_path.is_empty() {
                name.clone()
            } else {
                format!("{}/{}", relative_path, name)
            };

            if is_dir {
                // Skip node_modules, .git, etc
                if name == "node_modules" || name == ".git" {
                    continue;
                }
                let children = self.read_dir_recursive(&entry_path, &rel_path).await?;
                files.push(ThemeFile {
                    name,
                    path: rel_path,
                    is_dir: true,
                    children: Some(children),
                });
            } else {
                // Only allow certain extensions
                let ext = entry_path.extension().and_then(|s| s.to_str()).unwrap_or("");
                let allowed_extensions = [
                    "hbs", "js", "json", "html", "css", "md", "txt", "yaml", "yml",
                    "png", "jpg", "jpeg", "gif", "svg", "webp", "ico"
                ];
                if allowed_extensions.contains(&ext) {
                    files.push(ThemeFile {
                        name,
                        path: rel_path,
                        is_dir: false,
                        children: None,
                    });
                }
            }
        }

        // Sort: directories first, then files alphabetically
        files.sort_by(|a, b| {
            if a.is_dir != b.is_dir {
                b.is_dir.cmp(&a.is_dir)
            } else {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            }
        });

        Ok(files)
        })
    }

    pub async fn read_file(&self, theme_name: &str, file_path: &str) -> Result<String> {
        let full_path = self.validate_path(theme_name, file_path)?;
        let content = fs::read_to_string(full_path).await?;
        Ok(content)
    }

    pub async fn read_raw_file(&self, theme_name: &str, file_path: &str) -> Result<Vec<u8>> {
        let full_path = self.validate_path(theme_name, file_path)?;
        let content = fs::read(full_path).await?;
        Ok(content)
    }

    pub async fn write_file(&self, theme_name: &str, file_path: &str, content: &str) -> Result<()> {
        let full_path = self.validate_path(theme_name, file_path)?;
        fs::write(full_path, content).await?;
        Ok(())
    }

    fn validate_path(&self, theme_name: &str, file_path: &str) -> Result<PathBuf> {
        // Prevent path traversal
        if file_path.contains("..") {
            return Err(anyhow!("Invalid path"));
        }

        let full_path = if file_path.starts_with("content/images") {
            PathBuf::from(".").join(file_path)
        } else {
            self.base_path.join(theme_name).join(file_path)
        };
        
        Ok(full_path)
    }

    pub async fn destroy(&self, theme_name: &str) -> Result<()> {
        let theme_path = self.base_path.join(theme_name);
        if !theme_path.exists() {
            return Err(anyhow!("Theme not found"));
        }
        
        fs::remove_dir_all(theme_path).await?;
        Ok(())
    }

    pub async fn zip(&self, theme_name: &str) -> Result<Vec<u8>> {
        let theme_path = self.base_path.join(theme_name);
        if !theme_path.exists() {
            return Err(anyhow!("Theme not found"));
        }

        let theme_path_clone = theme_path.clone();
        tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
            use std::io::{Write, Read};
            let mut buf = Vec::new();
            {
                let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
                let options = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated);

                fn add_dir_to_zip<W: Write + std::io::Seek>(
                    base_path: &Path,
                    current_path: &Path,
                    zip: &mut zip::ZipWriter<W>,
                    options: zip::write::SimpleFileOptions,
                ) -> Result<()> {
                    for entry in std::fs::read_dir(current_path)? {
                        let entry = entry?;
                        let path = entry.path();
                        let name = path.strip_prefix(base_path).unwrap();
                        let name_str = name.to_string_lossy();

                        if path.is_dir() {
                            zip.add_directory(name_str.to_string(), options)?;
                            add_dir_to_zip(base_path, &path, zip, options)?;
                        } else {
                            zip.start_file(name_str.to_string(), options)?;
                            let mut file = std::fs::File::open(path)?;
                            let mut buffer = Vec::new();
                            file.read_to_end(&mut buffer)?;
                            zip.write_all(&buffer)?;
                        }
                    }
                    Ok(())
                }

                add_dir_to_zip(&theme_path_clone, &theme_path_clone, &mut zip, options)?;
                zip.finish()?;
            }
            Ok(buf)
        }).await?
    }

    pub async fn extract(&self, zip_data: Vec<u8>, original_name: &str) -> Result<String> {
        let sanitized_name = self.sanitize_name(original_name);
        let final_name = self.get_unique_name(&sanitized_name).await?;
        let theme_path = self.base_path.join(&final_name);

        fs::create_dir_all(&theme_path).await?;

        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_data))?;
            
            for i in 0..archive.len() {
                let mut file = archive.by_index(i)?;
                let outpath = match file.enclosed_name() {
                    Some(path) => theme_path.join(path),
                    None => continue,
                };

                if (*file.name()).ends_with('/') {
                    std::fs::create_dir_all(&outpath)?;
                } else {
                    if let Some(p) = outpath.parent() {
                        if !p.exists() {
                            std::fs::create_dir_all(&p)?;
                        }
                    }
                    let mut outfile = std::fs::File::create(&outpath)?;
                    std::io::copy(&mut file, &mut outfile)?;
                }
            }
            Ok(())
        }).await??;

        Ok(final_name)
    }

    fn sanitize_name(&self, name: &str) -> String {
        let name = name.to_lowercase();
        let name = name.strip_suffix(".zip").unwrap_or(&name);
        // Replace non-alphanumeric with underscore
        let mut sanitized = String::new();
        for c in name.chars() {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                sanitized.push(c);
            } else {
                sanitized.push('_');
            }
        }
        sanitized
    }

    async fn get_unique_name(&self, base_name: &str) -> Result<String> {
        let name = base_name.to_string();
        let theme_path = self.base_path.join(&name);
        if !theme_path.exists() {
            return Ok(name);
        }

        let mut counter = 1;
        while self.base_path.join(format!("{}_{}", base_name, counter)).exists() {
            counter += 1;
        }
        Ok(format!("{}_{}", base_name, counter))
    }
}
