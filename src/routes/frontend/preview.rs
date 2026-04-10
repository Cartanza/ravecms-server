//! Preview route - Draft/preview content.
//! 
//! Renders draft posts in preview mode for admin users.

use crate::models::{AppState, Author, PostEntry, PostEntryRaw, PreviewData};
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde_json::json;
use std::sync::Arc;

pub async fn get_preview(
    State(state): State<Arc<AppState>>,
    Path((uuid, options)): Path<(String, Option<String>)>,
    preview_data: Option<axum::extract::Extension<PreviewData>>,
    member: Option<axum::Extension<CurrentMember>>,
) -> Response {
    let member_val = member.map(|m| m.0 .0);

    // 1. Validate UUID (required, valid format)
    if uuid.is_empty() {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::BAD_REQUEST,
            "UUID is required",
            member_val,
        )
        .await;
    }
    // Check that UUID contains only valid hex characters
    if !crate::validation::validate_uuid(&uuid) {
        return crate::routes::render_error(
            &state,
            axum::http::StatusCode::NOT_FOUND,
            "Post not found",
            member_val,
        )
        .await;
    }

    // 2. Handle Options
    if let Some(opt) = &options {
        if opt.to_lowercase() == "edit" {
            let id_row = sqlx::query!(
                r#"SELECT id as "id!", type as "type!" FROM posts WHERE uuid = ?"#,
                uuid
            )
            .fetch_optional(&state.db)
            .await
            .unwrap_or(None);

            if let Some(row) = id_row {
                return Redirect::to(&format!("/ghost/posts/{}/edit", row.id))
                    .into_response();
            }
        }
    }

    // 3. Fetch Post by UUID
    let raw_post: Option<PostEntryRaw> = sqlx::query_as!(
        PostEntryRaw,
        r#"
        SELECT
            p.id as "id!", p.uuid as "uuid!", p.title, p.slug, p.html, p.comment_id,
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
                    'status', u.status
                ))
                FROM users u
                INNER JOIN posts_authors pa ON u.id = pa.author_id
                WHERE pa.post_id = p.id
                ORDER BY pa.sort_order ASC),
                JSON_ARRAY()
            ) as "authors_json: serde_json::Value",
            (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug))
             FROM tags t
             INNER JOIN posts_tags pt ON t.id = pt.tag_id
             WHERE pt.post_id = p.id
             ORDER BY pt.sort_order ASC) as "tags_json: serde_json::Value"
        FROM posts p
        LEFT JOIN posts_meta pm ON p.id = pm.post_id
        WHERE p.uuid = ?
        LIMIT 1
        "#,
        uuid
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    match raw_post {
        Some(raw) => {
            // Redirect if published
            if raw.status == "published" {
                if let Some(slug) = &raw.slug {
                    return Redirect::to(&format!("/{}", slug)).into_response();
                }
            } else if raw.status == "sent" {
                return Redirect::to(&format!("/email/{}", uuid)).into_response();
            }

            let authors: Vec<Author> =
                serde_json::from_value(raw.authors_json.clone()).unwrap_or_default();
            let post = PostEntry::from_raw(raw, authors);

            // Render
            let data = json!({
                "post": post,
                "relativeUrl": format!("/p/{}", uuid),
                "context": ["post", "preview"]
            });

            // Preview typically uses index or post template
            let rendered =
                render_template(&state, "post", data, None, member_val, preview_data.map(|p| p.0)).await;
            Html(rendered).into_response()
        }
        None => {
            crate::routes::render_error(
                &state,
                axum::http::StatusCode::NOT_FOUND,
                "Post not found",
                member_val,
            )
            .await
        }
    }
}
