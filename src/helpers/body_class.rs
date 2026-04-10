//! Handlebars helper for generating body CSS classes.
//! Generates contextual classes based on current page context (home, post, page, tag, author).
//! Includes template type classes, slug-based classes, and tag/author classes.
//!
//! Usage: `<body class="{{body_class}}">`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn body_class_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    _r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let mut classes: Vec<String> = Vec::new();

    let context: Vec<String> = get_context(ctx);
    let post: Option<serde_json::Value> = get_post(ctx).filter(|v| !v.is_null());
    let page: Option<serde_json::Value> = get_page(ctx).filter(|v| !v.is_null());
    let obj = post.as_ref().or(page.as_ref());
    let is_page: bool = page.is_some();

    if context.contains(&String::from("home")) {
        classes.push("home-template".to_string());
    } else if context.contains(&String::from("post")) && obj.is_some() && !is_page {
        classes.push("post-template".to_string());
    } else if context.contains(&String::from("page")) && obj.is_some() && is_page {
        classes.push("page-template".to_string());
        let slug_opt: Option<&str> = get_slug_str(page.as_ref().unwrap());
        if let Some(slug) = slug_opt {
            classes.push(format!("page-{}", slug));
        }
    } else if context.contains(&String::from("tag")) {
        let tag_opt: Option<serde_json::Value> = get_tag(ctx);
        if let Some(tag) = tag_opt {
            let slug_opt: Option<&str> = get_slug_str(&tag);
            if let Some(slug) = slug_opt {
                classes.push("tag-template".to_string());
                classes.push(format!("tag-{}", slug));
            }
        }
    } else if context.contains(&String::from("author")) {
        let author_opt: Option<serde_json::Value> = get_author(ctx);
        if let Some(author) = author_opt {
            let slug_opt: Option<&str> = get_slug_str(&author);
            if let Some(slug) = slug_opt {
                classes.push("author-template".to_string());
                classes.push(format!("author-{}", slug));
            }
        }
    } else if context.contains(&String::from("private")) {
        classes.push("private-template".to_string());
    }

    if let Some(ref post_obj) = post {
        let tags_opt: Option<&Vec<serde_json::Value>> =
            post_obj.get("tags").and_then(|v| v.as_array());
        if let Some(tags) = tags_opt {
            for tag in tags {
                let slug_opt: Option<&str> = get_slug_str(tag);
                if let Some(slug) = slug_opt {
                    classes.push(format!("tag-{}", slug));
                }
            }
        }
    }

    if context.contains(&String::from("paged")) {
        classes.push("paged".to_string());
    }

    let result = classes.join(" ");
    out.write(&result)?;
    Ok(())
}

fn get_slug_str(obj: &serde_json::Value) -> Option<&str> {
    obj.get("slug").and_then(|v| v.as_str())
}

fn get_context(ctx: &Context) -> Vec<String> {
    ctx.data()
        .get("context")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn get_post(ctx: &Context) -> Option<serde_json::Value> {
    ctx.data().get("post").cloned()
}

fn get_page(ctx: &Context) -> Option<serde_json::Value> {
    ctx.data().get("page").cloned()
}

fn get_tag(ctx: &Context) -> Option<serde_json::Value> {
    ctx.data().get("tag").cloned()
}

fn get_author(ctx: &Context) -> Option<serde_json::Value> {
    ctx.data().get("author").cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_body_class_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("body_class", Box::new(body_class_helper));

        // Home context
        let data_home = json!({
            "context": ["home"]
        });
        assert_eq!(
            hbs.render_template("{{body_class}}", &data_home).unwrap(),
            "home-template"
        );

        // Post context with tags
        let data_post = json!({
            "context": ["post"],
            "post": {
                "slug": "my-post",
                "tags": [
                    { "slug": "news" },
                    { "slug": "web" }
                ]
            }
        });
        assert_eq!(
            hbs.render_template("{{body_class}}", &data_post).unwrap(), "post-template tag-news tag-web"
        );

        // Page context
        let data_page = json!({
            "context": ["page"], "page": {
                "slug": "about-us"
            }
        });
        assert_eq!(
            hbs.render_template("{{body_class}}", &data_page).unwrap(),
            "page-template page-about-us"
        );

        // Tag context
        let data_tag = json!({
            "context": ["tag"],
            "tag": {
                "slug": "getting-started"
            }
        });
        assert_eq!(
            hbs.render_template("{{body_class}}", &data_tag).unwrap(),
            "tag-template tag-getting-started"
        );
    }
}
