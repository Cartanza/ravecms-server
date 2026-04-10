//! Content API endpoints module.
//! 
//! Public read-only endpoints for fetching site content.
//! Requires Content API key authentication.
//! 
//! # Endpoints
//! - Posts (`posts.rs`) - Blog posts
//! - Pages (`pages.rs`) - Static pages  
//! - Tags (`tags.rs`) - Tag taxonomy
//! - Authors (`authors.rs`) - Author profiles
//! - Collections (`collections.rs`) - Content collections
//! - Products/Tiers (`products.rs`, `tiers.rs`) - Subscription tiers
//! - Settings (`settings.rs`) - Site configuration
//! - Newsletters (`newsletters.rs`) - Email newsletters
//! - Offers (`offers.rs`) - Subscription offers

pub mod authors;
pub mod collections;
pub mod newsletters;
pub mod offers;
pub mod pages;
pub mod posts;
pub mod products;
pub mod recommendations;
pub mod settings;
pub mod tags;
pub mod tiers;

pub use authors::*;
pub use collections::*;
pub use newsletters::*;
pub use offers::*;
pub use pages::*;
pub use posts::*;
pub use products::*;
pub use recommendations::*;
pub use settings::*;
pub use tags::*;
pub use tiers::*;
