//! Routes module - HTTP request handlers.
//! 
//! This module contains all HTTP route handlers for the application.
//! organization:
//! - frontend/: Public-facing and member route handlers
//! - admin/: Ghost admin panel page handlers

pub mod admin;
pub mod fulfillment_webhooks;
pub mod frontend;

// Re-export common frontend routes for backward compatibility with main.rs
pub use frontend::*;
