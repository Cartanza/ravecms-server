use crate::services::settings_cache;
use chrono::NaiveDateTime;
use handlebars::Handlebars;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPool;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Author {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub email: String,
    pub profile_image: Option<String>,
    pub cover_image: Option<String>,
    pub bio: Option<String>,
    pub website: Option<String>,
    pub location: Option<String>,
    pub facebook: Option<String>,
    pub twitter: Option<String>,
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub status: String,
    #[serde(default)]
    #[sqlx(default)]
    pub url: String,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct User {
    pub id: String,
    pub name: String,
    pub slug: String,
    #[serde(skip_serializing)]
    pub password: Option<String>,
    pub email: String,
    pub profile_image: Option<String>,
    pub cover_image: Option<String>,
    pub bio: Option<String>,
    pub website: Option<String>,
    pub location: Option<String>,
    pub facebook: Option<String>,
    pub twitter: Option<String>,
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub status: String,
    pub last_seen: Option<NaiveDateTime>,
    pub accessibility: Option<String>,
    pub tour: Option<String>,
    pub comment_notifications: Option<i8>,
    pub free_member_signup_notification: Option<i8>,
    pub paid_subscription_started_notification: Option<i8>,
    pub paid_subscription_canceled_notification: Option<i8>,
    pub mention_notifications: Option<i8>,
    pub recommendation_notifications: Option<i8>,
    pub milestone_notifications: Option<i8>,
    pub donation_notifications: Option<i8>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Serialize, Deserialize, Clone, Debug, sqlx::FromRow)]
pub struct Setting {
    pub id: String,
    pub group: String,
    pub key: String,
    pub value: Option<String>,
    pub r#type: String,
    pub flags: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Currency {
    pub id: String,
    pub name: Option<String>,
    pub symbol: Option<String>,
    pub iso_code: String,
}

#[derive(sqlx::FromRow, Clone)]
pub struct PostEntryRaw {
    pub id: String,
    pub uuid: String,
    pub title: Option<String>,
    pub slug: Option<String>,
    pub html: Option<String>,
    pub comment_id: Option<String>,
    pub feature_image: Option<String>,
    pub featured: i8,
    pub r#type: String,
    pub status: String,
    pub locale: Option<String>,
    pub visibility: String,
    pub email_recipient_filter: Option<String>,
    pub created_at: NaiveDateTime,
    pub created_by: String,
    pub updated_at: Option<NaiveDateTime>,
    pub updated_by: Option<String>,
    pub published_at: Option<NaiveDateTime>,
    pub published_by: Option<String>,
    pub custom_excerpt: Option<String>,
    pub codeinjection_head: Option<String>,
    pub codeinjection_foot: Option<String>,
    pub custom_template: Option<String>,
    pub canonical_url: Option<String>,
    pub newsletter_id: Option<String>,
    pub show_title_and_feature_image: i8,
    pub authors_json: serde_json::Value,
    pub tags_json: Option<serde_json::Value>,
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
    pub plaintext: Option<String>,
    pub lexical: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Post {
    pub id: String,
    pub uuid: String,
    pub title: Option<String>,
    pub slug: Option<String>,
    pub html: Option<String>,
    pub comment_id: Option<String>,
    pub feature_image: Option<String>,
    pub featured: i8,
    pub r#type: String,
    pub status: String,
    pub locale: Option<String>,
    pub visibility: String,
    pub email_recipient_filter: Option<String>,
    pub created_at: NaiveDateTime,
    pub created_by: String,
    pub updated_at: Option<NaiveDateTime>,
    pub updated_by: Option<String>,
    pub published_at: Option<NaiveDateTime>,
    pub published_by: Option<String>,
    pub custom_excerpt: Option<String>,
    pub codeinjection_head: Option<String>,
    pub codeinjection_foot: Option<String>,
    pub custom_template: Option<String>,
    pub canonical_url: Option<String>,
    pub newsletter_id: Option<String>,
    pub show_title_and_feature_image: i8,
    pub plaintext: Option<String>,
    pub lexical: Option<String>,
    pub feature_image_alt: Option<String>,
    pub feature_image_caption: Option<String>,
    #[sqlx(default)]
    pub author_name: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PostInput {
    pub title: Option<String>,
    pub slug: Option<String>,
    pub html: Option<String>,
    pub lexical: Option<String>,
    pub status: Option<String>,
    pub featured: Option<bool>,
    pub feature_image: Option<String>,
    pub feature_image_alt: Option<String>,
    pub feature_image_caption: Option<String>,
    pub custom_excerpt: Option<String>,
    pub visibility: Option<String>,
    pub published_at: Option<String>,
    pub tags: Option<Vec<String>>,
    pub authors: Option<Vec<String>>,
    pub newsletter_id: Option<String>,
    pub post_type: Option<String>,
    pub codeinjection_head: Option<String>,
    pub codeinjection_foot: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug, Default)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub feature_image: Option<String>,
    pub visibility: String,
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub og_image: Option<String>,
    pub og_title: Option<String>,
    pub og_description: Option<String>,
    pub twitter_image: Option<String>,
    pub twitter_title: Option<String>,
    pub twitter_description: Option<String>,
    pub codeinjection_head: Option<String>,
    pub codeinjection_foot: Option<String>,
    pub canonical_url: Option<String>,
    pub accent_color: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    #[serde(default)]
    #[sqlx(default)]
    pub url: String,
    #[serde(default)]
    #[sqlx(default)]
    pub count: Option<i64>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug, Default)]
pub struct Snippet {
    pub id: String,
    pub name: String,
    pub mobiledoc: Option<String>,
    pub lexical: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Serialize, Clone, Default)]
