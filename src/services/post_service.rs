use crate::models::{Author, PostEntry, PostEntryRaw, PostRevision, PostInput, Post, AppState};
use crate::services::html_to_lexical::{html_to_lexical, strip_html_to_plaintext};
use crate::services::lexical_renderer::RenderOptions;
use crate::services::newsletter_service::NewsletterService;
use sqlx::mysql::MySqlPool;
use sqlx::Row;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

// Helper function to sync tags for a post (accepts transaction connection)
async fn sync_post_tags(
    conn: &mut sqlx::MySqlConnection,
    post_id: &str,
    tags: Option<&Vec<String>>,
) -> Result<(), String> {
    // Delete existing tags
    sqlx::query("DELETE FROM posts_tags WHERE post_id = ?")
        .bind(post_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to delete existing tags: {}", e))?;

    if let Some(tag_list) = tags {
        for (i, tag_name) in tag_list.iter().enumerate() {
            let tag_name = tag_name.trim();
            if tag_name.is_empty() {
                continue;
            }

            // Find existing tag or create new one
            let tag_id = match sqlx::query_scalar::<_, String>("SELECT id FROM tags WHERE name = ?")
                .bind(tag_name)
                .fetch_optional(&mut *conn)
                .await
            {
                Ok(Some(id)) => id,
                Ok(None) => {
                    // Create new tag
                    let new_tag_id = crate::models::generate_object_id();
                    let slug = tag_name
                        .to_lowercase()
                        .replace(' ', "-")
                        .replace(|c| !char::is_alphanumeric(c) && c != '-', "");

                    sqlx::query(
                        "INSERT INTO tags (id, name, slug, visibility, created_at, created_by) VALUES (?, ?, ?, 'public', NOW(), '1')"
                    )
                    .bind(&new_tag_id)
                    .bind(tag_name)
                    .bind(&slug)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("Failed to create tag: {}", e))?;

                    new_tag_id
                }
                Err(e) => return Err(format!("Failed to fetch tag: {}", e)),
            };

            // Link tag to post
            let row_id = crate::models::generate_object_id();
            sqlx::query(
                "INSERT INTO posts_tags (id, post_id, tag_id, sort_order) VALUES (?, ?, ?, ?)"
            )
            .bind(&row_id)
            .bind(post_id)
            .bind(&tag_id)
            .bind(i as i32)
            .execute(&mut *conn)
            .await
            .map_err(|e| format!("Failed to link tag: {}", e))?;
        }
    }

    Ok(())
}

