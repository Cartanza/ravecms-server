//! Ghost API response models.
//!
//! Data structures for serializing responses in Ghost API format.
//! Includes models for posts, pages, tags, authors, offers, etc.
//! Each model provides a `from_model()` or `from_raw()` constructor
//! to convert from internal database models to API response format.

use crate::api::common::{absolute_url, date_format, replace_ghost_url};
use crate::helpers::reading_time::calculate_reading_time;
pub use crate::models::PostEntryRaw;
use crate::models::{Author, Tag};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct GhostOfferTier {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct GhostOffer {
    pub id: String,
    pub name: String,
    pub display_title: String,
    pub display_description: String,
    pub r#type: String,
    pub cadence: String,
    pub amount: i32,
    pub duration: String,
    pub duration_in_months: Option<i32>,
    pub currency_restriction: bool,
    pub currency: Option<String>,
    pub status: String,
    pub tier: GhostOfferTier,
}

#[derive(Serialize, Clone)]
pub struct GhostAuthor {
    pub id: String,
    pub name: Option<String>,
    pub slug: Option<String>,
    pub profile_image: Option<String>,
    pub cover_image: Option<String>,
    pub bio: Option<String>,
    pub website: Option<String>,
    pub location: Option<String>,
    pub facebook: Option<String>,
    pub twitter: Option<String>,
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub url: String,
}

impl GhostAuthor {
    pub fn from_model(a: Author) -> Self {
        GhostAuthor {
            id: a.id,
            name: Some(a.name),
            slug: Some(a.slug.clone()),
            profile_image: a.profile_image.as_ref().map(|i| absolute_url(i)),
            cover_image: a.cover_image.as_ref().map(|i| absolute_url(i)),
            bio: a.bio,
            website: a.website,
            location: a.location,
            facebook: a.facebook,
            twitter: a.twitter,
            meta_title: a.meta_title,
            meta_description: a.meta_description,
            url: absolute_url(&format!("/author/{}", a.slug)),
        }
    }
}

#[derive(Serialize, Clone)]
pub struct GhostTag {
    pub id: String,
    pub name: Option<String>,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub feature_image: Option<String>,
    pub visibility: String,
    pub og_image: Option<String>,
    pub og_title: Option<String>,
    pub og_description: Option<String>,
    pub twitter_image: Option<String>,
    pub twitter_title: Option<String>,
    pub twitter_description: Option<String>,
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub codeinjection_head: Option<String>,
    pub codeinjection_foot: Option<String>,
    pub canonical_url: Option<String>,
    pub accent_color: Option<String>,
    #[serde(serialize_with = "date_format::serialize_opt")]
    pub created_at: Option<NaiveDateTime>,
    #[serde(serialize_with = "date_format::serialize_opt")]
    pub updated_at: Option<NaiveDateTime>,
    pub url: String,
}

impl GhostTag {
    pub fn from_model(t: Tag) -> Self {
        GhostTag {
            id: t.id,
            name: Some(t.name),
            slug: Some(t.slug.clone()),
            description: t.description,
            feature_image: t.feature_image.as_ref().map(|i| absolute_url(i)),
            visibility: t.visibility,
            og_image: t.og_image.as_ref().map(|i| absolute_url(i)),
            og_title: t.og_title,
            og_description: t.og_description,
            twitter_image: t.twitter_image.as_ref().map(|i| absolute_url(i)),
            twitter_title: t.twitter_title,
            twitter_description: t.twitter_description,
            meta_title: t.meta_title,
            meta_description: t.meta_description,
            codeinjection_head: t.codeinjection_head,
            codeinjection_foot: t.codeinjection_foot,
            canonical_url: t.canonical_url,
            accent_color: t.accent_color,
            created_at: t.created_at,
            updated_at: t.updated_at,
            url: absolute_url(&format!("/tag/{}", t.slug)),
        }
    }
}

#[derive(Serialize)]
pub struct GhostPost {
    pub id: String,
    pub uuid: String,
    pub title: Option<String>,
    pub slug: Option<String>,
    pub html: Option<String>,
    pub comment_id: Option<String>,
    pub feature_image: Option<String>,
    pub featured: bool,
    pub visibility: String,
    #[serde(with = "date_format")]
    pub created_at: NaiveDateTime,
    #[serde(serialize_with = "date_format::serialize_opt")]
    pub updated_at: Option<NaiveDateTime>,
    #[serde(serialize_with = "date_format::serialize_opt")]
    pub published_at: Option<NaiveDateTime>,
    pub custom_excerpt: Option<String>,
    pub codeinjection_head: Option<String>,
    pub codeinjection_foot: Option<String>,
    pub custom_template: Option<String>,
    pub canonical_url: Option<String>,
    pub url: String,
    pub excerpt: Option<String>,
    pub reading_time: usize,
    pub access: bool,
    pub comments: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authors: Option<Vec<GhostAuthor>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<GhostTag>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_author: Option<Option<GhostAuthor>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_tag: Option<Option<GhostTag>>,

    pub og_image: Option<String>,
    pub og_title: Option<String>,
    pub og_description: Option<String>,
    pub twitter_image: Option<String>,
    pub twitter_title: Option<String>,
    pub twitter_description: Option<String>,
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub email_subject: Option<String>,
    pub frontmatter: Option<String>,
    pub feature_image_alt: Option<String>,
    pub feature_image_caption: Option<String>,
}

impl GhostPost {
    pub fn from_raw(
        raw: crate::models::PostEntryRaw,
        include_authors: bool,
        include_tags: bool,
    ) -> Self {
        let is_public = raw.visibility == "public";
        let html = if is_public {
            raw.html.as_ref().map(|h| replace_ghost_url(h))
        } else {
            None
        };
        let feature_image = raw.feature_image.as_ref().map(|i| absolute_url(i));
        let image_count = raw
            .html
            .as_ref()
            .map(|h| h.matches("<img").count())
            .unwrap_or(0);
        let reading_time =
            calculate_reading_time(raw.plaintext.as_deref().unwrap_or(""), image_count);

        let excerpt = if is_public {
            raw.custom_excerpt.clone().or_else(|| {
                raw.plaintext.as_ref().map(|plain| {
                    if plain.chars().count() > 500 {
                        plain.chars().take(500).collect()
                    } else {
                        plain.clone()
                    }
                })
            })
        } else {
            raw.custom_excerpt.clone()
        };

        let slug_str = raw.slug.clone().unwrap_or_default();
        let url = absolute_url(&format!("/{}", slug_str));

        let all_authors: Vec<Author> = serde_json::from_value(raw.authors_json).unwrap_or_default();
        let all_tags: Vec<Tag> = raw
            .tags_json
            .map(|j| serde_json::from_value(j).unwrap_or_default())
            .unwrap_or_default();

        let ghost_authors: Vec<GhostAuthor> = all_authors
            .into_iter()
            .map(GhostAuthor::from_model)
            .collect();
        let ghost_tags: Vec<GhostTag> = all_tags.into_iter().map(GhostTag::from_model).collect();

        let primary_author = if include_authors {
            Some(ghost_authors.first().cloned())
        } else {
            None
        };
        let primary_tag = if include_tags {
            Some(ghost_tags.first().cloned())
        } else {
            None
        };

        GhostPost {
            id: raw.id,
            uuid: raw.uuid,
            title: raw.title,
            slug: raw.slug,
            html,
            comment_id: raw.comment_id,
            feature_image,
            featured: raw.featured != 0,
            visibility: raw.visibility,
            created_at: raw.created_at,
            updated_at: raw.updated_at,
            published_at: raw.published_at,
            custom_excerpt: raw.custom_excerpt,
            codeinjection_head: raw.codeinjection_head,
            codeinjection_foot: raw.codeinjection_foot,
            custom_template: raw.custom_template,
            canonical_url: raw.canonical_url,
            url,
            excerpt,
            reading_time,
            access: is_public,
            comments: false,
            og_image: raw.og_image.as_ref().map(|i| absolute_url(i)),
            og_title: raw.og_title,
            og_description: raw.og_description,
            twitter_image: raw.twitter_image.as_ref().map(|i| absolute_url(i)),
            twitter_title: raw.twitter_title,
            twitter_description: raw.twitter_description,
            meta_title: raw.meta_title,
            meta_description: raw.meta_description,
            email_subject: raw.email_subject,
            frontmatter: raw.frontmatter,
            feature_image_alt: raw.feature_image_alt,
            feature_image_caption: raw.feature_image_caption,
            authors: if include_authors {
                Some(ghost_authors)
            } else {
                None
            },
            tags: if include_tags { Some(ghost_tags) } else { None },
            primary_author,
            primary_tag,
        }
    }
}

#[derive(sqlx::FromRow)]
pub struct OfferRaw {
    pub id: String,
    pub name: String,
    #[allow(dead_code)]
    pub code: String,
    pub portal_title: Option<String>,
    pub portal_description: Option<String>,
    pub discount_type: String,
    pub discount_amount: i32,
    pub currency: Option<String>,
    pub r#interval: String,
    pub duration: String,
    pub duration_in_months: Option<i32>,
    pub tier_id: Option<String>,
    pub tier_name: Option<String>,
    pub active: i8,
}
