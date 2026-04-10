//! Handlebars helper for generating post/page CSS classes.
//! Creates classes based on post attributes: "post", "page", "featured", "no-image", and tag slugs.
//!
//! Usage: `<article class="{{post_class}}">`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn post_class_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    _r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let mut classes = vec!["post".to_string()];

    let temp_context = rc.context();
    let root_data: &serde_json::Value = temp_context
        .as_ref()
        .map(|c| c.data())
        .unwrap_or_else(|| ctx.data());

    // Context detection logic:
    // 1. Check if we're inside a block (e.g. #foreach loops)
    // 2. Otherwise use the "post" object from the root context (single post pages)
    // 3. Fallback to the root context itself (if it contains post fields)
    let post: Option<&serde_json::Value> = rc.block()
        .and_then(|b| b.base_value())
        .or_else(|| root_data.get("post"))
        .or_else(|| {
            if root_data.get("featured").is_some() || root_data.get("title").is_some() || root_data.get("slug").is_some() {
                Some(root_data)
            } else {
                None
            }
        });

    if let Some(post) = post {
        // Tags
        if let Some(tags) = post.get("tags").and_then(|v: &serde_json::Value| v.as_array()) {
            for tag in tags {
                if let Some(slug) = tag.get("slug").and_then(|v: &serde_json::Value| v.as_str()) {
                    classes.push(format!("tag-{}", slug));
                }
            }
        }

        // Featured
        let is_featured = post.get("featured")
            .map(|v| {
                v.as_bool().unwrap_or_else(|| {
                    v.as_str().map(|s| s == "true" || s == "1").unwrap_or(false) ||
                    v.as_i64().map(|i| i == 1).unwrap_or(false)
                })
            })
            .unwrap_or(false);

        if is_featured {
            classes.push("featured".to_string());
        }

        // Image (feature_image)
        let has_image = post
            .get("feature_image")
            .and_then(|v: &serde_json::Value| v.as_str())
            .map(|s: &str| !s.is_empty())
            .unwrap_or(false);

        if !has_image {
            classes.push("no-image".to_string());
        }

        // Page
        let is_page = post
            .get("type")
            .and_then(|v: &serde_json::Value| v.as_str())
            .map(|t: &str| t == "page")
            .unwrap_or(false);

        if is_page {
            classes.push("page".to_string());
        }
    }

    out.write(&classes.join(" "))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_post_class_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("post_class", Box::new(post_class_helper));

        // Basic post
        let data1 = json!({
            "post": {
                "featured": false,
                "feature_image": "/content/images/site.png"
            }
        });
        assert_eq!(
            hbs.render_template("{{post_class}}", &data1).unwrap(), "post"
        );

        // Featured with no image
        let data2 = json!({
            "post": {
                "featured": true, "feature_image": null
            }
        });
        assert_eq!(
            hbs.render_template("{{post_class}}", &data2).unwrap(),
            "post featured no-image"
        );

        // Page and tag
        let data3 = json!({
            "post": {
                "type": "page",
                "tags": [
                    { "slug": "getting-started" }
                ]
            }
        });
        assert_eq!(
            hbs.render_template("{{post_class}}", &data3).unwrap(),
            "post tag-getting-started no-image page"
        );

        // Current context (like inside a loop)
        let data4 = json!({
            "slug": "my-post",
            "featured": true,
            "feature_image": "img.png"
        });
        assert_eq!(
            hbs.render_template("{{post_class}}", &data4).unwrap(),
            "post featured"
        );

        // Featured as string
        let data5 = json!({
            "slug": "my-post",
            "featured": "true",
            "feature_image": "img.png"
        });
        assert_eq!(
            hbs.render_template("{{post_class}}", &data5).unwrap(),
            "post featured"
        );

        // Featured as integer
        let data6 = json!({
            "slug": "my-post",
            "featured": 1,
            "feature_image": "img.png"
        });
        assert_eq!(
            hbs.render_template("{{post_class}}", &data6).unwrap(),
            "post featured"
        );
    }
}
