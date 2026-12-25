//! RSS routes - RSS/Atom feed endpoints.
//! 
//! Generates RSS feeds for blog content:
//! - Main blog RSS
//! - Tag RSS feeds
//! - Author RSS feeds

use crate::models::*;
use crate::validation;
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
};
use chrono::TimeZone;
use std::sync::Arc;

// Helper to format date for RSS (RFC-822)
fn format_date(date: chrono::NaiveDateTime) -> String {
    // Assuming UTC for simplicity, or we could look into timezone settings
    chrono::Utc.from_utc_datetime(&date).to_rfc2822()
}

fn generate_rss_xml(
    site_url: &str,
    title: &str,
    description: &str,
    link: &str,
    posts: Vec<PostEntry>,
) -> String {
    let escape_cdata = |s: &str| s.replace("]]>", "]]]]><![CDATA[>");
    let escape_xml = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    };

    let mut rss = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    rss.push_str("<rss xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:content=\"http://purl.org/rss/1.0/modules/content/\" xmlns:atom=\"http://www.w3.org/2005/Atom\" version=\"2.0\" xmlns:media=\"http://search.yahoo.com/mrss/\">\n");
    rss.push_str("<channel>\n");

    rss.push_str(&format!("<title><![CDATA[{}]]></title>\n", escape_cdata(title)));
    rss.push_str(&format!(
        "<description><![CDATA[{}]]></description>\n",
        escape_cdata(description)
    ));
    rss.push_str(&format!("<link>{}</link>\n", escape_xml(link)));
    rss.push_str(&format!(
        "<atom:link href=\"{}/rss/\" rel=\"self\" type=\"application/rss+xml\" />\n",
        escape_xml(site_url.trim_end_matches('/'))
    )); // Approximate self link
    rss.push_str("<generator>Ghost 5.82</generator>\n");
    rss.push_str("<lastBuildDate>");
    rss.push_str(&chrono::Utc::now().to_rfc2822());
    rss.push_str("</lastBuildDate>\n");
    rss.push_str(&format!("<ttl>60</ttl>\n"));

    for post in posts {
        if let (Some(post_slug), Some(post_title), Some(published_at)) =
            (&post.slug, &post.title, post.published_at)
        {
            rss.push_str("<item>\n");
            rss.push_str(&format!("<title><![CDATA[{}]]></title>\n", escape_cdata(post_title)));

            // Description is usually excerpt
            if let Some(excerpt) = &post.custom_excerpt.or(post.excerpt.clone()) {
                rss.push_str(&format!(
                    "<description><![CDATA[{}]]></description>\n",
                    escape_cdata(excerpt)
                ));
            } else if let Some(_html) = &post.html {
                // Truncating HTML for description is hard without a library, maybe just use empty or simple strip
                // For now, let's just skip if no excerpt
            }

            rss.push_str(&format!(
                "<link>{}/{}</link>\n",
                escape_xml(site_url.trim_end_matches('/')),
                escape_xml(post_slug)
            ));
            rss.push_str(&format!(
                "<guid isPermaLink=\"false\">{}/{}</guid>\n",
                escape_xml(site_url.trim_end_matches('/')),
                escape_xml(&post.uuid)
            )); // UUID as guid often used in Ghost
            rss.push_str(&format!(
                "<pubDate>{}</pubDate>\n",
                format_date(published_at)
            ));

            if let Some(html) = &post.html {
                rss.push_str(&format!(
                    "<content:encoded><![CDATA[{}]]></content:encoded>\n",
                    escape_cdata(html)
                ));
            }

            // Categories (Tags) - we need to fetch them ideally, or if PostEntry had them.
            // PostEntry doesn't seem to have tags explicitly loaded in common queries yet, but we can skip or add later.

            rss.push_str("</item>\n");
        }
    }

    rss.push_str("</channel>\n");
    rss.push_str("</rss>");

    rss
}

static MAIN_RSS_CACHE: std::sync::LazyLock<
    tokio::sync::RwLock<Option<(std::time::Instant, axum::body::Bytes)>>,
> = std::sync::LazyLock::new(|| tokio::sync::RwLock::new(None));
const RSS_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(300);
const RSS_CACHE_MAX_BYTES: usize = 512 * 1024;

pub async fn sweep_expired_cache() {
    let mut guard = MAIN_RSS_CACHE.write().await;
    if let Some((ts, _)) = guard.as_ref() {
        if ts.elapsed() >= RSS_CACHE_TTL {
            *guard = None;
        }
    }
}

