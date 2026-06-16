//! Services module - Business logic and external integrations.
//! 
//! This module provides reusable services for various application functions:
//! - Authentication: JWT, magic links, integrity tokens
//! - Storage: Image storage, database operations
//! - External APIs: Stripe sync, email delivery
//! - Background jobs: Scheduler, milestone checks
//! - Caching: Settings cache

pub mod affiliate_service;
pub mod affiliate_tracking_service;
pub mod admin_order_service;
pub mod admin_product_service;
pub mod collection_service;
pub mod customer_service;
pub mod discount_service;
pub mod form_service;
pub mod action_helpers;
pub mod action_service;
pub mod auth_service;
pub mod db_service;
pub mod image_storage;
pub mod jwt_service;
pub mod magic_link_service;
pub mod mail_service;
pub mod milestone_service;
pub mod post_service;
pub mod scheduler;
pub mod settings_cache;
pub mod staff_notifications;
pub mod tag_service;
pub mod stripe_sync;
pub mod themes;
pub mod lexical_renderer;
pub mod html_to_lexical;
pub mod stats_service;
pub mod member_events_service;
pub mod brute_force_service;
pub mod permission_service;
pub mod content_access_service;
pub mod checkout_order_service;
pub mod checkout_stripe_service;
pub mod checkout_tax_service;
pub mod checkout_discount_service;
pub mod checkout_shipping_service;
pub mod newsletter_service;
pub mod member_service;
pub mod stripe_api;
pub mod fulfillment;