// Helper function to sync authors for a post (accepts transaction connection)
async fn sync_post_authors(
    conn: &mut sqlx::MySqlConnection,
    post_id: &str,
    authors: Option<&Vec<String>>,
) -> Result<(), String> {
    // Delete existing authors
    sqlx::query("DELETE FROM posts_authors WHERE post_id = ?")
        .bind(post_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to delete existing authors: {}", e))?;

    if let Some(author_list) = authors {
        for (i, author_name) in author_list.iter().enumerate() {
            let author_name = author_name.trim();
            if author_name.is_empty() {
                continue;
            }

            // Find user by name
            match sqlx::query_scalar::<_, String>("SELECT id FROM users WHERE name = ?")
                .bind(author_name)
                .fetch_optional(&mut *conn)
                .await
            {
                Ok(Some(user_id)) => {
                    let row_id = crate::models::generate_object_id();
                    sqlx::query(
                        "INSERT INTO posts_authors (id, post_id, author_id, sort_order) VALUES (?, ?, ?, ?)"
                    )
                    .bind(&row_id)
                    .bind(post_id)
                    .bind(&user_id)
                    .bind(i as i32)
                    .execute(&mut *conn)
                    .await
                    .map_err(|e| format!("Failed to link author: {}", e))?;
                }
                Ok(None) => {
                    tracing::warn!("Author not found: '{}'", author_name);
                }
                Err(e) => return Err(format!("Failed to fetch author: {}", e)),
            }
        }
    }

    Ok(())
}

// Helper function to sync metadata for a post
async fn sync_post_meta(
    conn: &mut sqlx::MySqlConnection,
    post_id: &str,
    input: &PostInput,
) -> Result<(), String> {
    let exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM posts_meta WHERE post_id = ?")
        .bind(post_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| format!("Failed to check posts_meta: {}", e))? > 0;

    if exists {
        sqlx::query(
            "UPDATE posts_meta SET feature_image_alt = ?, feature_image_caption = ? WHERE post_id = ?"
        )
        .bind(&input.feature_image_alt)
        .bind(&input.feature_image_caption)
        .bind(post_id)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to update posts_meta: {}", e))?;
    } else {
        let meta_id = crate::models::generate_object_id();
        sqlx::query(
            "INSERT INTO posts_meta (id, post_id, feature_image_alt, feature_image_caption) VALUES (?, ?, ?, ?)"
        )
        .bind(&meta_id)
        .bind(post_id)
        .bind(&input.feature_image_alt)
        .bind(&input.feature_image_caption)
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Failed to insert posts_meta: {}", e))?;
    }

    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderBy {
    pub name: String,
    pub direction: String,
}

impl OrderBy {
    pub fn to_order_clause(&self) -> String {
        let direction = match self.direction.to_lowercase().as_str() {
            "asc" => "ASC",
            _ => "DESC",
        };
        
        let column = match self.name.to_lowercase().as_str() {
            "published_at" => "p.published_at",
            "created_at" => "p.created_at",
            "updated_at" => "p.updated_at",
            "title" => "p.title",
            "slug" => "p.slug",
            _ => "p.published_at",
        };
        
        format!("{} {}", column, direction)
    }
}

#[derive(Debug, Clone)]
pub struct FilterClause {
    pub field: String,
    pub operator: String,
    pub value: String,
}

pub fn parse_filter(filter: &str) -> Vec<FilterClause> {
    let mut clauses = Vec::new();
    
    let parts: Vec<&str> = filter.split('+').collect();
    
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        
        if let Some((field_part, value)) = part.split_once(':') {
            let field_part = field_part.trim();
            let value = value.trim();
            
            let (field, operator, final_value) = if value.starts_with('-') {
                (field_part.to_string(), "!=".to_string(), value[1..].to_string())
            } else if field_part.starts_with('-') {
                (field_part[1..].to_string(), "!=".to_string(), value.to_string())
            } else {
                (field_part.to_string(), "=".to_string(), value.to_string())
            };
            
            clauses.push(FilterClause {
                field,
                operator,
                value: final_value,
            });
        }
    }
    
    clauses
}

pub fn build_filter_clause(filters: &[FilterClause]) -> (String, Vec<String>) {
    let mut conditions = Vec::new();
    let mut binds = Vec::new();

    for filter in filters {
        match filter.field.as_str() {
            "id" => {
                if filter.operator == "!=" {
                    conditions.push("p.id != ?".to_string());
                } else {
                    conditions.push("p.id = ?".to_string());
                }
                binds.push(filter.value.clone());
            }
            "slug" => {
                if filter.operator == "!=" {
                    conditions.push("p.slug != ?".to_string());
                } else {
                    conditions.push("p.slug = ?".to_string());
                }
                binds.push(filter.value.clone());
            }
            "tags" => {
                let tag_values: Vec<&str> = filter.value
                    .trim_matches(|c| c == '[' || c == ']' || c == '"')
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect();

                if !tag_values.is_empty() {
                    let mut tag_conditions = Vec::with_capacity(tag_values.len());
                    for t in tag_values {
                        tag_conditions.push(
                            "EXISTS (SELECT 1 FROM posts_tags pt INNER JOIN tags t ON pt.tag_id = t.id WHERE pt.post_id = p.id AND t.slug = ?)".to_string(),
                        );
                        binds.push(t.to_string());
                    }
                    conditions.push(format!("({})", tag_conditions.join(" AND ")));
                }
            }
            "author" | "authors" => {
                conditions.push(
                    "EXISTS (SELECT 1 FROM posts_authors pa INNER JOIN users u ON pa.author_id = u.id WHERE pa.post_id = p.id AND u.slug = ?)".to_string(),
                );
                binds.push(filter.value.clone());
            }
            "status" => {
                if filter.operator == "!=" {
                    conditions.push("p.status != ?".to_string());
                } else {
                    conditions.push("p.status = ?".to_string());
                }
                binds.push(filter.value.clone());
            }
            "visibility" => {
                if filter.operator == "!=" {
                    conditions.push("p.visibility != ?".to_string());
                } else {
                    conditions.push("p.visibility = ?".to_string());
                }
                binds.push(filter.value.clone());
            }
            "featured" => {
                let featured = if filter.value == "true" || filter.value == "1" { "1" } else { "0" };
                if filter.operator == "!=" {
                    conditions.push(format!("p.featured != {}", featured));
                } else {
                    conditions.push(format!("p.featured = {}", featured));
                }
            }
            "type" => {
                if filter.operator == "!=" {
                    conditions.push("p.type != ?".to_string());
                } else {
                    conditions.push("p.type = ?".to_string());
                }
                binds.push(filter.value.clone());
            }
            "title" => {
                if filter.value.starts_with("~") {
                    let search_term = filter.value.trim_start_matches('~').trim_matches('\'');
                    let escaped = search_term.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
                    conditions.push("p.title LIKE ?".to_string());
                    binds.push(format!("%{}%", escaped));
                } else {
                    if filter.operator == "!=" {
                        conditions.push("p.title != ?".to_string());
                    } else {
                        conditions.push("p.title = ?".to_string());
                    }
                    binds.push(filter.value.clone());
                }
            }
            _ => {}
        }
    }

    if conditions.is_empty() {
        (String::new(), binds)
    } else {
        (format!(" AND {}", conditions.join(" AND ")), binds)
    }
}

pub struct PostService {
    db: MySqlPool,
}

impl PostService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_posts_admin(&self, limit: u32, offset: u32, filter: Option<&str>) -> Result<(Vec<Post>, u32), sqlx::Error> {
        let (filter_clause, filter_binds) = filter
            .map(|f| {
                let parsed = parse_filter(f);
                build_filter_clause(&parsed)
            })
            .unwrap_or_default();

        // Build query
        let query = format!(
            "SELECT p.id, p.uuid, p.title, p.slug, p.html, p.comment_id, p.feature_image, p.featured, p.type, p.status, p.locale, p.visibility, p.email_recipient_filter, p.created_at, p.created_by, p.updated_at, p.updated_by, p.published_at, p.published_by, p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot, p.custom_template, p.canonical_url, p.newsletter_id, p.show_title_and_feature_image, p.plaintext, p.lexical, pm.feature_image_alt, pm.feature_image_caption FROM posts p LEFT JOIN posts_meta pm ON p.id = pm.post_id WHERE p.type = 'post'{} ORDER BY p.created_at DESC LIMIT ? OFFSET ?",
            filter_clause
        );

        let mut q = sqlx::query_as::<_, Post>(&query);
        for b in &filter_binds {
            q = q.bind(b);
        }
        let posts = q.bind(limit).bind(offset).fetch_all(&self.db).await?;

        let count_query = format!(
            "SELECT COUNT(*) as count FROM posts p WHERE p.type = 'post'{}",
            filter_clause
        );

        #[derive(serde::Deserialize, sqlx::FromRow)]
        struct TotalCount { count: i64 }

        let mut cq = sqlx::query_as::<_, TotalCount>(&count_query);
        for b in &filter_binds {
            cq = cq.bind(b);
        }
        let total_count = cq.fetch_one(&self.db).await?.count as u32;

        Ok((posts, total_count))
    }

    pub async fn get_post_admin_by_id(&self, id: &str) -> Result<Option<Post>, sqlx::Error> {
        sqlx::query_as::<_, Post>(
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured, posts.type, posts.status, posts.locale, posts.visibility, posts.email_recipient_filter, posts.created_at, posts.created_by, posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image, posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as author_name
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.id = ? AND type = 'post'
            LIMIT 1
            "#
        )
        .bind(id)
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_post_admin_by_slug(&self, slug: &str) -> Result<Option<Post>, sqlx::Error> {
        sqlx::query_as::<_, Post>(
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured, posts.type, posts.status, posts.locale, posts.visibility, posts.email_recipient_filter, posts.created_at, posts.created_by, posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image, posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as author_name
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.slug = ? AND type = 'post'
            LIMIT 1
            "#
        )
        .bind(slug)
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_post_tags(&self, post_id: &str) -> Result<Vec<serde_json::Value>, sqlx::Error> {
        let tags = sqlx::query!(
            r#"
            SELECT t.id, t.name, t.slug
            FROM tags t
            JOIN posts_tags pt ON t.id = pt.tag_id
            WHERE pt.post_id = ?
            ORDER BY pt.sort_order
            "#,
            post_id
        )
        .fetch_all(&self.db)
        .await?;

        Ok(tags.into_iter().map(|t| {
            serde_json::json!({
                "id": t.id,
                "name": t.name,
                "slug": t.slug
            })
        }).collect())
    }

    pub async fn get_post_authors(&self, post_id: &str) -> Result<Vec<serde_json::Value>, sqlx::Error> {
        let authors = sqlx::query!(
            r#"
            SELECT u.id, u.name, u.slug, u.email, u.profile_image
            FROM users u
            JOIN posts_authors pa ON u.id = pa.author_id
            WHERE pa.post_id = ?
            ORDER BY pa.sort_order
            "#,
            post_id
        )
        .fetch_all(&self.db)
        .await?;

        Ok(authors.into_iter().map(|a| {
            serde_json::json!({
                "id": a.id,
                "name": a.name,
                "slug": a.slug,
                "email": a.email,
                "profile_image": a.profile_image
            })
        }).collect())
    }

    pub async fn delete_post(&self, id: &str) -> Result<(), sqlx::Error> {
        self.delete_post_with_type(id, "post").await
    }

    async fn delete_post_with_type(&self, id: &str, post_type: &str) -> Result<(), sqlx::Error> {
        let mut tx = self.db.begin().await?;

        // Delete related records that don't have ON DELETE CASCADE
        sqlx::query!("DELETE FROM posts_authors WHERE post_id = ?", id)
            .execute(&mut *tx)
            .await?;

        sqlx::query!("DELETE FROM posts_tags WHERE post_id = ?", id)
            .execute(&mut *tx)
            .await?;

        sqlx::query!("DELETE FROM posts_meta WHERE post_id = ?", id)
            .execute(&mut *tx)
            .await?;

        // Finally delete the post itself
        sqlx::query!("DELETE FROM posts WHERE id = ? AND type = ?", id, post_type)
            .execute(&mut *tx)
            .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn get_all_tags(&self) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar!("SELECT name FROM tags ORDER BY name ASC")
            .fetch_all(&self.db)
            .await
    }

    pub async fn get_all_authors(&self) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar!("SELECT name FROM users ORDER BY name ASC")
            .fetch_all(&self.db)
            .await
    }



    pub async fn create_revision(
        &self,
        post_id: &str,
        title: Option<&str>,
        lexical: Option<&str>,
        author_id: Option<&str>,
        post_status: &str,
        reason: &str,
        feature_image: Option<&str>,
        feature_image_alt: Option<&str>,
        feature_image_caption: Option<&str>,
        custom_excerpt: Option<&str>,
    ) -> Result<String, sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now_ts = Utc::now().timestamp_millis();
        let now = Utc::now().naive_utc();

        sqlx::query!(
            r#"
            INSERT INTO post_revisions 
            (id, post_id, lexical, created_at_ts, created_at, author_id, title, post_status, reason, feature_image, feature_image_alt, feature_image_caption, custom_excerpt)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            id,
            post_id,
            lexical,
            now_ts,
            now,
            author_id,
            title,
            post_status,
            reason,
            feature_image,
            feature_image_alt,
            feature_image_caption,
            custom_excerpt
        )
        .execute(&self.db)
        .await?;

        Ok(id)
    }
    
    #[allow(dead_code)]
    pub async fn get_revisions(&self, post_id: &str) -> Result<Vec<PostRevision>, sqlx::Error> {
        sqlx::query_as!(
            PostRevision,
            r#"
            SELECT id, post_id, lexical, created_at_ts as "created_at_ts!", created_at as "created_at!", author_id, title, post_status, reason, feature_image, feature_image_alt, feature_image_caption, custom_excerpt
            FROM post_revisions
            WHERE post_id = ?
            ORDER BY created_at DESC
            "#,
            post_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_posts(&self, limit: u32, offset: u32, order: Option<OrderBy>, filter: Option<&str>) -> Result<Vec<PostEntry>, sqlx::Error> {
        self.get_posts_by_type("post", limit, offset, order, filter).await
    }

    pub async fn get_posts_total(&self, post_type: &str, filter: Option<&str>) -> Result<u32, sqlx::Error> {
        let (filter_clause, filter_binds) = filter
            .map(|f| {
                let parsed = parse_filter(f);
                build_filter_clause(&parsed)
            })
            .unwrap_or_default();
        
        let query = format!(
            "SELECT COUNT(*) as count FROM posts p WHERE p.type = ? {}",
            filter_clause
        );

        #[derive(serde::Deserialize, sqlx::FromRow)]
        struct TotalCount { count: i64 }

        let mut q = sqlx::query_as::<_, TotalCount>(&query).bind(post_type);
        for b in &filter_binds {
            q = q.bind(b);
        }
        let total_count = q
            .fetch_one(&self.db)
            .await?
            .count as u32;

        Ok(total_count)
    }

    pub async fn get_pages(&self, limit: u32, order: Option<OrderBy>) -> Result<Vec<PostEntry>, sqlx::Error> {
        self.get_posts_by_type("page", limit, 0, order, None).await
    }

    pub async fn get_pages_paginated(&self, limit: u32, offset: u32) -> Result<Vec<Post>, sqlx::Error> {
        sqlx::query_as::<_, Post>(
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured, posts.type, posts.status, posts.locale, posts.visibility, posts.email_recipient_filter, posts.created_at, posts.created_by, posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image, posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as author_name
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE type = 'page'
            ORDER BY posts.created_at DESC
            LIMIT ? OFFSET ?
            "#
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.db)
        .await
    }

    async fn get_posts_by_type(&self, post_type: &str, limit: u32, offset: u32, order: Option<OrderBy>, filter: Option<&str>) -> Result<Vec<PostEntry>, sqlx::Error> {
        let order_clause = order
            .map(|o| o.to_order_clause())
            .unwrap_or_else(|| "p.published_at DESC".to_string());
        
        let (filter_clause, filter_binds) = filter
            .map(|f| {
                let parsed = parse_filter(f);
                build_filter_clause(&parsed)
            })
            .unwrap_or_default();
        
        let query = format!(
            r#"
            SELECT
                p.id as id, p.uuid as uuid, p.title, p.slug, p.html, p.comment_id,
                p.feature_image, p.featured, p.type, p.status, p.locale,
                p.visibility, p.email_recipient_filter, p.created_at, p.created_by,
                p.updated_at, p.updated_by, p.published_at, p.published_by,
                p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
                p.custom_template, p.canonical_url, p.newsletter_id,
                p.show_title_and_feature_image, LEFT(p.plaintext, 505) as plaintext, CAST(NULL AS CHAR) as lexical,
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
                COALESCE(
                    (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug))
                     FROM tags t
                     INNER JOIN posts_tags pt ON t.id = pt.tag_id
                     WHERE pt.post_id = p.id
                     ORDER BY pt.sort_order ASC),
                    JSON_ARRAY()
                ) as tags_json
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            WHERE p.type = ?
            {}
            ORDER BY {}
            LIMIT ? OFFSET ?
            "#,
            filter_clause,
            order_clause
        );

        let mut q = sqlx::query_as::<_, PostEntryRaw>(&query).bind(post_type);
        for b in &filter_binds {
            q = q.bind(b);
        }
        let raw_posts: Vec<PostEntryRaw> = q
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.db)
            .await?;

        let posts: Vec<PostEntry> = raw_posts
            .into_iter()
            .map(|raw| {
                let authors: Vec<Author> =
                    serde_json::from_value(raw.authors_json.clone()).unwrap_or_default();
                PostEntry::from_raw(raw, authors)
            })
            .collect();

        Ok(posts)
    }

    pub async fn get_post(&self, slug: &str) -> Result<Option<PostEntry>, sqlx::Error> {
        let raw_post = sqlx::query_as::<_, PostEntryRaw>(
            r#"
            SELECT
                p.id, p.uuid, p.title, p.slug, p.html, p.comment_id,
                p.feature_image, p.featured, p.type, p.status, p.locale,
                p.visibility, p.email_recipient_filter, p.created_at, p.created_by,
                p.updated_at, p.updated_by, p.published_at, p.published_by,
                p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
                p.custom_template, p.canonical_url, p.newsletter_id,
                p.show_title_and_feature_image, LEFT(p.plaintext, 505) as plaintext, CAST(NULL AS CHAR) as lexical,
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
                COALESCE(
                    (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug, 'visibility', t.visibility))
                     FROM tags t
                     INNER JOIN posts_tags pt ON t.id = pt.tag_id
                     WHERE pt.post_id = p.id
                     ORDER BY pt.sort_order ASC),
                    JSON_ARRAY()
                ) as tags_json
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            WHERE p.slug = ?
            LIMIT 1
            "#,
        )
        .bind(slug)
        .fetch_optional(&self.db)
        .await?;

        Ok(raw_post.map(|raw| {
            let authors: Vec<Author> =
                serde_json::from_value(raw.authors_json.clone()).unwrap_or_default();
            PostEntry::from_raw(raw, authors)
        }))
    }

    pub async fn get_post_by_id(&self, id: &str) -> Result<Option<PostEntry>, sqlx::Error> {
        let raw_post = sqlx::query_as!(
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
                    (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug, 'visibility', t.visibility))
                     FROM tags t
                     INNER JOIN posts_tags pt ON t.id = pt.tag_id
                     WHERE pt.post_id = p.id
                     ORDER BY pt.sort_order ASC),
                    JSON_ARRAY()
                ) as "tags_json: serde_json::Value"
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            WHERE p.id = ?
            LIMIT 1
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await?;

        Ok(raw_post.map(|raw| {
            let authors: Vec<Author> =
                serde_json::from_value(raw.authors_json.clone()).unwrap_or_default();
            PostEntry::from_raw(raw, authors)
        }))
    }

    pub async fn get_page(&self, slug: &str) -> Result<Option<PostEntry>, sqlx::Error> {
        self.get_post_by_type("page", None, Some(slug)).await
    }

    pub async fn get_page_by_id(&self, id: &str) -> Result<Option<PostEntry>, sqlx::Error> {
        self.get_post_by_type("page", Some(id), None).await
    }

    async fn get_post_by_type(
        &self,
        post_type: &str,
        id: Option<&str>,
        slug: Option<&str>,
    ) -> Result<Option<PostEntry>, sqlx::Error> {
        let raw_post = if let Some(id) = id {
            sqlx::query_as!(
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
                        (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug, 'visibility', t.visibility))
                         FROM tags t
                         INNER JOIN posts_tags pt ON t.id = pt.tag_id
                         WHERE pt.post_id = p.id
                         ORDER BY pt.sort_order ASC),
                        JSON_ARRAY()
                    ) as "tags_json: serde_json::Value"
                FROM posts p
                LEFT JOIN posts_meta pm ON p.id = pm.post_id
                WHERE p.id = ? AND p.type = ?
                LIMIT 1
                "#,
                id,
                post_type
            )
            .fetch_optional(&self.db)
            .await?
        } else if let Some(slug) = slug {
            sqlx::query_as!(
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
                        (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug, 'visibility', t.visibility))
                         FROM tags t
                         INNER JOIN posts_tags pt ON t.id = pt.tag_id
                         WHERE pt.post_id = p.id
                         ORDER BY pt.sort_order ASC),
                        JSON_ARRAY()
                    ) as "tags_json: serde_json::Value"
                FROM posts p
                LEFT JOIN posts_meta pm ON p.id = pm.post_id
                WHERE p.slug = ? AND p.type = ?
                LIMIT 1
                "#,
                slug,
                post_type
            )
            .fetch_optional(&self.db)
            .await?
        } else {
            return Ok(None);
        };

        Ok(raw_post.map(|raw| {
            let authors: Vec<Author> =
                serde_json::from_value(raw.authors_json.clone()).unwrap_or_default();
            PostEntry::from_raw(raw, authors)
        }))
    }

    #[allow(dead_code)]
    pub async fn get_related_posts(
        &self,
        current_post_id: &str,
        primary_tag_id: Option<&str>,
        limit: u32,
    ) -> Result<Vec<PostEntry>, sqlx::Error> {
        let raw_posts: Vec<PostEntryRaw> = sqlx::query_as!(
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
                    (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug, 'visibility', t.visibility))
                     FROM tags t
                     INNER JOIN posts_tags pt ON t.id = pt.tag_id
                     WHERE pt.post_id = p.id
                     ORDER BY pt.sort_order ASC),
                    JSON_ARRAY()
                ) as "tags_json: serde_json::Value"
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            WHERE p.status = 'published' AND p.type = 'post' AND p.id != ?
            ORDER BY 
                CASE WHEN ? IS NOT NULL AND EXISTS (SELECT 1 FROM posts_tags pt WHERE pt.post_id = p.id AND pt.tag_id = ?) THEN 0 ELSE 1 END,
                p.published_at DESC
            LIMIT ?
            "#,
            current_post_id,
            primary_tag_id,
            primary_tag_id,
            limit
        )
        .fetch_all(&self.db)
        .await?;

        let posts: Vec<PostEntry> = raw_posts
            .into_iter()
            .map(|raw| {
                let authors: Vec<Author> =
                    serde_json::from_value(raw.authors_json.clone()).unwrap_or_default();
                PostEntry::from_raw(raw, authors)
            })
            .collect();

        Ok(posts)
    }

    pub async fn get_prev_post(
        &self,
        current_post_id: &str,
        published_at: chrono::NaiveDateTime,
    ) -> Result<Option<PostEntry>, sqlx::Error> {
        let raw = sqlx::query_as::<_, PostEntryRaw>(
            r#"
            SELECT
                p.id, p.uuid, p.title, p.slug, CAST(NULL AS CHAR) as html, p.comment_id,
                p.feature_image, p.featured, p.type, p.status, p.locale,
                p.visibility, p.email_recipient_filter, p.created_at, p.created_by,
                p.updated_at, p.updated_by, p.published_at, p.published_by,
                p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
                p.custom_template, p.canonical_url, p.newsletter_id,
                p.show_title_and_feature_image, LEFT(p.plaintext, 505) as plaintext, CAST(NULL AS CHAR) as lexical,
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
                COALESCE(
                    (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug, 'visibility', t.visibility))
                     FROM tags t
                     INNER JOIN posts_tags pt ON t.id = pt.tag_id
                     WHERE pt.post_id = p.id
                     ORDER BY pt.sort_order ASC),
                    JSON_ARRAY()
                ) as tags_json
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            WHERE p.status = 'published' AND p.type = 'post' AND p.id != ? AND p.published_at < ?
            ORDER BY p.published_at DESC
            LIMIT 1
            "#,
        )
        .bind(current_post_id)
        .bind(published_at)
        .fetch_optional(&self.db)
        .await?;

        Ok(raw.map(|r| {
            let authors: Vec<Author> = serde_json::from_value(r.authors_json.clone()).unwrap_or_default();
            PostEntry::from_raw(r, authors)
        }))
    }

    pub async fn get_next_post(
        &self,
        current_post_id: &str,
        published_at: chrono::NaiveDateTime,
    ) -> Result<Option<PostEntry>, sqlx::Error> {
        let raw = sqlx::query_as::<_, PostEntryRaw>(
            r#"
            SELECT
                p.id, p.uuid, p.title, p.slug, CAST(NULL AS CHAR) as html, p.comment_id,
                p.feature_image, p.featured, p.type, p.status, p.locale,
                p.visibility, p.email_recipient_filter, p.created_at, p.created_by,
                p.updated_at, p.updated_by, p.published_at, p.published_by,
                p.custom_excerpt, p.codeinjection_head, p.codeinjection_foot,
                p.custom_template, p.canonical_url, p.newsletter_id,
                p.show_title_and_feature_image, LEFT(p.plaintext, 505) as plaintext, CAST(NULL AS CHAR) as lexical,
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
                COALESCE(
                    (SELECT JSON_ARRAYAGG(JSON_OBJECT('id', t.id, 'name', t.name, 'slug', t.slug, 'visibility', t.visibility))
                     FROM tags t
                     INNER JOIN posts_tags pt ON t.id = pt.tag_id
                     WHERE pt.post_id = p.id
                     ORDER BY pt.sort_order ASC),
                    JSON_ARRAY()
                ) as tags_json
            FROM posts p
            LEFT JOIN posts_meta pm ON p.id = pm.post_id
            WHERE p.status = 'published' AND p.type = 'post' AND p.id != ? AND p.published_at > ?
            ORDER BY p.published_at ASC
            LIMIT 1
            "#,
        )
        .bind(current_post_id)
        .bind(published_at)
        .fetch_optional(&self.db)
        .await?;

        Ok(raw.map(|r| {
            let authors: Vec<Author> = serde_json::from_value(r.authors_json.clone()).unwrap_or_default();
            PostEntry::from_raw(r, authors)
        }))
    }

    pub async fn create_post(&self, input: PostInput) -> Result<Post, String> {
        let id = crate::models::generate_object_id();
        let uuid_str = Uuid::new_v4().to_string();
        let now = Utc::now().naive_utc();
        let slug = input.slug.clone().unwrap_or_else(|| {
            input.title.clone().unwrap_or_else(|| "untitled".to_string()).to_lowercase().replace(' ', "-")
        });

        // Generate lexical and plaintext from HTML if provided
        let (html_out, lexical_out, plaintext_out) = if let Some(ref l) = input.lexical {
            if !l.is_empty() {
                let options = RenderOptions {
                    db_pool: Some(self.db.clone()),
                    ..Default::default()
                };
                if let Ok(result) = crate::services::lexical_renderer::render_lexical_with_options(l, options).await {
                    (Some(result.html), Some(l.clone()), Some(result.plaintext))
                } else {
                    (input.html.clone(), Some(l.clone()), None)
                }
            } else if let Some(ref h) = input.html {
                let l_new = html_to_lexical(h);
                let p_new = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l_new), Some(p_new))
            } else {
                (None, None, None)
            }
        } else if let Some(ref h) = input.html {
            if !h.is_empty() {
                let l = html_to_lexical(h);
                let p = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l), Some(p))
            } else {
                (None, None, None)
            }
        } else {
            (None, None, None)
        };

        let post_type = input.post_type.clone().unwrap_or_else(|| "post".to_string());

        let feature_image = input.feature_image.as_ref().filter(|s| !s.is_empty());
        let newsletter_id = input.newsletter_id.as_ref().filter(|s| !s.is_empty());
        let codeinjection_head = input.codeinjection_head.as_ref().filter(|s| !s.is_empty());
        let codeinjection_foot = input.codeinjection_foot.as_ref().filter(|s| !s.is_empty());
        let custom_excerpt = input.custom_excerpt.as_ref().filter(|s| !s.is_empty());

        let mut published_at = input.published_at.as_deref().and_then(|s| {
            let trimmed = s.trim();
            chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M")
                .or_else(|_| chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S"))
                .ok()
        });

        if published_at.is_none() {
            if let Some(ref status) = input.status {
                if status == "published" {
                    published_at = Some(now);
                }
            }
        }

        // --- Transaction: post insert + tag sync + author sync ---
        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        sqlx::query(
            "INSERT INTO posts (id, uuid, title, slug, html, lexical, plaintext, status, featured, type, created_at, created_by, updated_at, updated_by, feature_image, email_recipient_filter, newsletter_id, codeinjection_head, codeinjection_foot, custom_excerpt, published_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, '1', ?, '1', ?, 'all', ?, ?, ?, ?, ?)"
        )
        .bind(&id)
        .bind(&uuid_str)
        .bind(&input.title)
        .bind(&slug)
        .bind(&html_out)
        .bind(&lexical_out)
        .bind(&plaintext_out)
        .bind(input.status.clone().unwrap_or_else(|| "draft".to_string()))
        .bind(input.featured.unwrap_or(false) as i8)
        .bind(&post_type)
        .bind(now)
        .bind(now)
        .bind(feature_image)
        .bind(newsletter_id)
        .bind(codeinjection_head)
        .bind(codeinjection_foot)
        .bind(custom_excerpt)
        .bind(published_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to create {}: {}", post_type, e))?;

        // Sync tags, authors, and meta within the transaction
        sync_post_tags(&mut *tx, &id, input.tags.as_ref()).await?;
        sync_post_authors(&mut *tx, &id, input.authors.as_ref()).await?;
        sync_post_meta(&mut *tx, &id, &input).await?;

        tx.commit().await.map_err(|e| format!("Failed to commit post creation: {}", e))?;
        tracing::info!(post_id = %id, "Post created with tags and authors");
        // --- End transaction ---

        // Create revision (outside tx, best-effort)
        let status = input.status.clone().unwrap_or_else(|| "draft".to_string());
        let _ = self.create_revision(
            &id,
            input.title.as_deref(),
            lexical_out.as_deref(),
            Some("1"),
            &status,
            "initial_revision",
            input.feature_image.as_deref(),
            input.feature_image_alt.as_deref(),
            input.feature_image_caption.as_deref(),
            input.custom_excerpt.as_deref(),
        ).await;

        // Return the created post
        let post = sqlx::query_as!(
            Post,
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured as "featured!", posts.type as "type!", posts.status as "status!", posts.locale, posts.visibility as "visibility!", posts.email_recipient_filter, posts.created_at as "created_at!", posts.created_by as "created_by!", posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image as "show_title_and_feature_image!", posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as "author_name!"
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.id = ?
            "#,
            id
        )
        .fetch_one(&self.db)
        .await
        .map_err(|e| format!("Failed to fetch created post: {}", e))?;

        Ok(post)
    }

    pub async fn update_post(&self, id: &str, input: PostInput, state: &Arc<AppState>) -> Result<Post, String> {
        let now = Utc::now().naive_utc();

        let (previous_status, post_type) = match sqlx::query!("SELECT status, type FROM posts WHERE id = ?", id)
            .fetch_optional(&self.db)
            .await
        {
            Ok(Some(row)) => (Some(row.status), row.r#type),
            _ => (None, "post".to_string()),
        };

        let new_status = input.status.clone();

        let should_email = if post_type == "post" {
            if let (Some(ref new), Some(ref prev)) = (&new_status, &previous_status) {
                NewsletterService::should_send_email(new, Some(prev))
            } else {
                false
            }
        } else {
            false
        };

        // Generate lexical and plaintext from HTML if provided
        let (html_out, lexical_out, plaintext_out) = if let Some(ref l) = input.lexical {
            if !l.is_empty() {
                let options = RenderOptions {
                    db_pool: Some(self.db.clone()),
                    ..Default::default()
                };
                if let Ok(result) = crate::services::lexical_renderer::render_lexical_with_options(l, options).await {
                    (Some(result.html), Some(l.clone()), Some(result.plaintext))
                } else {
                    (input.html.clone(), Some(l.clone()), None)
                }
            } else if let Some(ref h) = input.html {
                let l_new = html_to_lexical(h);
                let p_new = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l_new), Some(p_new))
            } else {
                (None, None, None)
            }
        } else if let Some(ref h) = input.html {
            if !h.is_empty() {
                let l = html_to_lexical(h);
                let p = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l), Some(p))
            } else {
                (None, None, None)
            }
        } else {
            (None, None, None)
        };

        // --- Transaction: post update + tag sync + author sync ---
        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        let existing_row = sqlx::query("SELECT feature_image, newsletter_id, codeinjection_head, codeinjection_foot, custom_excerpt, published_at FROM posts WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("Failed to fetch existing post fields: {}", e))?;

        let existing_feature_image: Option<String> = existing_row.try_get("feature_image").ok();
        let existing_newsletter_id: Option<String> = existing_row.try_get("newsletter_id").ok();
        let existing_head: Option<String> = existing_row.try_get("codeinjection_head").ok();
        let existing_foot: Option<String> = existing_row.try_get("codeinjection_foot").ok();
        let existing_custom_excerpt: Option<String> = existing_row.try_get("custom_excerpt").ok();
        let existing_published_at: Option<chrono::NaiveDateTime> = existing_row.try_get("published_at").ok();

        let feature_image = match input.feature_image.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_feature_image,
        };
        let newsletter_id = match input.newsletter_id.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_newsletter_id,
        };
        let codeinjection_head = match input.codeinjection_head.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_head,
        };
        let codeinjection_foot = match input.codeinjection_foot.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_foot,
        };
        let custom_excerpt = match input.custom_excerpt.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_custom_excerpt,
        };

        let mut published_at = input.published_at.as_deref().and_then(|s| {
            let trimmed = s.trim();
            chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M")
                .or_else(|_| chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S"))
                .ok()
        });

        if published_at.is_none() {
            if let Some(ref status) = new_status {
                if status == "published" {
                    published_at = existing_published_at.or(Some(now));
                }
            }
        }

        let html_for_update = html_out.clone().or(input.html.clone());
        sqlx::query(
            "UPDATE posts SET title = COALESCE(?, title), slug = COALESCE(?, slug), html = COALESCE(?, html), lexical = COALESCE(?, lexical), plaintext = COALESCE(?, plaintext), status = COALESCE(?, status), featured = COALESCE(?, featured), feature_image = ?, newsletter_id = ?, codeinjection_head = ?, codeinjection_foot = ?, custom_excerpt = ?, published_at = ?, updated_at = ? WHERE id = ? AND type = ?"
        )
        .bind(&input.title)
        .bind(&input.slug)
        .bind(&html_for_update)
        .bind(&lexical_out)
        .bind(&plaintext_out)
        .bind(&input.status)
        .bind(input.featured.map(|f| f as i8))
        .bind(&feature_image)
        .bind(&newsletter_id)
        .bind(&codeinjection_head)
        .bind(&codeinjection_foot)
        .bind(&custom_excerpt)
        .bind(published_at)
        .bind(now)
        .bind(id)
        .bind(&post_type)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to update {}: {}", post_type, e))?;

        // Sync tags, authors, and meta within the transaction
        sync_post_tags(&mut *tx, id, input.tags.as_ref()).await?;
        sync_post_authors(&mut *tx, id, input.authors.as_ref()).await?;
        sync_post_meta(&mut *tx, id, &input).await?;

        tx.commit().await.map_err(|e| format!("Failed to commit post update: {}", e))?;
        tracing::info!(post_id = %id, "Post updated with tags and authors");
        // --- End transaction ---

        if should_email {
            let state_clone = state.clone();
            let post_id = id.to_string();
            tokio::spawn(async move {
                if let Err(e) = NewsletterService::send_post_as_email(state_clone, &post_id).await {
                    tracing::error!("Failed to send newsletter for post {}: {}", post_id, e);
                }
            });
        }

        // Create revision (outside tx, best-effort)
        let status = input.status.clone().unwrap_or_else(|| "draft".to_string());
        let _ = self.create_revision(
            id,
            input.title.as_deref(),
            lexical_out.as_deref(),
            Some("1"),
            &status,
            "explicit_save",
            input.feature_image.as_deref(),
            input.feature_image_alt.as_deref(),
            input.feature_image_caption.as_deref(),
            input.custom_excerpt.as_deref(),
        ).await;

        // Return the updated post
        let post = sqlx::query_as!(
            Post,
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured as "featured!", posts.type as "type!", posts.status as "status!", posts.locale, posts.visibility as "visibility!", posts.email_recipient_filter, posts.created_at as "created_at!", posts.created_by as "created_by!", posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image as "show_title_and_feature_image!", posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as "author_name!"
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.id = ?
            "#,
            id
        )
        .fetch_one(&self.db)
        .await
        .map_err(|e| format!("Failed to fetch updated post: {}", e))?;

        Ok(post)
    }

    pub async fn create_page(&self, input: PostInput) -> Result<Post, String> {
        self.create_post_with_type(input, "page").await
    }

    pub async fn update_page(&self, id: &str, input: PostInput) -> Result<Post, String> {
        self.update_post_with_type(id, input, "page").await
    }

    async fn create_post_with_type(&self, input: PostInput, post_type: &str) -> Result<Post, String> {
        let id = crate::models::generate_object_id();
        let uuid_str = Uuid::new_v4().to_string();
        let now = Utc::now().naive_utc();
        let slug = input.slug.clone().unwrap_or_else(|| {
            input.title.clone().unwrap_or_else(|| "untitled".to_string()).to_lowercase().replace(' ', "-")
        });

        let (html_out, lexical_out, plaintext_out) = if let Some(ref l) = input.lexical {
            if !l.is_empty() {
                let options = RenderOptions {
                    db_pool: Some(self.db.clone()),
                    ..Default::default()
                };
                if let Ok(result) = crate::services::lexical_renderer::render_lexical_with_options(l, options).await {
                    (Some(result.html), Some(l.clone()), Some(result.plaintext))
                } else {
                    (input.html.clone(), Some(l.clone()), None)
                }
            } else if let Some(ref h) = input.html {
                let l_new = html_to_lexical(h);
                let p_new = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l_new), Some(p_new))
            } else {
                (None, None, None)
            }
        } else if let Some(ref h) = input.html {
            if !h.is_empty() {
                let l = html_to_lexical(h);
                let p = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l), Some(p))
            } else {
                (None, None, None)
            }
        } else {
            (None, None, None)
        };

        let feature_image = input.feature_image.as_ref().filter(|s| !s.is_empty());
        let newsletter_id = input.newsletter_id.as_ref().filter(|s| !s.is_empty());
        let codeinjection_head = input.codeinjection_head.as_ref().filter(|s| !s.is_empty());
        let codeinjection_foot = input.codeinjection_foot.as_ref().filter(|s| !s.is_empty());
        let custom_excerpt = input.custom_excerpt.as_ref().filter(|s| !s.is_empty());

        // --- Transaction: page insert + tag sync + author sync ---
        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        sqlx::query(
            "INSERT INTO posts (id, uuid, title, slug, html, lexical, plaintext, status, featured, type, created_at, created_by, updated_at, updated_by, feature_image, email_recipient_filter, newsletter_id, codeinjection_head, codeinjection_foot, custom_excerpt) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, '1', ?, '1', ?, 'all', ?, ?, ?, ?)"
        )
        .bind(&id)
        .bind(&uuid_str)
        .bind(&input.title)
        .bind(&slug)
        .bind(&html_out)
        .bind(&lexical_out)
        .bind(&plaintext_out)
        .bind(input.status.clone().unwrap_or_else(|| "draft".to_string()))
        .bind(input.featured.unwrap_or(false) as i8)
        .bind(post_type)
        .bind(now)
        .bind(now)
        .bind(feature_image)
        .bind(newsletter_id)
        .bind(codeinjection_head)
        .bind(codeinjection_foot)
        .bind(custom_excerpt)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to create {}: {}", post_type, e))?;

        sync_post_tags(&mut *tx, &id, input.tags.as_ref()).await?;
        sync_post_authors(&mut *tx, &id, input.authors.as_ref()).await?;
        sync_post_meta(&mut *tx, &id, &input).await?;

        tx.commit().await.map_err(|e| format!("Failed to commit {} creation: {}", post_type, e))?;
        tracing::info!(post_id = %id, post_type, "Page created with tags and authors");
        // --- End transaction ---

        // Create revision (outside tx, best-effort)
        let status = input.status.clone().unwrap_or_else(|| "draft".to_string());
        let _ = self.create_revision(
            &id,
            input.title.as_deref(),
            lexical_out.as_deref(),
            Some("1"),
            &status,
            "initial_revision",
            input.feature_image.as_deref(),
            input.feature_image_alt.as_deref(),
            input.feature_image_caption.as_deref(),
            input.custom_excerpt.as_deref(),
        ).await;

        let post = sqlx::query_as!(
            Post,
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured as "featured!", posts.type as "type!", posts.status as "status!", posts.locale, posts.visibility as "visibility!", posts.email_recipient_filter, posts.created_at as "created_at!", posts.created_by as "created_by!", posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image as "show_title_and_feature_image!", posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as "author_name!"
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.id = ?
            "#,
            id
        )
        .fetch_one(&self.db)
        .await
        .map_err(|e| format!("Failed to fetch created {}: {}", post_type, e))?;

        Ok(post)
    }

    async fn update_post_with_type(&self, id: &str, input: PostInput, post_type: &str) -> Result<Post, String> {
        let now = Utc::now().naive_utc();

        let (html_out, lexical_out, plaintext_out) = if let Some(ref l) = input.lexical {
            if !l.is_empty() {
                let options = RenderOptions {
                    db_pool: Some(self.db.clone()),
                    ..Default::default()
                };
                if let Ok(result) = crate::services::lexical_renderer::render_lexical_with_options(l, options).await {
                    (Some(result.html), Some(l.clone()), Some(result.plaintext))
                } else {
                    (input.html.clone(), Some(l.clone()), None)
                }
            } else if let Some(ref h) = input.html {
                let l_new = html_to_lexical(h);
                let p_new = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l_new), Some(p_new))
            } else {
                (None, None, None)
            }
        } else if let Some(ref h) = input.html {
            if !h.is_empty() {
                let l = html_to_lexical(h);
                let p = strip_html_to_plaintext(h);
                (Some(h.clone()), Some(l), Some(p))
            } else {
                (None, None, None)
            }
        } else {
            (None, None, None)
        };

        // --- Transaction: page update + tag sync + author sync ---
        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        let existing_row = sqlx::query("SELECT feature_image, newsletter_id, codeinjection_head, codeinjection_foot, custom_excerpt FROM posts WHERE id = ?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("Failed to fetch existing post fields: {}", e))?;

        let existing_feature_image: Option<String> = existing_row.try_get("feature_image").ok();
        let existing_newsletter_id: Option<String> = existing_row.try_get("newsletter_id").ok();
        let existing_head: Option<String> = existing_row.try_get("codeinjection_head").ok();
        let existing_foot: Option<String> = existing_row.try_get("codeinjection_foot").ok();
        let existing_custom_excerpt: Option<String> = existing_row.try_get("custom_excerpt").ok();

        let feature_image = match input.feature_image.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_feature_image,
        };
        let newsletter_id = match input.newsletter_id.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_newsletter_id,
        };
        let codeinjection_head = match input.codeinjection_head.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_head,
        };
        let codeinjection_foot = match input.codeinjection_foot.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_foot,
        };
        let custom_excerpt = match input.custom_excerpt.as_ref() {
            Some(s) => if s.is_empty() { None } else { Some(s.clone()) },
            None => existing_custom_excerpt,
        };

        let html_for_update = html_out.clone().or(input.html.clone());
        sqlx::query(
            "UPDATE posts SET title = COALESCE(?, title), slug = COALESCE(?, slug), html = COALESCE(?, html), lexical = COALESCE(?, lexical), plaintext = COALESCE(?, plaintext), status = COALESCE(?, status), featured = COALESCE(?, featured), feature_image = ?, newsletter_id = ?, codeinjection_head = ?, codeinjection_foot = ?, custom_excerpt = ?, updated_at = ? WHERE id = ? AND type = ?"
        )
        .bind(&input.title)
        .bind(&input.slug)
        .bind(&html_for_update)
        .bind(&lexical_out)
        .bind(&plaintext_out)
        .bind(&input.status)
        .bind(input.featured.map(|f| f as i8))
        .bind(&feature_image)
        .bind(&newsletter_id)
        .bind(&codeinjection_head)
        .bind(&codeinjection_foot)
        .bind(&custom_excerpt)
        .bind(now)
        .bind(id)
        .bind(post_type)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to update {}: {}", post_type, e))?;

        sync_post_tags(&mut *tx, id, input.tags.as_ref()).await?;
        sync_post_authors(&mut *tx, id, input.authors.as_ref()).await?;
        sync_post_meta(&mut *tx, id, &input).await?;

        tx.commit().await.map_err(|e| format!("Failed to commit {} update: {}", post_type, e))?;
        tracing::info!(post_id = %id, post_type, "Page updated with tags and authors");
        // --- End transaction ---

        // Create revision (outside tx, best-effort)
        let status = input.status.clone().unwrap_or_else(|| "draft".to_string());
        let _ = self.create_revision(
            id,
            input.title.as_deref(),
            lexical_out.as_deref(),
            Some("1"),
            &status,
            "explicit_save",
            input.feature_image.as_deref(),
            input.feature_image_alt.as_deref(),
            input.feature_image_caption.as_deref(),
            input.custom_excerpt.as_deref(),
        ).await;

        let post = sqlx::query_as!(
            Post,
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured as "featured!", posts.type as "type!", posts.status as "status!", posts.locale, posts.visibility as "visibility!", posts.email_recipient_filter, posts.created_at as "created_at!", posts.created_by as "created_by!", posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image as "show_title_and_feature_image!", posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as "author_name!"
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.id = ?
            "#,
            id
        )
        .fetch_one(&self.db)
        .await
        .map_err(|e| format!("Failed to fetch updated {}: {}", post_type, e))?;

        Ok(post)
    }

    pub async fn copy_post(&self, id: &str) -> Result<Post, String> {
        let original = sqlx::query_as!(
            Post,
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured as "featured!", posts.type as "type!", posts.status as "status!", posts.locale, posts.visibility as "visibility!", posts.email_recipient_filter, posts.created_at as "created_at!", posts.created_by as "created_by!", posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image as "show_title_and_feature_image!", posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as "author_name!"
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
        .map_err(|e| format!("Failed to find post to copy: {}", e))?
        .ok_or_else(|| "Post not found".to_string())?;

        let base_slug = original.slug.clone().unwrap_or_else(|| "untitled".to_string());
        let mut new_slug = format!("{}-1", base_slug);
        let mut counter = 1;
        loop {
            let count_res = sqlx::query!(
                "SELECT COUNT(*) as count FROM posts WHERE slug = ?",
                new_slug
            )
            .fetch_one(&self.db)
            .await;
            
            match count_res {
                Ok(row) => {
                    if row.count == 0 {
                        break;
                    }
                }
                Err(e) => return Err(format!("Database error checking slug: {}", e)),
            }
            counter += 1;
            new_slug = format!("{}-{}", base_slug, counter);
        }

        let new_id = crate::models::generate_object_id();
        let new_uuid = Uuid::new_v4().to_string();
        let now = Utc::now().naive_utc();

        let original_tags = sqlx::query!(
            "SELECT tag_id, sort_order FROM posts_tags WHERE post_id = ? ORDER BY sort_order",
            id
        )
        .fetch_all(&self.db)
        .await
        .map_err(|e| format!("Failed to fetch original tags: {}", e))?;

        let original_authors = sqlx::query!(
            "SELECT author_id, sort_order FROM posts_authors WHERE post_id = ? ORDER BY sort_order",
            id
        )
        .fetch_all(&self.db)
        .await
        .map_err(|e| format!("Failed to fetch original authors: {}", e))?;

        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        let title_val = original.title.as_deref().unwrap_or("Untitled");
        let email_rec_val = original.email_recipient_filter.as_deref().unwrap_or("all");

        sqlx::query(
            r#"
            INSERT INTO posts (
                id, uuid, title, slug, html, lexical, plaintext, status, featured, type, locale, visibility,
                email_recipient_filter, created_at, created_by, updated_at, updated_by, published_at, published_by,
                custom_excerpt, codeinjection_head, codeinjection_foot, custom_template, canonical_url, newsletter_id,
                show_title_and_feature_image, comment_id, feature_image
            ) VALUES (?, ?, ?, ?, ?, ?, ?, 'draft', ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#
        )
        .bind(&new_id)
        .bind(&new_uuid)
        .bind(title_val)
        .bind(&new_slug)
        .bind(&original.html)
        .bind(&original.lexical)
        .bind(&original.plaintext)
        .bind(original.featured)
        .bind(&original.r#type)
        .bind(&original.locale)
        .bind(&original.visibility)
        .bind(email_rec_val)
        .bind(now)
        .bind(&original.created_by)
        .bind(now)
        .bind(&original.created_by)
        .bind(&original.custom_excerpt)
        .bind(&original.codeinjection_head)
        .bind(&original.codeinjection_foot)
        .bind(&original.custom_template)
        .bind(&original.canonical_url)
        .bind(&original.newsletter_id)
        .bind(original.show_title_and_feature_image)
        .bind(&original.comment_id)
        .bind(&original.feature_image)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Failed to insert duplicated post: {}", e))?;

        if original.feature_image_alt.is_some() || original.feature_image_caption.is_some() {
            let pm_id = crate::models::generate_object_id();
            sqlx::query(
                "INSERT INTO posts_meta (id, post_id, feature_image_alt, feature_image_caption) VALUES (?, ?, ?, ?)"
            )
            .bind(&pm_id)
            .bind(&new_id)
            .bind(&original.feature_image_alt)
            .bind(&original.feature_image_caption)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Failed to insert duplicated posts_meta: {}", e))?;
        }

        for tag in original_tags {
            let pt_id = crate::models::generate_object_id();
            sqlx::query(
                "INSERT INTO posts_tags (id, post_id, tag_id, sort_order) VALUES (?, ?, ?, ?)"
            )
            .bind(&pt_id)
            .bind(&new_id)
            .bind(&tag.tag_id)
            .bind(tag.sort_order)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Failed to insert duplicated post tag: {}", e))?;
        }

        for author in original_authors {
            let pa_id = crate::models::generate_object_id();
            sqlx::query(
                "INSERT INTO posts_authors (id, post_id, author_id, sort_order) VALUES (?, ?, ?, ?)"
            )
            .bind(&pa_id)
            .bind(&new_id)
            .bind(&author.author_id)
            .bind(author.sort_order)
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("Failed to insert duplicated post author: {}", e))?;
        }

        tx.commit().await.map_err(|e| format!("Failed to commit copy post transaction: {}", e))?;

        let new_post = sqlx::query_as!(
            Post,
            r#"
            SELECT posts.id, posts.uuid, posts.title, posts.slug, posts.html, posts.comment_id, posts.feature_image, posts.featured as "featured!", posts.type as "type!", posts.status as "status!", posts.locale, posts.visibility as "visibility!", posts.email_recipient_filter, posts.created_at as "created_at!", posts.created_by as "created_by!", posts.updated_at, posts.updated_by, posts.published_at, posts.published_by, posts.custom_excerpt, posts.codeinjection_head, posts.codeinjection_foot, posts.custom_template, posts.canonical_url, posts.newsletter_id, posts.show_title_and_feature_image as "show_title_and_feature_image!", posts.plaintext, posts.lexical, pm.feature_image_alt, pm.feature_image_caption, COALESCE(users.name, 'Anonymous') as "author_name!"
            FROM posts
            LEFT JOIN users ON posts.created_by = users.id
            LEFT JOIN posts_meta pm ON posts.id = pm.post_id
            WHERE posts.id = ?
            "#,
            &new_id
        )
        .fetch_one(&self.db)
        .await
        .map_err(|e| format!("Failed to retrieve copied post: {}", e))?;

        Ok(new_post)
    }

    pub async fn delete_page(&self, id: &str) -> Result<(), sqlx::Error> {
        self.delete_post_with_type(id, "page").await
    }

    pub async fn publish_post_or_page(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE posts SET status = 'published', published_at = NOW() WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn unpublish_post_or_page(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE posts SET status = 'draft', published_at = NULL WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn bulk_publish_posts_or_pages(&self, ids: &[String]) -> Result<(), sqlx::Error> {
        for id in ids {
            self.publish_post_or_page(id).await?;
        }
        Ok(())
    }

    pub async fn bulk_unpublish_posts_or_pages(&self, ids: &[String]) -> Result<(), sqlx::Error> {
        for id in ids {
            self.unpublish_post_or_page(id).await?;
        }
        Ok(())
    }
}
