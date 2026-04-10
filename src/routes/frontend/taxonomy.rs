//! Taxonomy routes - Tag and author pages.
//! 
//! Handles tag and author archive pages:
//! - Tag pages (list posts by tag)
//! - Author pages (list posts by author)
//! - Tag/author edit pages in admin

use crate::models::*;
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
};
use sqlx::{mysql::MySqlRow, FromRow};
use serde_json::json;
use std::sync::Arc;

// Helper to determine taxonomy type
#[derive(Debug, Clone, PartialEq)]
pub enum TaxonomyType {
    Tag,
    Author,
}

impl TaxonomyType {
    fn as_str(&self) -> &'static str {
        match self {
            TaxonomyType::Tag => "tag",
            TaxonomyType::Author => "author",
        }
    }
}

pub async fn get_tag(
    state: State<Arc<AppState>>,
    slug: Path<String>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    handle_taxonomy(state, TaxonomyType::Tag, slug.0, 1, preview, member).await
}

pub async fn get_tag_page(
    state: State<Arc<AppState>>,
    Path((slug, page)): Path<(String, u32)>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    handle_taxonomy(state, TaxonomyType::Tag, slug, page, preview, member).await
}

pub async fn get_author(
    state: State<Arc<AppState>>,
    slug: Path<String>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    handle_taxonomy(state, TaxonomyType::Author, slug.0, 1, preview, member).await
}

pub async fn get_author_page(
    state: State<Arc<AppState>>,
    Path((slug, page)): Path<(String, u32)>,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    handle_taxonomy(state, TaxonomyType::Author, slug, page, preview, member).await
}

