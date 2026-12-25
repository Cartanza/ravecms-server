use crate::models::Tag;
use sqlx::{FromRow, Row};
use sqlx::mysql::MySqlPool;
use chrono::Utc;

pub struct TagService {
    db: MySqlPool,
}

impl TagService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_all_tags(&self, limit: u32, offset: u32) -> Result<Vec<Tag>, sqlx::Error> {
        sqlx::query_as!(
            Tag,
            r#"
            SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
            FROM tags
            ORDER BY name ASC
            LIMIT ? OFFSET ?
            "#,
            limit,
            offset
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_tag(&self, slug: &str) -> Result<Option<Tag>, sqlx::Error> {
        sqlx::query_as!(
            Tag,
            r#"
            SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
            FROM tags
            WHERE slug = ?
            LIMIT 1
            "#,
            slug
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_tag_by_id(&self, id: &str) -> Result<Option<Tag>, sqlx::Error> {
        sqlx::query_as!(
            Tag,
            r#"
            SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
            FROM tags
            WHERE id = ?
            LIMIT 1
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn create_tag(
        &self,
        name: &str,
        slug: Option<&str>,
        description: Option<&str>,
        feature_image: Option<&str>,
        visibility: Option<&str>,
        accent_color: Option<&str>,
    ) -> Result<Tag, sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();
        let slug_value = if let Some(s) = slug {
            s.to_string()
        } else {
            name.to_lowercase().replace(' ', "-")
        };
        let visibility = visibility.unwrap_or("public");

        sqlx::query!(
            r#"
            INSERT INTO tags (id, name, slug, description, feature_image, visibility, accent_color, created_at, created_by, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, '1', ?)
            "#,
            id,
            name,
            slug_value,
            description,
            feature_image,
            visibility,
            accent_color,
            now,
            now
        )
        .execute(&self.db)
        .await?;

        let tag = sqlx::query_as!(
            Tag,
            r#"
            SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
            FROM tags
            WHERE id = ?
            "#,
            id
        )
        .fetch_one(&self.db)
        .await?;

        Ok(tag)
    }

    pub async fn update_tag(
        &self,
        id: &str,
        name: &str,
        slug: Option<&str>,
        description: Option<&str>,
        feature_image: Option<&str>,
        visibility: Option<&str>,
        accent_color: Option<&str>,
    ) -> Result<Tag, sqlx::Error> {
        let now = Utc::now().naive_utc();

        sqlx::query!(
            r#"
            UPDATE tags
            SET name = ?,
                slug = COALESCE(?, slug),
                description = ?,
                feature_image = ?,
                visibility = COALESCE(?, visibility),
                accent_color = ?,
                updated_at = ?
            WHERE id = ?
            "#,
            name,
            slug,
            description,
            feature_image,
            visibility,
            accent_color,
            now,
            id
        )
        .execute(&self.db)
        .await?;

        let tag = sqlx::query_as!(
            Tag,
            r#"
            SELECT id, name, slug, description, feature_image, visibility, meta_title, meta_description, og_image, og_title, og_description, twitter_image, twitter_title, twitter_description, codeinjection_head, codeinjection_foot, canonical_url, accent_color, created_at, updated_at, '' as url, 0 as count
            FROM tags
            WHERE id = ?
            "#,
            id
        )
        .fetch_one(&self.db)
        .await?;

        Ok(tag)
    }

    pub async fn delete_tag(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query!("DELETE FROM tags WHERE id = ?", id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn get_tags(&self, limit: u32, order: Option<&str>) -> Result<Vec<Tag>, sqlx::Error> {
        let order_clause = match order {
            Some(o) => {
                let parts: Vec<&str> = o.split_whitespace().collect();
                let column = match parts.first() {
                    Some(&"name") => "name",
                    Some(&"slug") => "slug",
                    Some(&"created_at") => "created_at",
                    Some(&"updated_at") => "updated_at",
                    _ => "name",
                };
                let direction = match parts.get(1).map(|s| s.to_lowercase()).as_deref() {
                    Some("desc") => "DESC",
                    _ => "ASC",
                };
                format!("{} {}", column, direction)
            }
            None => "name ASC".to_string(),
        };

        let query = format!(
            r#"
            SELECT t.id, t.name, t.slug, t.description, t.feature_image, t.visibility, 
                   t.meta_title, t.meta_description, t.og_image, t.og_title, t.og_description, 
                   t.twitter_image, t.twitter_title, t.twitter_description, 
                   t.codeinjection_head, t.codeinjection_foot, t.canonical_url, t.accent_color, 
                   t.created_at, t.updated_at, '' as url,
                   (SELECT COUNT(*) FROM posts_tags pt WHERE pt.tag_id = t.id AND EXISTS (SELECT 1 FROM posts p WHERE p.id = pt.post_id AND p.status = 'published' AND p.type = 'post')) as posts_count
            FROM tags t
            WHERE t.visibility = 'public'
            ORDER BY {}
            LIMIT ?
            "#,
            order_clause
        );

        let mut rows = sqlx::query(&query)
            .bind(limit)
            .fetch_all(&self.db)
            .await?;

        let mut tags = Vec::new();
        for row in rows.iter_mut() {
            let posts_count: Option<i64> = row.try_get("posts_count").ok();
            let mut tag: Tag = FromRow::from_row(row)?;
            tag.count = posts_count;
            tags.push(tag);
        }

        Ok(tags)
    }
}
