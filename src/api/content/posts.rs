//! Content API: Posts endpoint.
//! 
//! Read-only endpoint for retrieving published blog posts.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - `GET /posts` - List posts with pagination
//! - `GET /posts/{id}` - Get single post by ID
//! - `GET /posts/slug/{slug}` - Get single post by slug
//! 
//! # Query Parameters
//! - `limit` - Number of posts to return (default: 15)
//! - `page` - Page number for pagination
//! - `include` - Related data to include (authors, tags)
//! - `filter` - Filter expression (e.g., status:published)

use crate::api::api_models::{GhostPost, PostEntryRaw};
use crate::api::common::{build_ghost_response, filter_vec, GhostParams};
use crate::models::AppState;
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn browse_posts(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let limit = params.get_limit();
    let offset = params.get_offset();

    let raw_posts: Vec<PostEntryRaw> = sqlx::query_as!(
        PostEntryRaw,
        r#"
        SELECT
            p.id as "id!", p.uuid as "uuid!", p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured as "featured!", p.type as "type!", p.status as "status!",
            p.visibility as "visibility!", p.locale, p.email_recipient_filter, p.created_at as "created_at!", p.created_by as "created_by!",
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image as "show_title_and_feature_image!", p.plaintext, p.lexical,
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
            ) as "authors_json: serde_json::Value",
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', t.id,
                    'name', t.name,
                    'slug', t.slug,
                    'description', t.description,
                    'feature_image', t.feature_image,
                    'visibility', t.visibility,
                    'accent_color', t.accent_color,
                    'meta_title', t.meta_title,
                    'meta_description', t.meta_description,
                    'og_image', t.og_image,
                    'og_title', t.og_title,
                    'og_description', t.og_description,
                    'twitter_image', t.twitter_image,
                    'twitter_title', t.twitter_title,
                    'twitter_description', t.twitter_description,
                    'codeinjection_head', t.codeinjection_head,
                    'codeinjection_foot', t.codeinjection_foot,
                    'canonical_url', t.canonical_url
                ))
                FROM tags t
                INNER JOIN posts_tags pt ON t.id = pt.tag_id
                WHERE pt.post_id = p.id
                ORDER BY pt.sort_order ASC),
                JSON_ARRAY()
            ) as "tags_json: serde_json::Value"
        FROM posts p
        LEFT JOIN posts_meta pm ON p.id = pm.post_id
        WHERE p.type = 'post' AND p.status = 'published'
        ORDER BY p.published_at DESC
        LIMIT ? OFFSET ?
        "#,
        limit,
        offset
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let total = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM posts WHERE type = 'post' AND status = 'published'"
    )
    .fetch_one(&state.db)
    .await
    .unwrap_or(0) as u32;

    let include_authors = params.includes("authors");
    let include_tags = params.includes("tags");

    let posts: Vec<GhostPost> = raw_posts
        .into_iter()
        .map(|raw| GhostPost::from_raw(raw, include_authors, include_tags))
        .collect();

    Json(build_ghost_response("posts", posts, total, &params))
}

pub async fn read_post_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let raw_post = sqlx::query_as!(
        PostEntryRaw,
        r#"
        SELECT
            p.id as "id!", p.uuid as "uuid!", p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured as "featured!", p.type as "type!", p.status as "status!",
            p.visibility as "visibility!", p.locale, p.email_recipient_filter, p.created_at as "created_at!", p.created_by as "created_by!",
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image as "show_title_and_feature_image!", p.plaintext, p.lexical,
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
            ) as "authors_json: serde_json::Value",
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', t.id,
                    'name', t.name,
                    'slug', t.slug,
                    'description', t.description,
                    'feature_image', t.feature_image,
                    'visibility', t.visibility,
                    'accent_color', t.accent_color,
                    'meta_title', t.meta_title,
                    'meta_description', t.meta_description,
                    'og_image', t.og_image,
                    'og_title', t.og_title,
                    'og_description', t.og_description,
                    'twitter_image', t.twitter_image,
                    'twitter_title', t.twitter_title,
                    'twitter_description', t.twitter_description,
                    'codeinjection_head', t.codeinjection_head,
                    'codeinjection_foot', t.codeinjection_foot,
                    'canonical_url', t.canonical_url
                ))
                FROM tags t
                INNER JOIN posts_tags pt ON t.id = pt.tag_id
                WHERE pt.post_id = p.id
                ORDER BY pt.sort_order ASC),
                JSON_ARRAY()
            ) as "tags_json: serde_json::Value"
        FROM posts p
        LEFT JOIN posts_meta pm ON p.id = pm.post_id
        WHERE p.id = ? AND p.type = 'post' AND p.status = 'published'
        LIMIT 1
        "#,
        id
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    match raw_post {
        Some(raw) => {
            let post = GhostPost::from_raw(raw, params.includes("authors"), params.includes("tags"));
            Json(json!({ "posts": filter_vec(vec![post], &params.fields) }))
        }
        None => Json(json!({ "posts": [] })),
    }
}

pub async fn read_post_by_slug(
    State(state): State<Arc<AppState>>,
    Path(slug): Path<String>,
    Query(params): Query<GhostParams>,
) -> Json<Value> {
    let raw_post = sqlx::query_as!(
        PostEntryRaw,
        r#"
        SELECT
            p.id as "id!", p.uuid as "uuid!", p.title, p.slug, p.html, p.comment_id,
            p.feature_image, p.featured as "featured!", p.type as "type!", p.status as "status!",
            p.visibility as "visibility!", p.locale, p.email_recipient_filter, p.created_at as "created_at!", p.created_by as "created_by!",
            p.updated_at, p.updated_by, p.published_at, p.published_by,
            p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
            p.custom_template, p.canonical_url, p.newsletter_id,
            p.show_title_and_feature_image as "show_title_and_feature_image!", p.plaintext, p.lexical,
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
            ) as "authors_json: serde_json::Value",
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', t.id,
                    'name', t.name,
                    'slug', t.slug,
                    'description', t.description,
                    'feature_image', t.feature_image,
                    'visibility', t.visibility,
                    'accent_color', t.accent_color,
                    'meta_title', t.meta_title,
                    'meta_description', t.meta_description,
                    'og_image', t.og_image,
                    'og_title', t.og_title,
                    'og_description', t.og_description,
                    'twitter_image', t.twitter_image,
                    'twitter_title', t.twitter_title,
                    'twitter_description', t.twitter_description,
                    'codeinjection_head', t.codeinjection_head,
                    'codeinjection_foot', t.codeinjection_foot,
                    'canonical_url', t.canonical_url
                ))
                FROM tags t
                INNER JOIN posts_tags pt ON t.id = pt.tag_id
                WHERE pt.post_id = p.id
                ORDER BY pt.sort_order ASC),
                JSON_ARRAY()
            ) as "tags_json: serde_json::Value"
        FROM posts p
        LEFT JOIN posts_meta pm ON p.id = pm.post_id
        WHERE p.slug = ? AND p.type = 'post' AND p.status = 'published'
        LIMIT 1
        "#,
        slug
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    match raw_post {
        Some(raw) => {
            let post = GhostPost::from_raw(raw, params.includes("authors"), params.includes("tags"));
            Json(json!({ "posts": filter_vec(vec![post], &params.fields) }))
        }
        None => Json(json!({ "posts": [] })),
    }
}
