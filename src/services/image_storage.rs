//! Image storage service.
//! 
//! Handles image upload, processing, and storage for theme assets and media.
//! Provides image resizing and format conversion capabilities.

use std::path::PathBuf;
use image::{ImageFormat, GenericImageView};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageStorageConfig {
    pub content_path: String,
}

impl Default for ImageStorageConfig {
    fn default() -> Self {
        Self {
            content_path: "content".to_string(),
        }
    }
}

pub struct ImageStorage {
    config: ImageStorageConfig,
    site_url: String,
}

impl ImageStorage {
    pub fn new(site_url: String) -> Self {
        Self {
            config: ImageStorageConfig::default(),
            site_url,
        }
    }

    pub fn with_config(config: ImageStorageConfig, site_url: String) -> Self {
        Self { config, site_url }
    }

    pub fn get_images_dir(&self) -> PathBuf {
        PathBuf::from(&self.config.content_path).join("images")
    }

    fn get_target_dir(&self) -> PathBuf {
        let now = chrono::Utc::now();
        let year = now.format("%Y").to_string();
        let month = now.format("%m").to_string();
        self.get_images_dir().join(year).join(month)
    }

    pub fn get_full_dir(&self) -> PathBuf {
        self.get_target_dir()
    }

    pub fn get_site_url(&self) -> &str {
        &self.site_url
    }

    pub async fn save(&self, filename: &str, data: &[u8]) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let filename = filename.chars()
            .filter(|c| c.is_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
            .collect::<String>();
        let filename = if filename.is_empty() || filename.starts_with('.') {
            format!("{}.bin", uuid::Uuid::new_v4())
        } else {
            filename
        };

        let target_dir = self.get_target_dir();
        
        tokio::fs::create_dir_all(&target_dir).await?;
        
        let file_path = target_dir.join(&filename);
        tokio::fs::write(&file_path, data).await?;
        
        let url = format!("{}/content/images/{}/{}", self.site_url, 
            target_dir.strip_prefix(&self.get_images_dir())?.display(),
            filename);
        
        Ok(url)
    }

    pub async fn save_with_processing(
        &self, 
        filename: &str, 
        data: &[u8], 
        max_width: u32,
    ) -> Result<ImageSaveResult, Box<dyn std::error::Error + Send + Sync>> {
        let target_dir = self.get_target_dir();
        self.save_to_dir_with_processing(target_dir, filename, data, max_width).await
    }

    pub async fn save_to_dir_with_processing(
        &self, 
        target_dir: PathBuf,
        filename: &str, 
        data: &[u8], 
        max_width: u32,
    ) -> Result<ImageSaveResult, Box<dyn std::error::Error + Send + Sync>> {
        let filename = filename.chars()
            .filter(|c| c.is_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
            .collect::<String>();
        let filename = if filename.is_empty() || filename.starts_with('.') {
            format!("{}.bin", uuid::Uuid::new_v4())
        } else {
            filename
        };

        tokio::fs::create_dir_all(&target_dir).await?;

        let extension = PathBuf::from(&filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_lowercase();

        let is_resize_capable = is_resize_capable_extension(&extension);
        
        if is_resize_capable {
            let (processed_path, original_path) = self.save_resized_and_original(
                target_dir.clone(), 
                &filename, 
                data, 
                max_width,
            ).await?;

            let rel_dir = target_dir.strip_prefix(&self.get_images_dir())?.display().to_string();
            let processed_name = processed_path.file_name().unwrap().to_str().unwrap();
            let original_name = original_path.file_name().unwrap().to_str().unwrap();
            
            let relative_path = format!("{}/{}", rel_dir, processed_name);
            let url = format!("{}/content/images/{}", self.site_url, relative_path);
            let original_url = format!("{}/content/images/{}/{}", self.site_url, rel_dir, original_name);

            Ok(ImageSaveResult {
                url,
                original_url: Some(original_url),
                relative_path,
            })
        } else {
            let file_path = target_dir.join(&filename);
            tokio::fs::write(&file_path, data).await?;

            let rel_dir = target_dir.strip_prefix(&self.get_images_dir())?.display().to_string();
            let relative_path = format!("{}/{}", rel_dir, filename);
            let url = format!("{}/content/images/{}", self.site_url, relative_path);

            Ok(ImageSaveResult {
                url,
                original_url: None,
                relative_path,
            })
        }
    }

    async fn save_resized_and_original(
        &self,
        target_dir: PathBuf,
        filename: &str,
        data: &[u8],
        max_width: u32,
    ) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error + Send + Sync>> {
        let extension = PathBuf::from(filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_lowercase();

        let format = get_image_format(&extension)?;

        let processed_filename = filename.to_string();
        let original_filename = add_suffix_to_filename(&processed_filename, "_o");

        let processed_path = target_dir.join(&processed_filename);
        let original_path = target_dir.join(&original_filename);

        let data_owned = data.to_vec();
        let processed_path_clone = processed_path.clone();

        // Offload CPU-heavy image decode, resize, and encode to the blocking thread pool
        let resize_fut = tokio::task::spawn_blocking(
            move || -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
                let img = image::load_from_memory(&data_owned)?;
                let (width, _height) = img.dimensions();
                let processed_img = if width > max_width {
                    img.resize(max_width, u32::MAX, image::imageops::FilterType::CatmullRom)
                } else {
                    img
                };
                processed_img.save_with_format(&processed_path_clone, format)?;
                Ok(())
            },
        );

        let write_orig_fut = tokio::fs::write(&original_path, data);

        let (resize_res, orig_res) = tokio::join!(resize_fut, write_orig_fut);
        resize_res.map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })??;
        orig_res?;

        Ok((processed_path, original_path))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageSaveResult {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_url: Option<String>,
    pub relative_path: String,
}

fn is_resize_capable_extension(ext: &str) -> bool {
    matches!(ext.to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp")
}

fn get_image_format(ext: &str) -> Result<ImageFormat, Box<dyn std::error::Error + Send + Sync>> {
    match ext.to_lowercase().as_str() {
        "jpg" | "jpeg" => Ok(ImageFormat::Jpeg),
        "png" => Ok(ImageFormat::Png),
        "gif" => Ok(ImageFormat::Gif),
        "webp" => Ok(ImageFormat::WebP),
        "bmp" => Ok(ImageFormat::Bmp),
        "ico" => Ok(ImageFormat::Ico),
        _ => Err("Unsupported image format".into()),
    }
}

fn add_suffix_to_filename(filename: &str, suffix: &str) -> String {
    if let Some(dot_pos) = filename.rfind('.') {
        format!("{}{}{}", &filename[..dot_pos], suffix, &filename[dot_pos..])
    } else {
        format!("{}{}", filename, suffix)
    }
}
