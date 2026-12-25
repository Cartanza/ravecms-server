//! Sitemap routes - XML sitemaps for SEO.
//! 
//! Generates XML sitemaps for search engines:
//! - Main sitemap index
//! - Post sitemaps
//! - Page sitemaps
//! - Tag/author sitemups

use crate::models::AppState;
use axum::{
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
};
use chrono::{NaiveDateTime, SecondsFormat, Utc};
use std::sync::Arc;

fn escape_xml(s: &str) -> String {
    s.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;")
        .replace("'", "&apos;")
}

fn format_date_iso(date: Option<NaiveDateTime>) -> String {
    if let Some(d) = date {
        // Assume UTC for stored dates, format as ISO 8601
        d.and_local_timezone(Utc)
            .unwrap()
            .to_rfc3339_opts(SecondsFormat::Secs, true)
    } else {
        Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
    }
}

static SITEMAP_CACHE: std::sync::LazyLock<
    tokio::sync::RwLock<std::collections::HashMap<String, (std::time::Instant, axum::body::Bytes)>>,
> = std::sync::LazyLock::new(|| tokio::sync::RwLock::new(std::collections::HashMap::new()));
const SITEMAP_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(300);
const SITEMAP_CACHE_MAX_ENTRY_BYTES: usize = 512 * 1024;

pub async fn sweep_expired_cache() {
    let mut guard = SITEMAP_CACHE.write().await;
    if guard.is_empty() {
        return;
    }
    guard.retain(|_, (ts, _)| ts.elapsed() < SITEMAP_CACHE_TTL);
    if guard.is_empty() {
        guard.shrink_to_fit();
    }
}

pub async fn sitemap_index(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    // Fast path: serve cached sitemap index within 5-minute TTL (zero-copy Bytes clone)
    {
        let guard = SITEMAP_CACHE.read().await;
        if let Some((ts, ref cached)) = guard.get("index") {
            if ts.elapsed() < SITEMAP_CACHE_TTL {
                return (
                    [
                        (header::CONTENT_TYPE, "text/xml"),
                        (header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600"),
                    ],
                    cached.clone(),
                );
            }
        }
    }

    let site_url = crate::helpers::get_site_url();
    let site_url = site_url.trim_end_matches('/').to_string();

    let commerce_enabled = state
        .settings
        .get_bool("commerce_enabled")
        .await
        .unwrap_or(false);

    // Run all MAX(updated_at/created_at) queries concurrently
    let posts_fut = async {
        sqlx::query_scalar::<_, Option<NaiveDateTime>>(
            "SELECT MAX(updated_at) FROM posts WHERE status = 'published' AND type = 'post'",
        )
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None)
        .flatten()
    };
    let pages_fut = async {
        sqlx::query_scalar::<_, Option<NaiveDateTime>>(
            "SELECT MAX(updated_at) FROM posts WHERE status = 'published' AND type = 'page'",
        )
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None)
        .flatten()
    };
    let tags_fut = async {
        sqlx::query_scalar::<_, Option<NaiveDateTime>>(
            "SELECT MAX(updated_at) FROM tags WHERE visibility = 'public'",
        )
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None)
        .flatten()
    };
    let authors_fut = async {
        sqlx::query_scalar::<_, Option<NaiveDateTime>>(
            "SELECT MAX(updated_at) FROM users WHERE status != 'inactive'",
        )
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None)
        .flatten()
    };
    let products_fut = async {
        if commerce_enabled {
            sqlx::query_scalar::<_, Option<NaiveDateTime>>(
                "SELECT MAX(created_at) FROM cartanza_products",
            )
            .fetch_optional(&state.db)
            .await
            .unwrap_or(None)
            .flatten()
        } else {
            None
        }
    };
    let collections_fut = async {
        if commerce_enabled {
            sqlx::query_scalar::<_, Option<NaiveDateTime>>(
                "SELECT MAX(created_at) FROM cartanza_collections",
            )
            .fetch_optional(&state.db)
            .await
            .unwrap_or(None)
            .flatten()
        } else {
            None
        }
    };

    let (
        posts_last_mod,
        pages_last_mod,
        tags_last_mod,
        authors_last_mod,
        products_last_mod,
        collections_last_mod,
    ) = tokio::join!(
        posts_fut,
        pages_fut,
        tags_fut,
        authors_fut,
        products_fut,
        collections_fut
    );

    let mut resources = vec![
        ("pages", pages_last_mod),
        ("posts", posts_last_mod),
        ("authors", authors_last_mod),
        ("tags", tags_last_mod),
    ];

    if commerce_enabled {
        resources.push(("cartanzaproducts", products_last_mod));
        resources.push(("cartanzacollections", collections_last_mod));
    }

    let mut sitemap_xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#,
    );

    for (name, last_mod) in resources {
        let date_str = format_date_iso(last_mod);
        sitemap_xml.push_str(&format!(
            r#"<sitemap><loc>{}/sitemap-{}.xml</loc><lastmod>{}</lastmod></sitemap>"#,
            site_url, name, date_str
        ));
    }

    sitemap_xml.push_str("</sitemapindex>");

    let sitemap_bytes = axum::body::Bytes::from(sitemap_xml);
    if sitemap_bytes.len() <= SITEMAP_CACHE_MAX_ENTRY_BYTES {
        let mut guard = SITEMAP_CACHE.write().await;
        guard.insert("index".to_string(), (std::time::Instant::now(), sitemap_bytes.clone()));
    }

    (
        [
            (header::CONTENT_TYPE, "text/xml"),
            (header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600"),
        ],
        sitemap_bytes,
    )
}

