pub mod and;
pub mod asset;
pub mod block_content;
pub mod body_class;
pub mod comment_count;
pub mod comments;
pub mod concat;
pub mod content;
pub mod date;
pub mod encode;
pub mod eq;
pub mod excerpt;
pub mod foreach;
pub mod format_price;
pub mod get;
pub mod ghost_foot;
pub mod ghost_head;
pub mod gt;
pub mod img_url;
pub mod includes;
pub mod is;
pub mod length;
pub mod limit;
pub mod link;
pub mod link_class;
pub mod lt;
pub mod match_;
pub mod meta_title;
pub mod navigation;
pub mod ne;
pub mod not;
pub mod or;
pub mod page_url;
pub mod pagination;
pub mod post_class;
pub mod product_types;
pub mod reading_time;
pub mod setting;
pub mod to_json;
pub mod product_image_url;
pub mod starts_with;
pub mod t;
pub mod url;
pub mod truncate;

pub use and::and_helper;
pub use asset::asset_helper;
pub use block_content::{block_helper, content_for_helper};
pub use body_class::body_class_helper;
pub use comment_count::comment_count_helper;
pub use comments::comments_helper;
pub use concat::concat_helper;
pub use content::content_helper;
pub use date::date_helper;
pub use eq::eq_helper;
pub use excerpt::excerpt_helper;
pub use foreach::foreach_helper;
pub use format_price::format_price_helper;
pub use get::get_helper;
pub use ghost_foot::ghost_foot_helper;
pub use ghost_head::ghost_head_helper;
pub use gt::gt_helper;
pub use img_url::img_url_helper;
pub use includes::includes_helper;
pub use is::is_helper;
pub use length::length_helper;
pub use link::link_helper;
pub use link_class::link_class_helper;
pub use lt::lt_helper;
pub use match_::match_helper;
pub use meta_title::meta_title_helper;
pub use navigation::{admin_navigation_helper, navigation_helper};
pub use ne::ne_helper;
pub use not::not_helper;
pub use or::or_helper;
pub use page_url::page_url_helper;
pub use pagination::pagination_helper;
pub use post_class::post_class_helper;
pub use product_image_url::product_image_url_helper;
pub use product_types::{product_types_by_id_helper, product_vendors_by_id_helper};
pub use reading_time::reading_time_helper;
pub use setting::setting_helper;
pub use starts_with::starts_with_helper;
pub use t::t_helper;
pub use to_json::to_json_helper;
pub use url::url_helper;
pub use truncate::truncate_helper;

static SITE_URL_CACHE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string())
});

static IS_DEV_CACHE: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    std::env::var("APP_ENV").unwrap_or_else(|_| "development".to_string()) == "development"
});

pub fn get_site_url() -> String {
    SITE_URL_CACHE.clone()
}

pub fn is_dev() -> bool {
    *IS_DEV_CACHE
}
