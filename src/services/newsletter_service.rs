use crate::services::lexical_renderer::{render_lexical_with_options, RenderOptions};
use crate::models::{AppState, Newsletter};
use std::sync::Arc;
use sqlx::mysql::MySqlPool;
use serde::{Serialize};

#[derive(Serialize, Clone, Debug)]
pub struct AdminNewsletter {
    pub id: String,
    pub uuid: String,
    pub name: String,
    pub description: Option<String>,
    pub sender_name: Option<String>,
    pub sender_email: Option<String>,
    pub sender_reply_to: String,
    pub subscribe_on_signup: i8,
    pub status: String,
    pub slug: String,
    pub sort_order: u32,
    pub visibility: String,
    pub created_at: Option<chrono::NaiveDateTime>,
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub header_image: Option<String>,
    pub show_header_icon: i8,
    pub show_header_title: i8,
    pub show_header_name: i8,
    pub show_post_title_section: i8,
    pub title_font_category: Option<String>,
    pub title_alignment: Option<String>,
    pub show_excerpt: i8,
    pub show_feature_image: i8,
    pub body_font_category: Option<String>,
    pub feedback_enabled: i8,
    pub show_comment_cta: i8,
    pub show_latest_posts: i8,
    pub show_subscription_details: i8,
    pub footer_content: Option<String>,
    pub show_badge: i8,
    pub background_color: Option<String>,
}

pub struct NewsletterService;

impl NewsletterService {
    pub async fn send_post_as_email(
        state: Arc<AppState>,
        post_id: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        #[derive(sqlx::FromRow)]
        struct PostRow {
            #[allow(dead_code)]
            id: String,
            title: Option<String>,
            slug: Option<String>,
            html: Option<String>,
            lexical: Option<String>,
            newsletter_id: Option<String>,
            feature_image: Option<String>,
            custom_excerpt: Option<String>,
            published_at: Option<chrono::NaiveDateTime>,
        }

        let post_result: Option<PostRow> = sqlx::query_as!(
            PostRow,
            "SELECT id, title, slug, html, lexical, newsletter_id, feature_image, custom_excerpt, published_at FROM posts WHERE id = ?",
            post_id
        )
        .fetch_optional(&state.db)
        .await?;

        let post = match post_result {
            Some(p) => p,
            None => {
                tracing::debug!("Post {} not found, skipping email send", post_id);
                return Ok(());
            }
        };

        let newsletter_id = match post.newsletter_id {
            Some(nid) => nid,
            None => {
                tracing::debug!("Post {} has no newsletter_id, skipping email send", post_id);
                return Ok(());
            }
        };

        let newsletter = sqlx::query!(
            r#"
            SELECT 
                id, name, sender_email, sender_name, sender_reply_to,
                header_image, show_header_icon, show_header_title, show_header_name,
                show_post_title_section, title_font_category, title_alignment, show_excerpt, show_feature_image,
                body_font_category, feedback_enabled, show_comment_cta, show_latest_posts, show_subscription_details,
                footer_content, show_badge
            FROM newsletters 
            WHERE id = ?
            "#,
            &newsletter_id
        )
        .fetch_one(&state.db)
        .await?;

        if newsletter.sender_email.is_none() {
            tracing::warn!("Newsletter {} has no sender_email, skipping email send", newsletter_id);
            return Ok(());
        }

        let members = sqlx::query!(
            r#"
            SELECT m.id, m.email, m.name, m.created_at
            FROM members m
            JOIN members_newsletters mn ON m.id = mn.member_id
            WHERE mn.newsletter_id = ? AND m.email IS NOT NULL
            "#,
            &newsletter_id
        )
        .fetch_all(&state.db)
        .await?;

        if members.is_empty() {
            tracing::debug!("No members subscribed to newsletter {}", newsletter_id);
            return Ok(());
        }

        let _site_title = state.settings.get_string("title").await
            .ok()
            .flatten()
            .unwrap_or_else(|| "Ghost".to_string());
        
        let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());

        let site_url = state.settings.get_string("url").await
            .ok()
            .flatten()
            .unwrap_or_else(|| ghost_url.clone());

