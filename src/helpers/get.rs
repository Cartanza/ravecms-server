//! Handlebars helper for dynamic post retrieval.
//! Supports fetching posts with optional limit parameter.
//!
//! Usage: `{{#get "posts" limit="3" as |posts|}}...{{/get}}`

use crate::services::post_service::{OrderBy, PostService};
use crate::services::tag_service::TagService;
use handlebars::{BlockContext, Context, Helper, HelperResult, Output, RenderContext, Renderable};
use sqlx::mysql::MySqlPool;

fn fetch_posts(pool: &MySqlPool, limit: u32, order: Option<OrderBy>, filter: Option<&str>) -> Result<serde_json::Value, sqlx::Error> {
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            let service = PostService::new(pool.clone());
            let posts = service.get_posts(limit, 0, order, filter).await?;
            Ok(serde_json::json!(posts))
        })
    })
}

fn fetch_tags(pool: &MySqlPool, limit: u32, order: Option<&str>) -> Result<serde_json::Value, sqlx::Error> {
    tokio::task::block_in_place(|| {
        tokio::runtime::Handle::current().block_on(async {
            let service = TagService::new(pool.clone());
            let tags = service.get_tags(limit, order).await?;
            Ok(serde_json::json!(tags))
        })
    })
}

pub fn get_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let resource = h.param(0).and_then(|v| v.value().as_str()).unwrap_or("");

    let limit_str = h
        .hash_get("limit")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim());

    let limit = if limit_str == Some("all") {
        u32::MAX
    } else {
        limit_str
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(10)
    };

    let order_str = h
        .hash_get("order")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim());

    let order = order_str.and_then(|s| {
        let parts: Vec<&str> = s.split_whitespace().collect();
        if parts.len() >= 2 {
            Some(OrderBy {
                name: parts[0].to_string(),
                direction: parts[1].to_string(),
            })
        } else if parts.len() == 1 {
            Some(OrderBy {
                name: parts[0].to_string(),
                direction: "desc".to_string(),
            })
        } else {
            None
        }
    });

    let filter_raw = h
        .hash_get("filter")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim());

    let filter_rendered: Option<String> = if let Some(f) = filter_raw {
        if f.contains("{{") {
            match r.render_template(f, ctx.data()) {
                Ok(rendered) => Some(rendered),
                Err(_) => Some(f.to_string()),
            }
        } else {
            Some(f.to_string())
        }
    } else {
        None
    };

    let filter_string = filter_rendered.map(|f| {
        if !f.contains("status:") {
            if f.is_empty() {
                "status:published".to_string()
            } else {
                format!("{},status:published", f)
            }
        } else {
            f
        }
    }).unwrap_or_else(|| "status:published".to_string());

    let filter = Some(filter_string.as_str());

    // println!("[INFO] get_helper: resource={}, limit={}, order={:?}, filter_raw={:?}, filter_rendered={:?}", 
    //          resource, limit, order, filter_raw, filter);

    let result = match resource {
        "posts" => {
            if let Some(pool) = crate::get_db_pool() {
                match fetch_posts(pool, limit, order, filter) {
                    Ok(data) => Some(data),
                    Err(e) => {
                        eprintln!("[ERROR] get_helper resource=posts: {}", e);
                        None
                    },
                }
            } else {
                None
            }
        }
        "tags" => {
            if let Some(pool) = crate::get_db_pool() {
                match fetch_tags(pool, limit, order_str) {
                    Ok(data) => Some(data),
                    Err(e) => {
                        eprintln!("[ERROR] get_helper resource=tags: {}", e);
                        None
                    },
                }
            } else {
                None
            }
        }
        _ => {
            println!("[WARN] get_helper: unknown resource={}", resource);
            None
        },
    };

    if let Some(result_json) = result {
        if let serde_json::Value::Array(ref arr) = result_json {
            // println!("[INFO] get_helper: found {} items for {}", arr.len(), resource);
            if arr.is_empty() {
                if let Some(else_template) = h.inverse() {
                    else_template.render(r, ctx, rc, out)?;
                }
                return Ok(());
            }
        }

        let mut block = BlockContext::new();
        let key = h.block_param().unwrap_or(resource);

        // Set as local variable for '@' prefix compatibility
        block.set_local_var(key, result_json.clone());
        if key != resource {
            block.set_local_var(resource, result_json.clone());
        }

        // To support standard access (without @), merge into the base context
        let mut map = if let Some(obj) = ctx.data().as_object() {
            obj.clone()
        } else {
            serde_json::Map::new()
        };
        map.insert(key.to_string(), result_json.clone());
        if key != resource {
            map.insert(resource.to_string(), result_json.clone());
        }
        

        
        block.set_base_value(serde_json::Value::Object(map));

        rc.push_block(block);
        if let Some(template) = h.template() {
            template.render(r, ctx, rc, out)?;
        }
        rc.pop_block();

    } else {
        if let Some(else_template) = h.inverse() {
            else_template.render(r, ctx, rc, out)?;
        }
    }

    Ok(())
}
