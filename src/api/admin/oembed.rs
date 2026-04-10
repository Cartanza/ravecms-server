use axum::{
    extract::{Query, State},
    response::{Json, IntoResponse},
};
use regex::Regex;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use crate::models::AppState;

#[derive(Deserialize)]
pub struct OEmbedParams {
    pub url: String,
    #[serde(rename = "type")]
    pub r#_type: Option<String>,
}

#[derive(Deserialize)]
struct YouTubeOEmbedResponse {
    title: String,
    author_name: String,
    author_url: Option<String>,
    #[serde(rename = "type")]
    oembed_type: String,
    height: u32,
    width: u32,
    version: String,
    provider_name: String,
    provider_url: String,
    thumbnail_height: Option<u32>,
    thumbnail_width: Option<u32>,
    thumbnail_url: Option<String>,
    html: String,
}

fn extract_youtube_video_id(url: &str) -> Option<String> {
    let patterns = [
        r"(?:youtube\.com/watch\?v=)([a-zA-Z0-9_-]{11})",
        r"(?:youtu\.be/)([a-zA-Z0-9_-]{11})",
        r"(?:youtube\.com/embed/)([a-zA-Z0-9_-]{11})",
        r"(?:youtube\.com/v/)([a-zA-Z0-9_-]{11})",
    ];

    for pattern in &patterns {
        if let Ok(re) = Regex::new(pattern) {
            if let Some(caps) = re.captures(url) {
                return caps.get(1).map(|m| m.as_str().to_string());
            }
        }
    }
    None
}

async fn fetch_youtube_oembed(video_id: &str) -> Result<YouTubeOEmbedResponse, String> {
    let client = Client::new();
    let url = format!("https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v={}&format=json", video_id);
    
    let response = client
        .get(&url)
        .header("User-Agent", "Mozilla/5.0 (compatible; Ghost/5.0; +https://ghost.org/)")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    
    if !response.status().is_success() {
        return Err(format!("YouTube API returned status: {}", response.status()));
    }
    
    response
        .json::<YouTubeOEmbedResponse>()
        .await
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct TwitterOEmbedResponse {
    url: String,
    author_name: String,
    author_url: String,
    html: String,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(rename = "type")]
    oembed_type: String,
    cache_age: Option<String>,
    provider_name: String,
    provider_url: String,
    version: String,
}

fn extract_twitter_status_id(url: &str) -> Option<(String, String)> {
    let patterns = [
        (r"(?:twitter\.com|x\.com)/(\w+)/status/(\d+)", "twitter.com"),
        (r"(?:twitter\.com|x\.com)/(\w+)/statuses/(\d+)", "twitter.com"),
    ];

    for (pattern, _host) in &patterns {
        if let Ok(re) = Regex::new(pattern) {
            if let Some(caps) = re.captures(url) {
                let username = caps.get(1).map(|m| m.as_str().to_string())?;
                let status_id = caps.get(2).map(|m| m.as_str().to_string())?;
                return Some((username, status_id));
            }
        }
    }
    None
}

async fn fetch_twitter_oembed(url: &str) -> Result<TwitterOEmbedResponse, String> {
    let client = Client::new();
    let oembed_url = format!("https://publish.twitter.com/oembed?url={}", url);
    
    let response = client
        .get(&oembed_url)
        .header("User-Agent", "Mozilla/5.0 (compatible; Ghost/5.0; +https://ghost.org/)")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    
    if !response.status().is_success() {
        return Err(format!("Twitter API returned status: {}", response.status()));
    }
    
    response
        .json::<TwitterOEmbedResponse>()
        .await
        .map_err(|e| e.to_string())
}

pub async fn get_oembed(
    State(state): State<Arc<AppState>>,
    Query(params): Query<OEmbedParams>,
) -> impl IntoResponse {
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url = ghost_url.trim_end_matches('/');

    // Check for YouTube URLs
    if let Some(video_id) = extract_youtube_video_id(&params.url) {
        match fetch_youtube_oembed(&video_id).await {
            Ok(oembed) => {
                let thumbnail_url = format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", video_id);
                
                return Json(json!({
                    "title": oembed.title,
                    "author_name": oembed.author_name,
                    "author_url": oembed.author_url,
                    "type": oembed.oembed_type,
                    "height": oembed.height,
                    "width": oembed.width,
                    "version": oembed.version,
                    "provider_name": oembed.provider_name,
                    "provider_url": oembed.provider_url,
                    "thumbnail_height": oembed.thumbnail_height,
                    "thumbnail_width": oembed.thumbnail_width,
                    "thumbnail_url": oembed.thumbnail_url.unwrap_or(thumbnail_url),
                    "html": oembed.html
                })).into_response();
            }
            Err(e) => {
                tracing::warn!("Failed to fetch YouTube oembed: {}", e);
            }
        }
    }

    // Check for Twitter/X URLs
    if let Some((_, _)) = extract_twitter_status_id(&params.url) {
        match fetch_twitter_oembed(&params.url).await {
            Ok(oembed) => {
                return Json(json!({
                    "url": oembed.url,
                    "author_name": oembed.author_name,
                    "author_url": oembed.author_url,
                    "html": oembed.html,
                    "width": oembed.width,
                    "height": oembed.height,
                    "type": oembed.oembed_type,
                    "cache_age": oembed.cache_age,
                    "provider_name": oembed.provider_name,
                    "provider_url": oembed.provider_url,
                    "version": oembed.version
                })).into_response();
            }
            Err(e) => {
                tracing::warn!("Failed to fetch Twitter oembed: {}", e);
            }
        }
    }

    // 1. Check if it's an internal link
    if params.url.contains(ghost_url) || params.url.starts_with('/') {
        let slug = params.url
            .trim_start_matches(ghost_url)
            .trim_start_matches('/')
            .trim_end_matches('/')
            .split('/')
            .next()
            .unwrap_or("");

        if !slug.is_empty() {
            let post = sqlx::query!(
                "SELECT p.title, p.custom_excerpt, p.plaintext, p.feature_image, p.id, u.name as author_name 
                 FROM posts p 
                 LEFT JOIN posts_authors pa ON p.id = pa.post_id 
                 LEFT JOIN users u ON pa.author_id = u.id 
                 WHERE p.slug = ? LIMIT 1",
                slug
            )
            .fetch_optional(&state.db)
            .await;

            if let Ok(Some(p)) = post {
                let description = p.custom_excerpt
                    .as_ref()
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .or_else(|| {
                        p.plaintext.as_ref().map(|t| {
                            let trimmed = t.trim();
                            if trimmed.is_empty() {
                                String::new()
                            } else {
                                trimmed.chars().take(200).collect::<String>() + "..."
                            }
                        })
                    })
                    .unwrap_or_default();

                let thumbnail = p.feature_image.map(|t| {
                    if t.starts_with("__GHOST_URL__") {
                        t.replace("__GHOST_URL__", ghost_url)
                    } else {
                        t
                    }
                });

                return Json(json!({
                    "type": "bookmark",
                    "version": "1.0",
                    "metadata": {
                        "url": params.url,
                        "title": p.title,
                        "description": description,
                        "author": p.author_name,
                        "publisher": "Cartanza",
                        "icon": format!("{}/favicon.ico", ghost_url),
                        "thumbnail": thumbnail
                    }
                })).into_response();
            }
        }
    }

    // 2. Fallback for external or unknown internal
    Json(json!({
        "type": "bookmark",
        "version": "1.0",
        "metadata": {
            "url": params.url,
            "title": params.url,
            "description": null,
            "author": null,
            "publisher": null,
            "icon": null,
            "thumbnail": null
        }
    })).into_response()
}