pub async fn main_rss(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    // Fast path: serve cached main RSS feed within 5-minute TTL (zero-copy Bytes clone)
    {
        let guard = MAIN_RSS_CACHE.read().await;
        if let Some((ts, ref cached_xml)) = *guard {
            if ts.elapsed() < RSS_CACHE_TTL {
                return (
                    [
                        (header::CONTENT_TYPE, "application/rss+xml; charset=UTF-8"),
                        (header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600"),
                    ],
                    cached_xml.clone(),
                );
            }
        }
    }

    let site_url = crate::helpers::get_site_url();
    let site_title = state
        .settings
        .get_string("title")
        .await
        .unwrap_or_default()
        .unwrap_or_else(|| "Ghost Site".to_string());
    let site_description = state
        .settings
        .get_string("description")
        .await
        .unwrap_or_default()
        .unwrap_or_else(|| "".to_string());

    let posts = fetch_rss_posts(&state, None, None).await;

    let xml = axum::body::Bytes::from(generate_rss_xml(
        &site_url,
        &site_title,
        &site_description,
        &site_url,
        posts,
    ));

    if xml.len() <= RSS_CACHE_MAX_BYTES {
        let mut guard = MAIN_RSS_CACHE.write().await;
        *guard = Some((std::time::Instant::now(), xml.clone()));
    }

    (
        [
            (header::CONTENT_TYPE, "application/rss+xml; charset=UTF-8"),
            (header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600"),
        ],
        xml,
    )
}

pub async fn tag_rss(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    if slug.is_empty() {
        return (StatusCode::BAD_REQUEST, "Slug is required").into_response();
    }
    if slug.len() > 100 {
        return (StatusCode::BAD_REQUEST, "Slug too long").into_response();
    }
    if !validation::validate_slug(&slug) {
        return (StatusCode::BAD_REQUEST, "Invalid slug").into_response();
    }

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
    let site_title = state
        .settings
        .get_string("title")
        .await
        .unwrap_or_default()
        .unwrap_or_else(|| "Ghost Site".to_string());

    // Fetch Tag info
    let tag = sqlx::query!(
        r#"SELECT name as "name!" FROM tags WHERE slug = ? LIMIT 1"#,
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or_default();

    if let Some(t) = tag {
        let title = format!("{} - {}", t.name, site_title);
        let link = format!("{}/tag/{}", site_url.trim_end_matches('/'), slug);
        let posts = fetch_rss_posts(&state, Some(slug), None).await;
        // Tag RSS description is usually empty or same as site? Ghost uses empty or tag description often.
        // For now empty string as before.
        let xml = generate_rss_xml(&site_url, &title, "", &link, posts);
        (
            [(header::CONTENT_TYPE, "application/rss+xml; charset=UTF-8")],
            xml,
        )
            .into_response()
    } else {
        (StatusCode::NOT_FOUND, "Tag not found").into_response()
    }
}

pub async fn author_rss(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    if slug.is_empty() {
        return (StatusCode::BAD_REQUEST, "Slug is required").into_response();
    }
    if slug.len() > 100 {
        return (StatusCode::BAD_REQUEST, "Slug too long").into_response();
    }
    if !validation::validate_slug(&slug) {
        return (StatusCode::BAD_REQUEST, "Invalid slug").into_response();
    }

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
    let site_title = state
        .settings
        .get_string("title")
        .await
        .unwrap_or_default()
        .unwrap_or_else(|| "Ghost Site".to_string());

    // Fetch Author info
    let author = sqlx::query!(
        r#"SELECT name as "name!" FROM users WHERE slug = ? LIMIT 1"#,
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or_default();

    if let Some(a) = author {
        let title = format!("{} - {}", a.name, site_title);
        let link = format!("{}/author/{}", site_url.trim_end_matches('/'), slug);
        let posts = fetch_rss_posts(&state, None, Some(slug)).await;
        let xml = generate_rss_xml(&site_url, &title, "", &link, posts);
        (
            [(header::CONTENT_TYPE, "application/rss+xml; charset=UTF-8")],
            xml,
        )
            .into_response()
    } else {
        (StatusCode::NOT_FOUND, "Author not found").into_response()
    }
}

// Shared fetch function
async fn fetch_rss_posts(
    state: &AppState,
    tag_slug: Option<String>,
    author_slug: Option<String>,
) -> Vec<PostEntry> {
    let _limit = 15;

    // We need a way to construct the query dynamically or match
    // Simplified: 3 branches

    let raw_posts: Result<Vec<PostEntryRaw>, sqlx::Error> = if let Some(t_slug) = tag_slug {
        sqlx::query_as!(
            PostEntryRaw,
            r#"
            SELECT p.id as "id!", p.uuid as "uuid!", p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured as "featured!", p.type as "type!", p.status as "status!", p.locale,
            p.visibility as "visibility!", p.email_recipient_filter, p.created_at as "created_at!", p.created_by as "created_by!",
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image as "show_title_and_feature_image!", p.plaintext, p.lexical,
            pm.og_image, pm.og_title, pm.og_description,
            pm.twitter_image, pm.twitter_title, pm.twitter_description,
            pm.meta_title, pm.meta_description, pm.email_subject,
            pm.frontmatter, pm.feature_image_alt, pm.feature_image_caption,
            '[]' as "authors_json: serde_json::Value",
            NULL as "tags_json: serde_json::Value"
        FROM posts p
        LEFT JOIN posts_meta pm ON p.id = pm.post_id
            INNER JOIN posts_tags pt ON p.id = pt.post_id
            INNER JOIN tags t ON pt.tag_id = t.id
            WHERE t.slug = ? AND p.status = 'published' AND p.type = 'post'
            ORDER BY p.published_at DESC
            LIMIT 15
            "#,
            t_slug
        )
        .fetch_all(&state.db)
        .await
    } else if let Some(a_slug) = author_slug {
        sqlx::query_as!(
            PostEntryRaw,
            r#"
            SELECT p.id as "id!", p.uuid as "uuid!", p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured as "featured!", p.type as "type!", p.status as "status!", p.locale,
            p.visibility as "visibility!", p.email_recipient_filter, p.created_at as "created_at!", p.created_by as "created_by!",
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image as "show_title_and_feature_image!", p.plaintext, p.lexical,
            pm.og_image, pm.og_title, pm.og_description,
            pm.twitter_image, pm.twitter_title, pm.twitter_description,
            pm.meta_title, pm.meta_description, pm.email_subject,
            pm.frontmatter, pm.feature_image_alt, pm.feature_image_caption,
            '[]' as "authors_json: serde_json::Value",
            NULL as "tags_json: serde_json::Value"
        FROM posts p
        LEFT JOIN posts_meta pm ON p.id = pm.post_id
            INNER JOIN posts_authors pa ON p.id = pa.post_id
            INNER JOIN users u ON pa.author_id = u.id
            WHERE u.slug = ? AND p.status = 'published' AND p.type = 'post'
            ORDER BY p.published_at DESC
            LIMIT 15
            "#,
            a_slug
        )
        .fetch_all(&state.db)
        .await
    } else {
        sqlx::query_as!(
            PostEntryRaw,
            r#"
            SELECT p.id as "id!", p.uuid as "uuid!", p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured as "featured!", p.type as "type!", p.status as "status!", p.locale,
            p.visibility as "visibility!", p.email_recipient_filter, p.created_at as "created_at!", p.created_by as "created_by!",
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image as "show_title_and_feature_image!", p.plaintext, p.lexical,
            pm.og_image, pm.og_title, pm.og_description,
            pm.twitter_image, pm.twitter_title, pm.twitter_description,
            pm.meta_title, pm.meta_description, pm.email_subject,
            pm.frontmatter, pm.feature_image_alt, pm.feature_image_caption,
            '[]' as "authors_json: serde_json::Value",
            NULL as "tags_json: serde_json::Value"
        FROM posts p
        LEFT JOIN posts_meta pm ON p.id = pm.post_id
            WHERE p.status = 'published' AND p.type = 'post'
            ORDER BY p.published_at DESC
            LIMIT 15
            "#
        )
        .fetch_all(&state.db)
        .await
    };

    match raw_posts {
        Ok(raw_list) => {
            raw_list
                .into_iter()
                .map(|raw| {
                    // We didn't fetch authors for RSS to save query complexity, as typically RSS uses simpler data
                    // PostEntry::from_raw expects authors, we can pass empty
                    PostEntry::from_raw(raw, vec![])
                })
                .collect()
        }
        Err(_) => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn test_format_date() {
        let dt = NaiveDate::from_ymd_opt(2023, 10, 27)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let formatted = format_date(dt);
        // RFC 2822: Fri, 27 Oct 2023 12:00:00 +0000
        assert!(formatted.contains("27 Oct 2023"));
        assert!(formatted.contains("12:00:00"));
    }

    #[test]
    fn test_generate_rss_xml() {
        let site_url = "https://example.com";
        let posts = vec![PostEntry {
            id: "1".to_string(),
            uuid: "uuid-1".to_string(),
            title: Some("Test Post".to_string()),
            slug: Some("test-post".to_string()),
            html: Some("<p>Hello</p>".to_string()),
            comment_id: None,
            feature_image: None,
            featured: false,
            r#type: "post".to_string(),
            status: "published".to_string(),
            locale: None,
            visibility: "public".to_string(),
            email_recipient_filter: None,
            created_at: NaiveDate::from_ymd_opt(2023, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
            created_by: "1".to_string(),
            updated_at: None,
            updated_by: None,
            published_at: Some(
                NaiveDate::from_ymd_opt(2023, 1, 1)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap(),
            ),
            published_by: None,
            custom_excerpt: None,
            codeinjection_head: None,
            codeinjection_foot: None,
            custom_template: None,
            canonical_url: None,
            newsletter_id: None,
            show_title_and_feature_image: true,
            authors: vec![],
            tags: vec![],
            primary_tag: None,
            excerpt: None,
            url: "https://example.com/test-post".to_string(),
            access: true,
            lexical: None,
            plaintext: None,
            feature_image_alt: None,
            feature_image_caption: None,
            meta_title: None,
            meta_description: None,
        }];

        let xml = generate_rss_xml(
            site_url,
            "Site Title",
            "Description",
            "https://example.com",
            posts,
        );

        assert!(xml.contains("<title><![CDATA[Site Title]]></title>"));
        assert!(xml.contains("<title><![CDATA[Test Post]]></title>"));
        assert!(xml.contains("<link>https://example.com/test-post</link>"));
        assert!(xml.contains("<content:encoded><![CDATA[<p>Hello</p>]]></content:encoded>"));
        assert!(xml.ends_with("</rss>"));
    }
}
