//! API module for Ghost-compatible REST endpoints.
//! 
//! This module provides both Admin API and Content API endpoints
//! that mimic Ghost CMS's REST API structure.
//!
//! # Structure
//! - `admin/` - Protected admin endpoints (requires authentication)
//! - `content/` - Public content API endpoints (requires API key)
//! - `common.rs` - Shared utilities (params parsing, URL helpers, date formatting)
//! - `middleware.rs` - Content API authentication middleware
//! - `api_models.rs` - Response data structures

pub mod api_models;
pub mod common;
pub mod content;
pub mod middleware;
pub mod admin;
pub mod plugins;
