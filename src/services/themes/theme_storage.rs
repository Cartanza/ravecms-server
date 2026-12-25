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

    fn validate_theme_name(theme_name: &str) -> Result<()> {
        if theme_name.is_empty()
            || theme_name.len() > 100
            || !theme_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(anyhow!("Invalid theme name"));
        }
        Ok(())
    }

    fn validate_path(&self, theme_name: &str, file_path: &str) -> Result<PathBuf> {
        Self::validate_theme_name(theme_name)?;

        if file_path.is_empty() || file_path.contains('\0') {
            return Err(anyhow!("Invalid path"));
        }

        let rel = Path::new(file_path);
        if rel.is_absolute()
            || rel.components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            })
        {
            return Err(anyhow!("Invalid path"));
        }

        let (allowed_root, full_path) = if file_path == "content/images"
            || file_path.starts_with("content/images/")
        {
            (PathBuf::from("./content/images"), PathBuf::from(".").join(rel))
        } else {
            let theme_root = self.base_path.join(theme_name);
            (theme_root.clone(), theme_root.join(rel))
        };

        // Canonicalize the root and verify containment (checking parent for files not yet created)
        if let Ok(canon_root) = std::fs::canonicalize(&allowed_root) {
            if full_path.exists() {
                let canon_target = std::fs::canonicalize(&full_path)?;
                if !canon_target.starts_with(&canon_root) {
                    return Err(anyhow!("Path escapes allowed directory"));
                }
            } else if let Some(parent) = full_path.parent() {
                if parent.exists() {
                    let canon_parent = std::fs::canonicalize(parent)?;
                    if !canon_parent.starts_with(&canon_root) {
                        return Err(anyhow!("Path escapes allowed directory"));
                    }
                }
            }
        }

        Ok(full_path)
    }

    pub async fn destroy(&self, theme_name: &str) -> Result<()> {
        Self::validate_theme_name(theme_name)?;
        let theme_path = self.base_path.join(theme_name);
        if !theme_path.exists() {
            return Err(anyhow!("Theme not found"));
        }
        let canon_root = std::fs::canonicalize(&self.base_path)?;
        let canon_target = std::fs::canonicalize(&theme_path)?;
        if !canon_target.starts_with(&canon_root) || canon_target == canon_root {
            return Err(anyhow!("Invalid theme path"));
        }
        
        fs::remove_dir_all(canon_target).await?;
        Ok(())
    }

    pub async fn zip(&self, theme_name: &str) -> Result<Vec<u8>> {
        Self::validate_theme_name(theme_name)?;
        let theme_path = self.base_path.join(theme_name);
        if !theme_path.exists() {
            return Err(anyhow!("Theme not found"));
        }
        let canon_root = std::fs::canonicalize(&self.base_path)?;
        let canon_target = std::fs::canonicalize(&theme_path)?;
        if !canon_target.starts_with(&canon_root) || canon_target == canon_root {
            return Err(anyhow!("Invalid theme path"));
        }

        let theme_path_clone = canon_target;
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
        const MAX_FILES: usize = 2_000;
        const MAX_SINGLE_FILE_BYTES: u64 = 20 * 1024 * 1024; // 20 MB
        const MAX_TOTAL_BYTES: u64 = 100 * 1024 * 1024; // 100 MB

        let sanitized_name = self.sanitize_name(original_name);
        if sanitized_name.is_empty() {
            return Err(anyhow!("Invalid theme archive name"));
        }
        let final_name = self.get_unique_name(&sanitized_name).await?;
        let theme_path = self.base_path.join(&final_name);

        fs::create_dir_all(&theme_path).await?;

        let extract_result = tokio::task::spawn_blocking(move || -> Result<()> {
            use std::io::Read;
            let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_data))?;
            if archive.len() > MAX_FILES {
                return Err(anyhow!("Theme archive exceeds maximum file count ({})", MAX_FILES));
            }

            let mut total_written: u64 = 0;

            for i in 0..archive.len() {
                let file = archive.by_index(i)?;
                let outpath = match file.enclosed_name() {
                    Some(path) => theme_path.join(path),
                    None => continue,
                };

                if file.is_dir() {
                    std::fs::create_dir_all(&outpath)?;
                } else {
                    if let Some(p) = outpath.parent() {
                        if !p.exists() {
                            std::fs::create_dir_all(&p)?;
                        }
                    }
                    let mut outfile = std::fs::File::create(&outpath)?;
                    let mut limited = file.take(MAX_SINGLE_FILE_BYTES + 1);
                    let written = std::io::copy(&mut limited, &mut outfile)?;
                    if written > MAX_SINGLE_FILE_BYTES {
                        return Err(anyhow!("Theme file exceeds maximum single-file size limit"));
                    }
                    total_written = total_written.saturating_add(written);
                    if total_written > MAX_TOTAL_BYTES {
                        return Err(anyhow!("Theme archive exceeds maximum extracted size limit"));
                    }
                }
            }
            Ok(())
        }).await?;

        if let Err(e) = extract_result {
            let _ = fs::remove_dir_all(self.base_path.join(&final_name)).await;
            return Err(e);
        }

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