pub async fn get_tag_edit(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Response {
    if state.is_dev {
        // Simplified check, ideally check config "admin:redirects"
        return Redirect::temporary(&format!("/ghost/#/tags/{}", slug)).into_response();
    }
    Redirect::temporary(&format!("/ghost/#/tags/{}", slug)).into_response()
}

pub async fn get_author_edit(
    State(_state): State<Arc<AppState>>,
    Path(slug): Path<String>,
) -> Response {
    // Assuming admin redirect structure
    Redirect::temporary(&format!("/ghost/#/staff/{}", slug)).into_response()
}

async fn handle_taxonomy(
    State(state): State<Arc<AppState>>,
    taxonomy_type: TaxonomyType,
    slug: String,
    page: u32,
    preview: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> impl IntoResponse {
    // 1. Validate slug (required, valid format, max length)
    if slug.is_empty() {
        return crate::routes::render_error(
            &state,
            StatusCode::BAD_REQUEST,
            "Slug is required",
            member.map(|m| m.0 .0),
        )
        .await;
    }
    if slug.len() > 100 {
        return crate::routes::render_error(
            &state,
            StatusCode::BAD_REQUEST,
            "Slug too long",
            member.map(|m| m.0 .0),
        )
        .await;
    }
    if !crate::validation::validate_slug(&slug) {
        return crate::routes::render_error(
            &state,
            StatusCode::BAD_REQUEST,
            "Invalid slug format",
            member.map(|m| m.0 .0),
        )
        .await;
    }

    let limit = 15; // Default posts per page
    let offset = (page - 1) * limit;

    let member_val = member.map(|m| m.0 .0);

    // 2. Validate page number
    if page == 0 {
        return crate::routes::render_error(
            &state,
            StatusCode::BAD_REQUEST,
            "Page must be >= 1",
            member_val,
        )
        .await;
    }

    // 3. Fetch the taxonomy resource (Tag or Author)
    let resource_json = match taxonomy_type {
        TaxonomyType::Tag => {
            let tag: Option<Tag> = sqlx::query(
                "SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url FROM tags WHERE slug = ? LIMIT 1"
            )
            .bind(&slug)
            .fetch_optional(&state.db)
            .await
            .unwrap()
            .map(|row: MySqlRow| Tag::from_row(&row).unwrap_or_default());

            if let Some(t) = tag {
                if slug == "cartanza" {
                    println!("DEBUG cartanza: Tag found: {:?}", t);
                }
                json!(t)
            } else {
                if slug == "cartanza" {
                    println!("DEBUG cartanza: Tag NOT found for slug '{}'", slug);
                }
                return crate::routes::render_error(
                    &state,
                    StatusCode::NOT_FOUND,
                    "Tag not found",
                    member_val,
                )
                .await;
            }
        }
        TaxonomyType::Author => {
            // Reusing Author struct logic, query users table usually
            let author: Option<Author> = sqlx::query_as(
                "SELECT id, name, slug, email, profile_image, cover_image, bio, website, location, facebook, twitter, meta_title, meta_description, status FROM users WHERE slug = ? AND status != 'inactive' LIMIT 1"
            )
            .bind(&slug)
            .fetch_optional(&state.db)
            .await
            .unwrap();

            if let Some(mut a) = author {
                a.url = format!("/author/{}", a.slug);
                json!(a)
            } else {
                return crate::routes::render_error(
                    &state,
                    StatusCode::NOT_FOUND,
                    "Author not found",
                    member_val,
                )
                .await;
            }
        }
    };

    // 2. Fetch posts associated with this taxonomy
    // PostEntryRaw is complex, copied logic from post.rs or similar would be best.
    // For simplicity, we select basic fields or we need to join.
    // NOTE: This query is simplified. In production, we need full PostEntryRaw with authors.

    let posts_query = match taxonomy_type {
        TaxonomyType::Tag => format!(
            r#"
            SELECT p.id, p.uuid, p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured, p.type, p.status, p.locale,
            p.visibility, p.email_recipient_filter, p.created_at, p.created_by,
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image, p.lexical,
            pm.og_image, pm.og_title, pm.og_description,
            pm.twitter_image, pm.twitter_title, pm.twitter_description,
            pm.meta_title, pm.meta_description, pm.email_subject,
            pm.frontmatter, pm.feature_image_alt, pm.feature_image_caption,
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', u.id,
                    'name', u.name,
                    'slug', u.slug,
                    'email', u.email,
                    'profile_image', u.profile_image,
                    'cover_image', u.cover_image,
                    'bio', u.bio,
                    'website', u.website,
                    'location', u.location,
                    'facebook', u.facebook,
                    'twitter', u.twitter,
                    'meta_title', u.meta_title,
                    'meta_description', u.meta_description,
                    'status', u.status
                ))
                FROM users u
                INNER JOIN posts_authors pa ON u.id = pa.author_id
                WHERE pa.post_id = p.id
                ORDER BY pa.sort_order ASC),
                JSON_ARRAY()
            ) as authors_json,
            (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t2.id, 'name', t2.name, 'slug', t2.slug, 'visibility', t2.visibility))
             FROM tags t2
             INNER JOIN posts_tags pt2 ON t2.id = pt2.tag_id
             WHERE pt2.post_id = p.id
             ORDER BY pt2.sort_order ASC) as tags_json,
            p.plaintext
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            INNER JOIN posts_tags pt ON p.id = pt.post_id
            INNER JOIN tags t ON pt.tag_id = t.id
            WHERE t.slug = ? AND p.status = 'published' AND p.type = 'post'
            ORDER BY p.published_at DESC
            LIMIT ? OFFSET ?
            "#
        ),
        TaxonomyType::Author => format!(
            r#"
            SELECT p.id, p.uuid, p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured, p.type, p.status, p.locale,
            p.visibility, p.email_recipient_filter, p.created_at, p.created_by,
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image, p.plaintext, p.lexical,
            pm.og_image, pm.og_title, pm.og_description,
            pm.twitter_image, pm.twitter_title, pm.twitter_description,
            pm.meta_title, pm.meta_description, pm.email_subject,
            pm.frontmatter, pm.feature_image_alt, pm.feature_image_caption,
            COALESCE(
                 (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', u.id,
                    'name', u.name,
                    'slug', u.slug,
                    'email', u.email,
                    'profile_image', u.profile_image,
                    'cover_image', u.cover_image,
                    'bio', u.bio,
                    'website', u.website,
                    'location', u.location,
                    'facebook', u.facebook,
                    'twitter', u.twitter,
                    'meta_title', u.meta_title,
                    'meta_description', u.meta_description,
                    'status', u.status
                ))
                FROM users u
                INNER JOIN posts_authors pa ON u.id = pa.author_id
                WHERE pa.post_id = p.id
                ORDER BY pa.sort_order ASC),
                JSON_ARRAY()
            ) as authors_json,
            (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t2.id, 'name', t2.name, 'slug', t2.slug, 'visibility', t2.visibility))
             FROM tags t2
             INNER JOIN posts_tags pt2 ON t2.id = pt2.tag_id
             WHERE pt2.post_id = p.id
             ORDER BY pt2.sort_order ASC) as tags_json
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            INNER JOIN posts_authors pa_main ON p.id = pa_main.post_id
            INNER JOIN users u_main ON pa_main.author_id = u_main.id
            WHERE u_main.slug = ? AND p.status = 'published' AND p.type = 'post'
            ORDER BY p.published_at DESC
            LIMIT ? OFFSET ?
            "#
        ),
    };

    println!("DEBUG: Taxonomy slug: {}, type: {:?}", slug, taxonomy_type);

    let raw_posts: Vec<PostEntryRaw> = sqlx::query_as(&posts_query)
        .bind(&slug)
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.db)
        .await
        .unwrap_or_else(|e| {
            println!("DEBUG: Query error in handle_taxonomy: {}", e);
            Vec::new()
        });

    println!("DEBUG: Raw posts found: {}", raw_posts.len());

    let posts: Vec<PostEntry> = raw_posts
        .into_iter()
        .map(|raw| {
            let title = raw.title.clone().unwrap_or_else(|| "No title".to_string());
            let authors: Vec<Author> = match serde_json::from_value(raw.authors_json.clone()) {
                Ok(a) => a,
                Err(e) => {
                    println!("DEBUG: Error deserializing authors for post {}: {}", title, e);
                    Vec::new()
                }
            };
            println!("DEBUG: Processing post: {}", title);
            PostEntry::from_raw(raw, authors)
        })
        .collect();

    // Pagination data
    // Count total
    let count_query = match taxonomy_type {
        TaxonomyType::Tag => "SELECT COUNT(*) FROM posts p JOIN posts_tags pt ON p.id = pt.post_id JOIN tags t ON pt.tag_id = t.id WHERE t.slug = ? AND p.status = 'published' AND p.type = 'post'",
        TaxonomyType::Author => "SELECT COUNT(*) FROM posts p JOIN posts_authors pa ON p.id = pa.post_id JOIN users u ON pa.author_id = u.id WHERE u.slug = ? AND p.status = 'published' AND p.type = 'post'",
    };

    let total: i64 = sqlx::query_scalar(count_query)
        .bind(&slug)
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);

    if slug == "cartanza" {
        println!("DEBUG cartanza: Total posts count for tag '{}': {}", slug, total);
    }

    println!("DEBUG: Total posts count for tag/author: {}", total);

    let pages = (total as f64 / limit as f64).ceil() as u32;
    // todo: prev/next, limit, total, page
    let pagination = json!({
        "page": page,
        "pages": pages,
        "total": total,
        "limit": limit,
        "prev": if page > 1 { Some(page - 1) } else { None },
        "next": if page < pages { Some(page + 1) } else { None },
    });

    // data key is dynamic: 'tag' or 'author'
    // context: ['tag'] or ['author']
    let mut data = json!({
        "posts": posts,
        "pagination": pagination,
        "relativeUrl": format!("/{}/{}", taxonomy_type.as_str(), slug),
        "context": [taxonomy_type.as_str()]
    });

    if let serde_json::Value::Object(ref mut map) = data {
        map.insert(taxonomy_type.as_str().to_string(), resource_json);
    }

    // Template selection
    // Ghost checks: tag-:slug.hbs, tag.hbs, index.hbs
    // Here we just use tag.hbs or author.hbs for now, relying on render_template fallback if we implemented it,
    // but render_template usually just takes one name.
    // For now: try 'tag' or 'author'.

    let template_name = taxonomy_type.as_str();

    let rendered = render_template(&state, template_name, data, None, member_val, preview.map(|p| p.0),
    )
    .await;
    Html(rendered).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_taxonomy_type_as_str() {
        assert_eq!(TaxonomyType::Tag.as_str(), "tag");
        assert_eq!(TaxonomyType::Author.as_str(), "author");
    }
}
