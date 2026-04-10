use crate::models::AppState;
use axum::{extract::State, http::header, http::StatusCode, response::IntoResponse};
use std::sync::Arc;
use tokio::fs;

pub async fn robots_txt(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let site_url = if let Ok(url) = std::env::var("GHOST_URL") {
        url
    } else {
        state
            .settings
            .get_string("url")
            .await
            .unwrap_or(Some("http://localhost:3000".to_string()))
            .unwrap_or("http://localhost:3000".to_string())
    };

    // Read the robots.txt template
    let content = match fs::read_to_string("assets/public/robots.txt").await {
        Ok(c) => c,
        Err(_) => {
            // Fallback if file missing
            return (
                [(header::CONTENT_TYPE, "text/plain")],
                generate_fallback_robots_txt(&site_url),
            )
                .into_response();
        }
    };

    let final_content = process_robots_txt(&content, &site_url);

    ([(header::CONTENT_TYPE, "text/plain")], final_content).into_response()
}

pub async fn favicon_ico(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let icon = state.settings.get_string("icon").await.unwrap_or(None);

    if let Some(icon_url) = icon {
        // Assume internal images have paths like /content/images/...
        // We need to find the relative path from the "content/images" root.
        let path_to_icon = if let Some(pos) = icon_url.find("/content/images/") {
            &icon_url[pos + "/content/images/".len()..]
        } else {
            &icon_url
        };

        // Ghost convention for resized icons: /content/images/size/w256h256/[path]
        let resized_path = format!("content/images/size/w256h256/{}", path_to_icon);
        
        if std::path::Path::new(&resized_path).exists() {
            if let Ok(data) = tokio::fs::read(&resized_path).await {
                return ([(header::CONTENT_TYPE, "image/x-icon")], data).into_response();
            }
        }
        
        // If not resized, check if the original exists
        let original_path = format!("content/images/{}", path_to_icon);
        if std::path::Path::new(&original_path).exists() {
             if let Ok(data) = tokio::fs::read(&original_path).await {
                 // Map extension to content type
                 let ct = if original_path.ends_with(".png") { "image/png" }
                          else if original_path.ends_with(".ico") { "image/x-icon" }
                          else if original_path.ends_with(".svg") { "image/svg+xml" }
                          else { "image/x-icon" };
                 return ([(header::CONTENT_TYPE, ct)], data).into_response();
             }
        }
    }

    // Fallback to default favicon in assets/public/favicon.ico
    if let Ok(data) = tokio::fs::read("assets/public/favicon.ico").await {
        return ([(header::CONTENT_TYPE, "image/x-icon")], data).into_response();
    }

    StatusCode::NOT_FOUND.into_response()
}

fn process_robots_txt(content: &str, site_url: &str) -> String {
    content.replace("{{blog-url}}", site_url)
}

fn generate_fallback_robots_txt(site_url: &str) -> String {
    format!(
        "User-agent: *\nSitemap: {}/sitemap.xml\nDisallow: /ghost/",
        site_url
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_robots_txt() {
        let template = "User-agent: *\nSitemap: {{blog-url}}/sitemap.xml";
        let url = "https://example.com";
        let processed = process_robots_txt(template, url);
        assert_eq!(
            processed,
            "User-agent: *\nSitemap: https://example.com/sitemap.xml"
        );
    }

    #[test]
    fn test_generate_fallback_robots_txt() {
        let url = "https://example.com";
        let fallback = generate_fallback_robots_txt(url);
        assert!(fallback.contains("Sitemap: https://example.com/sitemap.xml"));
        assert!(fallback.contains("Disallow: /ghost/"));
    }
}