pub async fn sitemap_resource(
    State(state): State<Arc<AppState>>,
    Path(resource_type): Path<String>,
) -> Response {
    // Fast path: serve cached sitemap resource within 5-minute TTL
    {
        let guard = SITEMAP_CACHE.read().await;
        if let Some((ts, ref cached)) = guard.get(&resource_type) {
            if ts.elapsed() < SITEMAP_CACHE_TTL {
                return (
                    [
                        (header::CONTENT_TYPE, "text/xml"),
                        (header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600"),
                    ],
                    cached.clone(),
                )
                    .into_response();
            }
        }
    }

    let site_url = crate::helpers::get_site_url();
    let site_url = site_url.trim_end_matches('/').to_string();

    let commerce_enabled = state
        .settings
        .get_bool("commerce_enabled")
        .await
        .unwrap_or(false);

    // Check which type
    let content = match resource_type.as_str() {
        "pages" => generate_posts_sitemap(&state, &site_url, "page").await,
        "posts" => generate_posts_sitemap(&state, &site_url, "post").await,
        "tags" => generate_tags_sitemap(&state, &site_url).await,
        "authors" => generate_authors_sitemap(&state, &site_url).await,
        "cartanzaproducts" if commerce_enabled => generate_products_sitemap(&state, &site_url).await,
        "cartanzacollections" if commerce_enabled => generate_collections_sitemap(&state, &site_url).await,
        _ => return (axum::http::StatusCode::NOT_FOUND, "Sitemap not found").into_response(),
    };

    let content_bytes = axum::body::Bytes::from(content);
    if content_bytes.len() <= SITEMAP_CACHE_MAX_ENTRY_BYTES {
        let mut guard = SITEMAP_CACHE.write().await;
        guard.insert(resource_type, (std::time::Instant::now(), content_bytes.clone()));
    }

    (
        [
            (header::CONTENT_TYPE, "text/xml"),
            (header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600"),
        ],
        content_bytes,
    )
        .into_response()
}

async fn generate_posts_sitemap(state: &AppState, site_url: &str, post_type: &str) -> String {
    let rows = sqlx::query!(
        r#"SELECT slug as "slug!", updated_at, published_at, feature_image FROM posts WHERE status = 'published' AND type = ? ORDER BY published_at DESC LIMIT 50000"#,
        post_type
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    build_urlset(
        site_url,
        rows.into_iter().map(|r| {
            let date = r.updated_at.or(r.published_at);
            let url = format!("{}/{}", site_url, r.slug);
            (url, date, r.feature_image)
        }),
    )
}

async fn generate_tags_sitemap(state: &AppState, site_url: &str) -> String {
    let rows = sqlx::query!(
        r#"SELECT slug as "slug!", updated_at, created_at as "created_at!", feature_image FROM tags WHERE visibility = 'public' ORDER BY created_at DESC LIMIT 50000"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    build_urlset(
        site_url,
        rows.into_iter().map(|r| {
            let url = format!("{}/tag/{}", site_url, r.slug);
            (url, r.updated_at.or(Some(r.created_at)), r.feature_image)
        }),
    )
}

async fn generate_authors_sitemap(state: &AppState, site_url: &str) -> String {
    let rows = sqlx::query!(
        r#"SELECT slug as "slug!", updated_at, created_at as "created_at!", profile_image FROM users WHERE status != 'inactive' ORDER BY created_at DESC LIMIT 50000"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    build_urlset(
        site_url,
        rows.into_iter().map(|r| {
            let url = format!("{}/author/{}", site_url, r.slug);
            (url, r.updated_at.or(Some(r.created_at)), r.profile_image)
        }),
    )
}

async fn generate_products_sitemap(state: &AppState, site_url: &str) -> String {
    let rows = sqlx::query!(
        r#"SELECT p.slug as "slug!", p.created_at as "created_at!", 
           (SELECT src FROM cartanza_product_images WHERE products_id = p.id ORDER BY position ASC LIMIT 1) as feature_image
           FROM cartanza_products p 
           ORDER BY p.created_at DESC LIMIT 50000"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    build_urlset(
        site_url,
        rows.into_iter().map(|r| {
            let url = format!("{}/products/{}", site_url, r.slug);
            let img = r.feature_image.map(|i| {
                if i.starts_with("http://") || i.starts_with("https://") {
                    i
                } else {
                    format!("/content/images/products/{}", i)
                }
            });
            (url, Some(r.created_at), img)
        }),
    )
}

async fn generate_collections_sitemap(state: &AppState, site_url: &str) -> String {
    let rows = sqlx::query!(
        r#"SELECT slug as "slug!", created_at as "created_at!", image_src FROM cartanza_collections ORDER BY created_at DESC LIMIT 50000"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    build_urlset(
        site_url,
        rows.into_iter().map(|r| {
            let url = format!("{}/collections/{}", site_url, r.slug);
            let img = if r.image_src.is_empty() { 
                None 
            } else if r.image_src.starts_with("http://") || r.image_src.starts_with("https://") {
                Some(r.image_src)
            } else { 
                Some(format!("/content/images/products/{}", r.image_src)) 
            };
            (url, Some(r.created_at), img)
        }),
    )
}

fn build_urlset<I>(site_url: &str, items: I) -> String
where
    I: Iterator<Item = (String, Option<NaiveDateTime>, Option<String>)>,
{
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">"#,
    );

    for (loc, last_mod, image) in items {
        let date_str = format_date_iso(last_mod);
        xml.push_str("<url>");
        xml.push_str(&format!("<loc>{}</loc>", escape_xml(&loc)));
        xml.push_str(&format!("<lastmod>{}</lastmod>", date_str));

        if let Some(img_path) = image {
            if !img_path.is_empty() {
                // Ensure absolute URL for image
                let img_url = img_path.replace("__GHOST_URL__", site_url);
                let img_url = if img_url.starts_with("http") {
                    img_url
                } else {
                    format!("{}{}{}", site_url, if img_url.starts_with('/') { "" } else { "/" }, img_url)
                };

                // Normalize URL (sanitize ..)
                let img_url = if let Ok(parsed) = url::Url::parse(&img_url) {
                    parsed.to_string()
                } else {
                    img_url
                };

                xml.push_str(&format!(
                    r#"<image:image><image:loc>{}</image:loc></image:image>"#,
                    escape_xml(&img_url)
                ));
            }
        }

        xml.push_str("</url>");
    }

    xml.push_str("</urlset>");
    xml
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn test_escape_xml() {
        assert_eq!(escape_xml("cats & dogs"), "cats &amp; dogs");
        assert_eq!(escape_xml("<script>"), "&lt;script&gt;");
        assert_eq!(escape_xml("\"quote\""), "&quot;quote&quot;");
        assert_eq!(escape_xml("'apos'"), "&apos;apos&apos;");
    }

    #[test]
    fn test_format_date_iso() {
        let dt = NaiveDate::from_ymd_opt(2023, 10, 27)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let formatted = format_date_iso(Some(dt));
        assert_eq!(formatted, "2023-10-27T12:00:00Z");

        let now_formatted = format_date_iso(None);
        assert!(now_formatted.contains("T"));
        assert!(now_formatted.ends_with("Z"));
    }

    #[test]
    fn test_build_urlset() {
        let site_url = "https://example.com";
        let items = vec![
            (
                "https://example.com/post-1".to_string(),
                NaiveDate::from_ymd_opt(2023, 1, 1)
                    .unwrap()
                    .and_hms_opt(0, 0, 0),
                Some("https://example.com/img1.jpg".to_string()),
            ),
            ("https://example.com/post-2".to_string(), None, None),
            (
                "https://example.com/post-3".to_string(),
                None,
                Some("__GHOST_URL__/content/images/site.png".to_string()),
            ),
            (
                "https://example.com/post-4".to_string(),
                None,
                Some("/content/images/products/../../images/2026/02/pic.jpg".to_string()),
            ),
        ];

        let xml = build_urlset(site_url, items.into_iter());
        assert!(xml.contains("<loc>https://example.com/post-1</loc>"));
        assert!(xml.contains("<lastmod>2023-01-01T00:00:00Z</lastmod>"));
        assert!(xml.contains("<image:loc>https://example.com/img1.jpg</image:loc>"));
        assert!(xml.contains("<loc>https://example.com/post-2</loc>"));
        assert!(xml.contains("<loc>https://example.com/post-3</loc>"));
        assert!(xml.contains("<image:loc>https://example.com/content/images/site.png</image:loc>"));
        assert!(xml.contains("<image:loc>https://example.com/content/images/2026/02/pic.jpg</image:loc>"));
        assert!(xml.ends_with("</urlset>"));
    }
}

