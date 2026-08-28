//! Frontend routes module - Public-facing HTTP request handlers.
//! 
//! This module contains all public HTTP route handlers for the application.
//! Routes are organized by feature area:
//! - Public pages: post, posts, collection, collections, taxonomy
//! - Member/Auth: member, members, send_magic_link, account
//! - E-commerce: cart, checkout, product, product_tags
//! - Email: email, rsvp
//! - Utilities: sitemap, rss, robot, preview
//! - API: ghost_api, stripe_webhook, integrity_token
//! - Forms: forms, affiliate

pub mod account;
pub mod cart;
pub mod checkout;
pub mod collection;
pub mod collections;
pub mod integrity_token;
pub mod member;
pub mod members;
pub mod post;
pub mod posts;
pub mod index;
pub mod product;
pub mod products;
pub mod product_tags;
pub mod send_magic_link;
pub mod stripe_webhook;
pub mod ghost_api;


pub use account::{account, address_detail, create_address, edit_member, new_address, order_detail, save_address};
pub use cart::{add_to_cart, get_cart_json, update_cart, view_cart};
pub use checkout::routes::{
    checkout_clear, checkout_post, checkout_redirect, checkout_view, download, order_view,
};
pub use collection::collection;
pub use collections::collections;
pub use integrity_token::create_integrity_token;
pub use member::{load_member, member_session_handler, CurrentMember};
pub use members::{announcement_handler, member_api_handler, create_stripe_checkout_session, get_identity_token, update_subscription, update_email, delete_session};
pub use post::post;
pub use posts::posts;
pub use index::index;
pub use product::product;
pub use products::{products, products_page};
pub use product_tags::products_by_tag;
pub use send_magic_link::send_magic_link;
pub use stripe_webhook::stripe_webhook;

pub mod affiliate;
pub mod affiliate_api;
pub mod email;
pub mod forms;
pub mod password;
pub mod preview;
pub mod affiliate_tracking;
pub mod rsvp;
pub use affiliate_tracking::affiliate_tracking_middleware;
pub use affiliate::{affiliate, edit_affiliate};
pub use email::get_email;
pub use forms::{add_form_entry, get_form};
pub use password::{get_password, post_password};
pub use preview::get_preview;
pub use rsvp::get_rsvp;

pub mod taxonomy;
pub use taxonomy::{
    get_author, get_author_edit, get_author_page, get_tag, get_tag_edit, get_tag_page,
};

pub mod rss;
pub use rss::{author_rss, main_rss, tag_rss};

pub mod error;
pub use error::{render_error, render_error_with_locale};

pub mod sitemap;
pub use sitemap::{sitemap_index, sitemap_resource};

pub mod robot;
pub use robot::{robots_txt, favicon_ico};
