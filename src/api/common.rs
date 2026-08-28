//! Common utilities for Ghost API endpoints.
//!
//! Provides shared functionality including:
//! - GhostParams: Query parameter parsing (limit, page, order, include, filter)
//! - build_ghost_response: Standardized paginated response formatting
//! - absolute_url / replace_ghost_url: URL manipulation helpers
//! - date_format: ISO 8601 datetime serialization for Ghost compatibility

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Query parameters matching Ghost Admin/Content API specification.
/// Parsed from URL query string for list endpoints.
#[derive(Deserialize, Debug)]
#[allow(dead_code)]
pub struct GhostParams {
    pub limit: Option<String>,
    pub page: Option<u32>,
    pub order: Option<String>,
    pub include: Option<String>,
    pub fields: Option<String>,
    pub filter: Option<String>,
}

impl GhostParams {
    pub fn get_limit(&self) -> u32 {
        self.limit
            .as_ref()
            .and_then(|l| {
                if l == "all" {
                    Some(10000)
                } else {
                    l.parse::<u32>().ok()
                }
            })
            .unwrap_or(15)
    }

    pub fn get_page(&self) -> u32 {
        self.page.unwrap_or(1)
    }

    pub fn get_offset(&self) -> u32 {
        (self.get_page() - 1) * self.get_limit()
    }

    pub fn includes(&self, field: &str) -> bool {
        self.include
            .as_ref()
            .map(|i| i.split(',').any(|s| s.trim() == field))
            .unwrap_or(false)
    }
}

pub fn filter_vec<T: Serialize>(data: Vec<T>, fields: &Option<String>) -> Vec<Value> {
    if let Some(ref fields_str) = fields {
        let field_list: Vec<&str> = fields_str.split(',').map(|s| s.trim()).collect();
        data.into_iter()
            .map(|item| {
                let mut val = json!(item);
                if let Value::Object(ref mut map) = val {
                    let mut new_map = serde_json::Map::new();
                    for field in &field_list {
                        if let Some(v) = map.remove(*field) {
                            new_map.insert(field.to_string(), v);
                        }
                    }
                    Value::Object(new_map)
                } else {
                    val
                }
            })
            .collect()
    } else {
        data.into_iter().map(|item| json!(item)).collect()
    }
}

/// Builds a standardized Ghost API paginated response.
///
/// Format: `{ key: [...data], meta: { pagination: {...} } }`
pub fn build_ghost_response<T: Serialize>(
    key: &str,
    data: Vec<T>,
    total: u32,
    params: &GhostParams,
) -> Value {
    let limit = params.get_limit();
    let page = params.get_page();
    let pages = (total as f64 / limit as f64).ceil() as u32;

    let next = if page < pages { Some(page + 1) } else { None };
    let prev = if page > 1 { Some(page - 1) } else { None };

    let filtered_data = filter_vec(data, &params.fields);

    json!({
        key: filtered_data,
        "meta": {
            "pagination": {
                "page": page,
                "limit": limit,
                "pages": if pages == 0 { 1 } else { pages },
                "total": total,
                "next": next,
                "prev": prev
            }
        }
    })
}

pub fn absolute_url(path: &str) -> String {
    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url = ghost_url.trim_end_matches('/');

    let path = path.replace("__GHOST_URL__", "");
    if let Some(pos) = path.find("/content/images/") {
        return format!("{}{}", ghost_url, &path[pos..]);
    }
    if path.starts_with("http://") || path.starts_with("https://") {
        return path;
    }

    format!("{}/{}", ghost_url, path.trim_start_matches('/'))
}

pub fn replace_ghost_url(html: &str) -> String {
    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    html.replace("__GHOST_URL__", ghost_url.trim_end_matches('/'))
}

pub mod date_format {
    use chrono::NaiveDateTime;
    use serde::{self, Serializer};

    pub fn serialize<S>(date: &NaiveDateTime, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let s = format!("{}.000Z", date.format("%Y-%m-%dT%H:%M:%S"));
        serializer.serialize_str(&s)
    }

    pub fn serialize_opt<S>(date: &Option<NaiveDateTime>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match date {
            Some(d) => serialize(d, serializer),
            None => serializer.serialize_none(),
        }
    }
}