        let post_slug = post.slug.unwrap_or_else(|| "post".to_string());
        let post_title = post.title.unwrap_or_else(|| "New Post".to_string());
        let post_url = format!("{}/{}", site_url.trim_end_matches('/'), post_slug);
        let mut post_html = post.html.unwrap_or_default();

        if let Some(ref lexical_json) = post.lexical {
            if !lexical_json.is_empty() {
                match render_lexical_with_options(
                    lexical_json,
                    RenderOptions {
                        target: "email".to_string(),
                        site_url: Some(site_url.clone()),
                        post_url: Some(post_url.clone()),
                    },
                ) {
                    Ok(result) => {
                        post_html = result.html;
                    }
                    Err(e) => {
                        tracing::warn!("Failed to re-render lexical for email, using stored HTML: {}", e);
                    }
                }
            }
        }

        let ghost_url_base = ghost_url.trim_end_matches('/');
        post_html = post_html.replace("__GHOST_URL__", ghost_url_base);
        
        let site_url_base = site_url.trim_end_matches('/');
        let src_regex = regex::Regex::new(r#"src="(/[^"]+)""#).unwrap();
        post_html = src_regex.replace_all(&post_html, |caps: &regex::Captures| {
            format!("src=\"{}{}\"", site_url_base, &caps[1])
        }).to_string();

        let href_regex = regex::Regex::new(r#"href="(/[^"]+)""#).unwrap();
        post_html = href_regex.replace_all(&post_html, |caps: &regex::Captures| {
            format!("href=\"{}{}\"", site_url_base, &caps[1])
        }).to_string();

        let email_subject = post_title.clone();
        
        let make_absolute = |url: Option<String>| -> Option<String> {
            url.map(|u| if u.starts_with("http") { u } else { format!("{}/{}", site_url.trim_end_matches('/'), u.trim_start_matches('/')) })
        };
        
        let header_image = make_absolute(newsletter.header_image.clone().map(|i| i.replace("__GHOST_URL__", "")));
        let feature_image = make_absolute(post.feature_image.clone());
        let site_icon = make_absolute(state.settings.get_string("icon").await.ok().flatten());

        let data = serde_json::json!({
            "newsletter": {
                "name": newsletter.name,
                "showPostTitleSection": newsletter.show_post_title_section != 0,
                "showExcerpt": newsletter.show_excerpt != 0,
                "showCommentCta": newsletter.show_comment_cta != 0,
                "showSubscriptionDetails": newsletter.show_subscription_details != 0,
            },
            "post": {
                "title": post_title,
                "url": post_url.clone(),
                "customExcerpt": post.custom_excerpt,
                "feature_image": feature_image,
                "feature_image_alt": Option::<String>::None,
                "feature_image_caption": Option::<String>::None,
                "authors": "The Author", 
                "publishedAt": post.published_at.map(|d| d.format("%d %b %Y").to_string()).unwrap_or_default(),
                "commentUrl": format!("{}#comments", post_url),
            },
            "html": post_html,
            "headerImage": header_image,
            "siteIconUrl": site_icon,
            "showHeaderIcon": newsletter.show_header_icon != 0,
            "showHeaderTitle": newsletter.show_header_title != 0,
            "showHeaderName": newsletter.show_header_name != 0,
            "showFeatureImage": newsletter.show_feature_image != 0,
            "classes": {
                "title": format!("post-title {}", newsletter.title_alignment),
                "titleLink": "post-title-link",
                "excerpt": "post-excerpt",
                "meta": "post-meta",
                "body": if newsletter.body_font_category == "sans_serif" { "post-content-sans-serif".to_string() } else { "post-content".to_string() },
            },
            "paywall": false,
            "footerContent": newsletter.footer_content,
            "year": chrono::Utc::now().format("%Y").to_string(),
            "showBadge": newsletter.show_badge != 0,
            "preheader": post_title,
        });

        let email_html = crate::render_template(&state, "admin/templates/email/newsletter", data, None, None, None
        ).await;

        let mail_service = state.mailer.clone();
        
        for member in members {
            let personalized_html = email_html.replace(
                "%%{name, \"not provided\"}%%", 
                member.name.as_deref().unwrap_or("there")
            ).replace(
                "%%{email}%%", 
                &member.email
            ).replace(
                "%%{created_at}%%",
                &member.created_at.format("%d %b %Y").to_string()
            ).replace(
                "%%{manage_account_url}%%",
                &format!("{}/#/portal/account", site_url.trim_end_matches('/'))
            ).replace(
                "%%{unsubscribe_url}%%",
                &format!("{}/unsubscribe?email={}", site_url.trim_end_matches('/'), member.email)
            ).replace(
                "%%{status}%%",
                "free"
            ).replace(
                "%%{status_text}%%",
                "Thanks for being a subscriber!"
            ).replace(
                "%%{name_class}%%",
                if member.name.is_some() { "" } else { "hide" }
            );
            
            let member_email = &member.email;
            
            match mail_service.send_email(member_email, &email_subject, &personalized_html).await {
                Ok(_) => {
                    tracing::info!("Sent newsletter email for post '{}' to {}", post_title, member_email);
                }
                Err(e) => {
                    tracing::error!("Failed to send newsletter email to {}: {}", member_email, e);
                }
            }
        }

        Ok(())
    }

    pub fn should_send_email(current_status: &str, previous_status: Option<&str>) -> bool {
        let current = current_status.to_lowercase();
        let previous = previous_status.map(|s| s.to_lowercase()).unwrap_or_default();
        
        (current == "published" || current == "sent")
            && !(previous == "published" || previous == "sent")
    }
}

pub struct AdminNewsletterService {
    db: MySqlPool,
}

impl AdminNewsletterService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_newsletters(&self, status: &str) -> Result<Vec<Newsletter>, sqlx::Error> {
        sqlx::query_as!(
            Newsletter,
            r#"
            SELECT id, name, description, status, sender_name, sender_email, sender_reply_to, subscribe_on_signup
            FROM newsletters
            WHERE status = ?
            ORDER BY sort_order ASC, created_at DESC
            "#,
            status
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_all_newsletters(&self) -> Result<Vec<Newsletter>, sqlx::Error> {
        sqlx::query_as::<_, Newsletter>("SELECT * FROM newsletters")
            .fetch_all(&self.db)
            .await
    }

    pub async fn get_newsletter_by_id_raw(&self, id: &str) -> Result<Option<Newsletter>, sqlx::Error> {
        sqlx::query_as::<_, Newsletter>("SELECT * FROM newsletters WHERE id = ? OR slug = ?")
            .bind(id)
            .bind(id)
            .fetch_optional(&self.db)
            .await
    }

    pub async fn create_newsletter_simple(&self, name: String, description: Option<String>, status: &str, slug: String) -> Result<String, sqlx::Error> {
        let id = uuid::Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
        let uuid = uuid::Uuid::new_v4().to_string();

        sqlx::query!(
            "INSERT INTO newsletters (id, uuid, name, description, status, slug, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, NOW(), NOW())",
            id, uuid, name, description, status, slug
        )
        .execute(&self.db)
        .await?;

        Ok(id)
    }

    pub async fn update_newsletter_simple(&self, id: &str, name: String, description: Option<String>, status: &str) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE newsletters SET name = ?, description = ?, status = ?, updated_at = NOW() WHERE id = ?",
            name, description, status, id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn archive_newsletter(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE newsletters SET status = 'archived', updated_at = NOW() WHERE id = ?",
            id
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn get_newsletter(&self, id: &str) -> Result<Option<AdminNewsletter>, sqlx::Error> {
        sqlx::query_as!(
            AdminNewsletter,
            r#"
            SELECT 
                id, uuid, name, description, sender_name, sender_email, sender_reply_to, subscribe_on_signup, status, slug, sort_order as "sort_order!", visibility, created_at, updated_at,
                header_image, show_header_icon as "show_header_icon!", show_header_title as "show_header_title!", show_header_name as "show_header_name!",
                show_post_title_section as "show_post_title_section!", title_font_category, title_alignment, show_excerpt as "show_excerpt!", show_feature_image as "show_feature_image!",
                body_font_category, feedback_enabled as "feedback_enabled!", show_comment_cta as "show_comment_cta!", show_latest_posts as "show_latest_posts!", show_subscription_details as "show_subscription_details!",
                footer_content, show_badge as "show_badge!", background_color
            FROM newsletters
            WHERE id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn create_newsletter(
        &self,
        name: &str,
        description: Option<&str>,
        sender_name: Option<&str>,
        sender_email: Option<&str>,
        sender_reply_to: Option<&str>,
        subscribe_on_signup: i32,
        header_image: Option<&str>,
        show_header_icon: i32,
        show_header_title: i32,
        show_header_name: i32,
        show_post_title_section: i32,
        title_font_category: &str,
        title_alignment: &str,
        show_excerpt: i32,
        show_feature_image: i32,
        body_font_category: &str,
        feedback_enabled: i32,
        show_comment_cta: i32,
        show_latest_posts: i32,
        show_subscription_details: i32,
        footer_content: Option<&str>,
        show_badge: i32,
    ) -> Result<String, sqlx::Error> {
        let new_id = uuid::Uuid::new_v4().to_string().replace("-", "").chars().take(24).collect::<String>();
        let uuid = uuid::Uuid::new_v4().to_string();
        let slug = name.to_lowercase().replace(" ", "-");

        sqlx::query!(
            r#"
            INSERT INTO newsletters (
                id, uuid, name, description, sender_name, sender_email, sender_reply_to, subscribe_on_signup, status, slug, sort_order, visibility, created_at, updated_at,
                header_image, show_header_icon, show_header_title, show_header_name,
                show_post_title_section, title_font_category, title_alignment, show_excerpt, show_feature_image,
                body_font_category, feedback_enabled, show_comment_cta, show_latest_posts, show_subscription_details,
                footer_content, show_badge
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'active', ?, 0, 'members', NOW(), NOW(), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            new_id, uuid, name, description, sender_name, sender_email,
            sender_reply_to.unwrap_or("newsletter"),
            subscribe_on_signup, slug,
            header_image,
            show_header_icon,
            show_header_title,
            show_header_name,
            show_post_title_section,
            title_font_category,
            title_alignment,
            show_excerpt,
            show_feature_image,
            body_font_category,
            feedback_enabled,
            show_comment_cta,
            show_latest_posts,
            show_subscription_details,
            footer_content,
            show_badge
        )
        .execute(&self.db)
        .await?;

        Ok(new_id)
    }

    pub async fn update_newsletter(
        &self,
        id: &str,
        name: &str,
        description: Option<&str>,
        sender_name: Option<&str>,
        sender_email: Option<&str>,
        sender_reply_to: Option<&str>,
        subscribe_on_signup: i32,
        header_image: Option<&str>,
        show_header_icon: i32,
        show_header_title: i32,
        show_header_name: i32,
        show_post_title_section: i32,
        title_font_category: &str,
        title_alignment: &str,
        show_excerpt: i32,
        show_feature_image: i32,
        body_font_category: &str,
        feedback_enabled: i32,
        show_comment_cta: i32,
        show_latest_posts: i32,
        show_subscription_details: i32,
        footer_content: Option<&str>,
        show_badge: i32,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            UPDATE newsletters 
            SET name = ?, description = ?, sender_name = ?, sender_email = ?, sender_reply_to = ?, subscribe_on_signup = ?, updated_at = NOW(),
                header_image = ?, show_header_icon = ?, show_header_title = ?, show_header_name = ?, show_post_title_section = ?,
                title_font_category = ?, title_alignment = ?, show_excerpt = ?, show_feature_image = ?, body_font_category = ?,
                feedback_enabled = ?, show_comment_cta = ?, show_latest_posts = ?, show_subscription_details = ?, footer_content = ?, show_badge = ?,
                background_color = 'light'
            WHERE id = ?
            "#,
            name,
            description,
            sender_name,
            sender_email,
            sender_reply_to.unwrap_or("newsletter"),
            subscribe_on_signup,
            header_image,
            show_header_icon,
            show_header_title,
            show_header_name,
            show_post_title_section,
            title_font_category,
            title_alignment,
            show_excerpt,
            show_feature_image,
            body_font_category,
            feedback_enabled,
            show_comment_cta,
            show_latest_posts,
            show_subscription_details,
            footer_content,
            show_badge,
            id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }
}