pub struct PostEntry {
    pub id: String,
    pub uuid: String,
    pub title: Option<String>,
    pub slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_id: Option<String>,
    pub feature_image: Option<String>,
    pub featured: bool,
    pub r#type: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    pub visibility: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_recipient_filter: Option<String>,
    pub created_at: NaiveDateTime,
    pub created_by: String,
    pub updated_at: Option<NaiveDateTime>,
    pub updated_by: Option<String>,
    pub published_at: Option<NaiveDateTime>,
    pub published_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_excerpt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codeinjection_head: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codeinjection_foot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newsletter_id: Option<String>,
    pub show_title_and_feature_image: bool,
    pub authors: Vec<Author>,
    pub tags: Vec<Tag>,
    pub primary_tag: Option<Tag>,
    pub excerpt: Option<String>,
    pub url: String,
    pub access: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lexical: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plaintext: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature_image_alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature_image_caption: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta_description: Option<String>,
}

impl PostEntry {
    pub fn from_raw(raw: PostEntryRaw, authors: Vec<Author>) -> Self {
        let excerpt = raw.custom_excerpt.clone().or_else(|| {
            raw.plaintext.as_ref().map(|plain| {
                let mut chars = plain.chars();
                let mut truncated: String = chars.by_ref().take(500).collect();
                if chars.next().is_some() {
                    truncated.push_str("...");
                }
                truncated
            })
        });

        let custom_excerpt = raw.custom_excerpt;

        let mut tags: Vec<Tag> = if let Some(json) = raw.tags_json {
            serde_json::from_value(json).unwrap_or_default()
        } else {
            Vec::new()
        };

        for tag in &mut tags {
            tag.url = format!("/tag/{}", tag.slug);
        }

        let primary_tag = tags.first().cloned();

        let url = format!("/{}", raw.slug.as_deref().unwrap_or(""));

        PostEntry {
            id: raw.id,
            uuid: raw.uuid,
            title: raw.title,
            slug: raw.slug,
            html: raw.html,
            comment_id: raw.comment_id,
            feature_image: raw.feature_image,
            featured: raw.featured != 0,
            r#type: raw.r#type,
            status: raw.status,
            locale: raw.locale,
            visibility: raw.visibility,
            email_recipient_filter: raw.email_recipient_filter,
            created_at: raw.created_at,
            created_by: raw.created_by,
            updated_at: raw.updated_at,
            updated_by: raw.updated_by,
            published_at: raw.published_at,
            published_by: raw.published_by,
            custom_excerpt,
            codeinjection_head: raw.codeinjection_head,
            codeinjection_foot: raw.codeinjection_foot,
            custom_template: raw.custom_template,
            canonical_url: raw.canonical_url,
            newsletter_id: raw.newsletter_id,
            show_title_and_feature_image: raw.show_title_and_feature_image != 0,
            authors: authors
                .into_iter()
                .map(|mut a| {
                    a.url = format!("/author/{}", a.slug);
                    a
                })
                .collect(),
            tags,
            primary_tag,
            excerpt,
            url,
            access: true, // Default to true, will be checked in routers
            lexical: raw.lexical,
            plaintext: raw.plaintext,
            feature_image_alt: raw.feature_image_alt,
            feature_image_caption: raw.feature_image_caption,
            meta_title: raw.meta_title,
            meta_description: raw.meta_description,
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: MySqlPool,
    pub hbs: Arc<tokio::sync::RwLock<Handlebars<'static>>>,
    /// Lazily initialized Handlebars registry for `admin/` templates (saves ~6-12 MB RSS per container until `/ghost` is visited)
    pub admin_hbs: Arc<tokio::sync::RwLock<Option<Handlebars<'static>>>>,
    pub is_dev: bool,
    pub settings: Arc<settings_cache::SettingsCache>,
    pub config: Arc<tokio::sync::RwLock<serde_json::Value>>,
    pub default_config: serde_json::Value,
    pub custom_settings: Arc<tokio::sync::RwLock<serde_json::Value>>,
    pub mailer: Arc<crate::services::mail_service::MailService>,
    pub image_storage: Arc<crate::services::image_storage::ImageStorage>,
    pub stats_service: Arc<crate::services::stats_service::StatsService>,
    pub member_events_service: Arc<crate::services::member_events_service::MemberEventsService>,
    pub brute_force_service: Arc<crate::services::brute_force_service::BruteForceService>,
    pub permission_service: Arc<crate::services::permission_service::PermissionService>,
    pub content_access_service: Arc<crate::services::content_access_service::ContentAccessService>,
    /// WASM plugin system — holds all loaded plugin engines and components.
    pub plugin_manager: Arc<crate::plugins::PluginManager>,
    /// Loaded locales for the active theme
    pub locales: Arc<tokio::sync::RwLock<std::collections::HashMap<String, serde_json::Value>>>,
    /// Flag indicating whether plugins and scheduler have finished loading
    pub ready: Arc<AtomicBool>,
    pub fulfillment: crate::services::fulfillment::FulfillmentRegistry,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewData {
    pub title: Option<String>,
    pub accent_color: Option<String>,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub logo: Option<String>,
    pub cover_image: Option<String>,
    pub announcement_content: Option<String>,
    pub announcement_background: Option<String>,
    pub announcement_visibility: Option<String>,
    pub custom: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EventReminder {
    pub email: String,
    pub first_name: String,
    pub title: String,
    pub starts_at: String,
    #[serde(rename = "siteUrl")]
    pub site_url: String,
    pub slug: String,
    pub token: String,
}

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct ProductImage {
    pub src: String,
    pub alt: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct OptionValue {
    pub value: String,
}

#[derive(Serialize, Clone)]
pub struct ProductVariant {
    pub id: String,
    pub price: i32,
    pub inventory_quantity: i32,
    pub inventory_policy: Option<String>,
    pub sku: Option<String>,
    pub image_src: Option<String>,
    pub optiononevalue: Option<OptionValue>,
    pub optiontwovalue: Option<OptionValue>,
    pub optionthreevalue: Option<OptionValue>,
    pub starts_at: Option<NaiveDateTime>,
    pub ends_at: Option<NaiveDateTime>,
    pub location: Option<String>,
}

#[derive(Serialize, Clone, Default)]
pub struct CartanzaProduct {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub description: Option<String>,
    pub images: Vec<ProductImage>,
    pub variants: Vec<ProductVariant>,
    pub event: bool,
    pub url: String,
    pub seotitle: Option<String>,
    pub seodescription: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, Clone)]
pub struct CartanzaCollection {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub published_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
    pub image_alt: Option<String>,
    pub image_height: Option<i32>,
    pub image_src: String,
    pub image_width: Option<i32>,
}

#[derive(Serialize, Clone)]
pub struct CartanzaCollectionWithProducts {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub image_alt: Option<String>,
    pub image_src: Option<String>,
    pub image_height: Option<i32>,
    pub image_width: Option<i32>,
    pub created_at: NaiveDateTime,
    pub published_at: Option<NaiveDateTime>,
    pub products: Vec<CartanzaProduct>,
}

#[derive(Serialize, sqlx::FromRow, Clone, Debug, Deserialize)]
pub struct Member {
    pub id: String,
    pub uuid: String,
    pub email: String,
    pub name: Option<String>,
    pub status: String,
    pub created_at: NaiveDateTime,
    #[serde(default)]
    #[sqlx(skip)]
    pub subscriptions: Option<Vec<Subscription>>,
}

#[derive(Serialize, sqlx::FromRow, Clone, Debug)]
pub struct Newsletter {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub status: String,
    pub sender_name: Option<String>,
    pub sender_email: Option<String>,
    pub sender_reply_to: String,
    pub subscribe_on_signup: i8,
}

#[derive(Serialize, Clone, Debug)]
pub struct NewsletterWithChecked {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub status: String,
    pub checked: bool,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Tier {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub active: i8,
    pub welcome_page_url: Option<String>,
    pub visibility: String,
    pub trial_days: u32,
    pub description: Option<String>,
    pub r#type: String,
    pub currency: Option<String>,
    pub monthly_price: Option<u32>,
    pub yearly_price: Option<u32>,
    pub created_at: NaiveDateTime,
    pub updated_at: Option<NaiveDateTime>,
    pub monthly_price_id: Option<String>,
    pub yearly_price_id: Option<String>,
    #[sqlx(default)]
    pub expiry_at: Option<NaiveDateTime>,
    #[sqlx(skip)]
    pub benefits: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct StripePrice {
    pub id: String,
    pub stripe_price_id: String,
    pub stripe_product_id: String,
    pub active: i8,
    pub nickname: Option<String>,
    pub amount: i32,
    pub currency: String,
    pub r#type: String,
    pub r#interval: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct StripeProduct {
    pub id: String,
    pub product_id: String,
    pub stripe_product_id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Subscription {
    pub id: String,
    pub status: String,
    pub start_date: NaiveDateTime,
    pub trial_start_at: Option<NaiveDateTime>,
    pub trial_end_at: Option<NaiveDateTime>,
    pub current_period_end: Option<NaiveDateTime>,
    pub cancellation_reason: Option<String>,
    pub cancel_at_period_end: bool,
    pub default_payment_card_last4: Option<String>,
    pub tier: Tier,
    pub plan: StripePrice,
}

#[allow(dead_code)]
#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct OrderItem {
    pub id: String,
    pub orders_id: String,
    pub products_id: String,
    pub variants_id: Option<String>,
    pub quantity: i32,
    pub final_price: Option<i32>,
    pub unit_price: Option<i32>,
    pub original_price: Option<i32>,
    pub fullfillment: Option<String>,
    pub product: Option<serde_json::Value>,
    pub variant: Option<serde_json::Value>,
    pub digital: i8,
    pub downloads: i32,
    #[sqlx(default)]
    pub pod_line_item_status: Option<String>,
    #[sqlx(default)]
    pub pod_tracking_number: Option<String>,
    #[sqlx(default)]
    pub pod_tracking_carrier: Option<String>,
    #[sqlx(default)]
    pub pod_external_variant_id: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct OrderTaxLine {
    pub id: String,
    pub title: String,
    pub rate: f64,
    pub price: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct OrderShippingMethod {
    pub title: String,
    pub price: i32,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct OrderDiscount {
    pub id: String,
    pub orders_id: String,
    pub variants_id: Option<String>,
    pub target_selection: String,
    pub r#type: String,
    pub target_type: Option<String>,
    pub value_type: String,
    pub title: String,
    pub value: i32,
    pub total_allocated_amount: i32,
    pub combinable: i8,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaCart {
    pub id: String,
    pub token: String,
    pub currencies_id: String,
    pub note: Option<String>,
    pub created_at: NaiveDateTime,
}

#[allow(dead_code)]
#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaCartItem {
    pub id: String,
    pub carts_id: String,
    pub products_id: String,
    pub variants_id: String,
    pub quantity: i32,
    pub final_price: Option<i32>,
    pub unit_price: Option<i32>,
    pub original_price: Option<i32>,
    pub fullfillment: Option<String>,
    pub product: Option<serde_json::Value>,
    pub variant: Option<serde_json::Value>,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Clone, Debug)]
pub struct CartWrapper {
    pub id: String,
    pub token: String,
    pub currencies_id: String,
    pub currency: Option<serde_json::Value>,
    pub items: Vec<serde_json::Value>, // Mixed cart/order items
    pub total_price: i32,
    pub note: Option<String>,
    pub is_order: bool,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaOrder {
    pub id: String,
    pub customers_id: String,
    pub currencies_id: String,
    #[sqlx(default)]
    pub currency_iso_code: Option<String>,
    pub cancelled: i8,
    pub requires_shipping: i8,
    pub financial_status: Option<String>,
    pub fulfillment_status: Option<String>,
    pub total_price: Option<i32>,
    pub tax_price: Option<i32>,
    pub subtotal_price: Option<i32>,
    pub shipping_price: Option<i32>,
    pub total_refunded_amount: Option<i32>,
    pub total_weight: Option<i32>,
    pub order_discount: Option<i32>,
    pub total_discount: Option<i32>,
    pub original_total_price: Option<i32>,
    pub shipping_methods: Option<serde_json::Value>,
    pub charges: Option<serde_json::Value>,
    pub note: Option<String>,
    pub stripe_client_secret: Option<String>,
    pub token: String,
    pub stripe_payment_intent: Option<String>,
    pub cancel_reason: Option<String>,
    pub cancelled_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub rsvp_status: Option<String>,
    #[sqlx(default)]
    pub pod_provider: Option<String>,
    #[sqlx(default)]
    pub pod_external_order_id: Option<String>,
    #[sqlx(default)]
    pub pod_status: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct FullOrder {
    pub id: String,
    pub created_at: NaiveDateTime,
    pub currency: serde_json::Value,
    pub total_price: i32,
    pub subtotal_price: i32,
    pub shipping_price: i32,
    pub financial_status: String,
    pub fulfillment_status: String,
    pub requires_shipping: bool,
    pub cancelled: bool,
    pub cancelled_at: Option<NaiveDateTime>,
    pub cancel_reason: Option<String>,
    pub items: Vec<serde_json::Value>, // Complex item objects
    pub tax_lines: Vec<OrderTaxLine>,
    pub shipping_methods: Vec<OrderShippingMethod>,
    pub discount_applications: Vec<OrderDiscount>,
    pub billing_address: Option<CartanzaAddressWithBool>,
    pub shipping_address: Option<CartanzaAddressWithBool>,
    pub stripe_client_secret: Option<String>,
    pub stripe_payment_intent: Option<String>,
    pub total_weight: i32,
    pub total_discount: i32,
    pub pod_provider: Option<String>,
    pub pod_external_order_id: Option<String>,
    pub pod_status: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, Clone, Debug)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub code: String,
}

#[allow(dead_code)]
#[derive(Serialize, Clone, Debug)]
pub struct CountryWithRegions {
    pub name: String,
    pub regions: Vec<Region>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaOrderAddress {
    pub id: String,
    pub orders_id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub company: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub zip: Option<String>,
    pub phone: Option<String>,
    pub r#type: String,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaAddress {
    pub id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub company: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub zip: Option<String>,
    pub country: Option<String>,
    pub phone: Option<String>,
    pub r#default: i8, // MySQL TINYINT(1)
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaCountry {
    pub id: String,
    pub name: String,
    pub code: String,
    pub position: i32,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaCurrency {
    pub id: String,
    pub name: String,
    pub symbol: Option<String>,
    pub iso_code: String,
    pub active: i8, // tinyint(1)
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaDiscount {
    pub id: String,
    pub code: String,
    pub amount: i32,
    pub r#type: String,
    pub starts_at: NaiveDateTime,
    pub ends_at: Option<NaiveDateTime>,
    pub limit_value: Option<i32>,
    pub uses: i32,
    pub min_type: Option<String>,
    pub min_value: Option<i32>,
    pub applies_to: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CartanzaAddressWithBool {
    pub id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub company: Option<String>,
    pub address1: Option<String>,
    pub address2: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub zip: Option<String>,
    pub country: Option<String>,
    pub phone: Option<String>,
    #[serde(default)]
    pub default: bool,
}

#[allow(dead_code)]
#[derive(Serialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaCustomer {
    pub id: String,
    pub member_id: Option<String>,
    pub email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    pub accepts_marketing: i8, // tinyint(1)
    pub tax_exempt: i8,        // tinyint(1)
    pub status: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Serialize, Clone, Debug)]
pub struct CartanzaCustomerWithData {
    pub id: String,
    pub member_id: Option<String>,
    pub email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    pub accepts_marketing: bool,
    pub tax_exempt: bool,
    pub status: Option<String>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub orders: Vec<CartanzaOrder>,
    pub addresses: Vec<CartanzaAddressWithBool>,
    pub affiliate: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct MemberWithData {
    pub id: String,
    pub uuid: String,
    pub email: String,
    pub name: Option<String>,
    pub status: String,
    pub created_at: NaiveDateTime,
    pub subscriptions: Vec<Subscription>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaAffiliate {
    pub id: String,
    pub member_id: Option<String>,
    pub affiliate_code: Option<String>,
    pub payment_method: Option<String>,
    pub payment_details: Option<String>,
    pub social_media_links: Option<String>,
    pub commission_rate: Option<i32>,
    pub status: Option<String>,
    pub terms_agreed: Option<i8>, // tinyint(1)
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub discounts_id: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaAffiliatePayout {
    pub id: String,
    pub affiliates_id: String,
    pub amount: Option<i32>,
    pub status: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub payment_method: Option<String>,
    pub notes: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaAffiliateClick {
    pub id: String,
    pub affiliates_id: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub referrer_url: Option<String>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaAffiliateConversion {
    pub id: String,
    pub affiliates_id: String,
    pub orders_id: Option<String>,
    pub member_id: Option<String>,
    pub commission_amount: Option<i32>,
    pub status: Option<String>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Serialize, Clone, Debug)]
pub struct AffiliateWithPayouts {
    #[serde(flatten)]
    pub affiliate: CartanzaAffiliate,
    pub payouts: Vec<CartanzaAffiliatePayout>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaForm {
    pub id: String,
    pub name: Option<String>,
    pub code: Option<String>,
    pub design: Option<serde_json::Value>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub status: Option<String>,
    pub r#type: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct CartanzaFormEntry {
    pub id: String,
    pub forms_id: String,
    pub member_id: Option<String>,
    pub email: Option<String>,
    pub content: serde_json::Value,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, sqlx::FromRow, Clone, Debug)]
pub struct ApiKey {
    pub id: String,
    pub r#type: String,
    pub secret: String,
    pub role_id: Option<String>,
    pub last_seen_at: Option<NaiveDateTime>,
    pub last_seen_version: Option<String>,
    pub created_at: NaiveDateTime,
    pub created_by: String,
    pub updated_at: Option<NaiveDateTime>,
    pub updated_by: Option<String>,
    pub integration_id: Option<String>,
    pub user_id: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Webhook {
    pub id: String,
    pub event: String,
    pub target_url: String,
    pub name: Option<String>,
    pub secret: Option<String>,
    pub api_version: String,
    pub integration_id: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Integration {
    pub id: String,
    pub r#type: String,
    pub name: String,
    pub slug: String,
    pub icon_image: Option<String>,
    pub description: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Offer {
    pub id: String,
    pub active: bool,
    pub name: String,
    pub code: String,
    pub product_id: String,
    pub stripe_coupon_id: Option<String>,
    pub interval: String,
    pub currency: Option<String>,
    pub discount_type: String,
    pub discount_amount: i32,
    pub duration: String,
    pub duration_in_months: Option<i32>,
    pub portal_title: Option<String>,
    pub portal_description: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}
#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Invite {
    pub id: String,
    pub role_id: String,
    pub status: String,
    pub token: String,
    pub email: String,
    pub expires: i64,
    pub created_at: NaiveDateTime,
    pub created_by: String,
    pub updated_at: Option<NaiveDateTime>,
    pub updated_by: Option<String>,
    #[sqlx(default)]
    pub role_name: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Milestone {
    pub id: String,
    pub milestone_type: String,
    pub value: i64,
    pub currency: Option<String>,
    pub created_at: NaiveDateTime,
    pub email_sent_at: Option<NaiveDateTime>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: NaiveDateTime,
    pub created_by: String,
    pub updated_at: Option<NaiveDateTime>,
    pub updated_by: Option<String>,
}

pub fn generate_object_id() -> String {
    let now = chrono::Utc::now().timestamp() as u32;
    let mut bytes = [0u8; 12];
    bytes[0..4].copy_from_slice(&now.to_be_bytes());

    let mut rng = rand::thread_rng();
    rng.fill(&mut bytes[4..]);

    data_encoding::HEXLOWER.encode(&bytes)
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct Action {
    pub id: String,
    pub resource_id: String,
    pub resource_type: String,
    pub actor_id: String,
    pub actor_type: String,
    pub event: String,
    pub context: Option<serde_json::Value>,
    pub created_at: Option<chrono::NaiveDateTime>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ResourceType {
    Post,
    User,
    Tag,
    Label,
    Settings,
    Product,
    Offer,
    Integration,
    ApiKey,
    Webhook,
}

impl ResourceType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResourceType::Post => "post",
            ResourceType::User => "user",
            ResourceType::Tag => "tag",
            ResourceType::Label => "label",
            ResourceType::Settings => "settings",
            ResourceType::Product => "product",
            ResourceType::Offer => "offer",
            ResourceType::Integration => "integration",
            ResourceType::ApiKey => "api_key",
            ResourceType::Webhook => "webhook",
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ActorType {
    User,
    Member,
    ApiKey,
    System,
    Integration,
}

impl ActorType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ActorType::User => "User",
            ActorType::Member => "Member",
            ActorType::ApiKey => "Api Key",
            ActorType::System => "System",
            ActorType::Integration => "Integration",
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ActionEvent {
    Added,
    Edited,
    Deleted,
    Subscribed,
    Unsubscribed,
    ImportStarted,
    ImportFinished,
    ExportStarted,
    ExportFinished,
    BulkEdit,
}
impl ActionEvent {
    pub fn as_str(&self) -> &'static str {
        match self {
            ActionEvent::Added => "added",
            ActionEvent::Edited => "edited",
            ActionEvent::Deleted => "deleted",
            ActionEvent::Subscribed => "subscribed",
            ActionEvent::Unsubscribed => "unsubscribed",
            ActionEvent::ImportStarted => "import_started",
            ActionEvent::ImportFinished => "import_finished",
            ActionEvent::ExportStarted => "export_started",
            ActionEvent::ExportFinished => "export_finished",
            ActionEvent::BulkEdit => "bulk_edit",
        }
    }
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct PostRevision {
    pub id: String,
    pub post_id: String,
    pub lexical: Option<String>,
    pub created_at_ts: i64,
    pub created_at: chrono::NaiveDateTime,
    pub author_id: Option<String>,
    pub title: Option<String>,
    pub post_status: Option<String>,
    pub reason: Option<String>,
    pub feature_image: Option<String>,
    pub feature_image_alt: Option<String>,
    pub feature_image_caption: Option<String>,
    pub custom_excerpt: Option<String>,
}


#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberCreatedEvent {
    pub id: String,
    pub created_at: NaiveDateTime,
    pub member_id: String,
    pub attribution_id: Option<String>,
    pub attribution_type: Option<String>,
    pub attribution_url: Option<String>,
    pub referrer_source: Option<String>,
    pub referrer_medium: Option<String>,
    pub referrer_url: Option<String>,
    pub source: String,
    pub batch_id: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberCancelEvent {
    pub id: String,
    pub member_id: String,
    pub from_plan: String,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberPaymentEvent {
    pub id: String,
    pub member_id: String,
    pub amount: i32,
    pub currency: String,
    pub source: String,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberLoginEvent {
    pub id: String,
    pub member_id: String,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberEmailChangeEvent {
    pub id: String,
    pub member_id: String,
    pub to_email: String,
    pub from_email: String,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberStatusEvent {
    pub id: String,
    pub member_id: String,
    pub from_status: Option<String>,
    pub to_status: Option<String>,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberProductEvent {
    pub id: String,
    pub member_id: String,
    pub product_id: String,
    pub action: Option<String>,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberPaidSubscriptionEvent {
    pub id: String,
    pub r#type: Option<String>,
    pub member_id: String,
    pub subscription_id: Option<String>,
    pub from_plan: Option<String>,
    pub to_plan: Option<String>,
    pub currency: String,
    pub source: String,
    pub mrr_delta: i32,
    pub created_at: NaiveDateTime,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberSubscriptionCreatedEvent {
    pub id: String,
    pub created_at: NaiveDateTime,
    pub member_id: String,
    pub subscription_id: String,
    pub attribution_id: Option<String>,
    pub attribution_type: Option<String>,
    pub attribution_url: Option<String>,
    pub referrer_source: Option<String>,
    pub referrer_medium: Option<String>,
    pub referrer_url: Option<String>,
    pub batch_id: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberSubscribeEvent {
    pub id: String,
    pub member_id: String,
    pub subscribed: i8,
    pub created_at: NaiveDateTime,
    pub source: Option<String>,
    pub newsletter_id: Option<String>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, Clone, Debug)]
pub struct MemberClickEvent {
    pub id: String,
    pub member_id: String,
    pub redirect_id: String,
    pub created_at: NaiveDateTime,
}