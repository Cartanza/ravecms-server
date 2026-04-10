//! Handlebars helper for retrieving meta title from site settings.
//!
//! Usage: `{{meta_title}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn meta_title_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let data = ctx.data();

    // 1. Get Site Title
    let site_title = data
        .get("site")
        .and_then(|s| s.get("title"))
        .and_then(|t| t.as_str())
        .or_else(|| {
            data.get("settings")
                .and_then(|s| s.get("title"))
                .and_then(|t| t.as_str())
        })
        .unwrap_or("");

    // 2. Check for explicit meta_title in root data (passed directly to render)
    if let Some(explicit_meta) = data.get("meta_title").and_then(|v| v.as_str()) {
        out.write(explicit_meta)?;
        return Ok(());
    }

    // 3. Check for Post or Page
    if let Some(post) = data.get("post") {
        let post_title = post.get("meta_title")
            .and_then(|v| v.as_str())
            .or_else(|| post.get("title").and_then(|v| v.as_str()));
        
        if let Some(title) = post_title {
            if !site_title.is_empty() {
                out.write(&format!("{} - {}", title, site_title))?;
            } else {
                out.write(title)?;
            }
            return Ok(());
        }
    }

    // 4. Check for Product
    if let Some(product) = data.get("cartanza_product") {
        let product_title = product.get("seotitle")
            .and_then(|v| v.as_str())
            .or_else(|| product.get("title").and_then(|v| v.as_str()));

        if let Some(title) = product_title {
            if !site_title.is_empty() {
                out.write(&format!("{} - {}", title, site_title))?;
            } else {
                out.write(title)?;
            }
            return Ok(());
        }
    }

    // 5. Fallback to settings.meta_title (Home page)
    if let Some(settings) = data.get("settings") {
        if let Some(meta_title) = settings.get("meta_title").and_then(|v| v.as_str()) {
            out.write(meta_title)?;
            return Ok(());
        }
    }

    // 6. Last fallback to Site Title
    if !site_title.is_empty() {
        out.write(site_title)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_meta_title_helper_home() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("meta_title", Box::new(meta_title_helper));

        let data = json!({
            "settings": {
                "title": "My Blog",
                "meta_title": "My Awesome Blog Meta"
            },
            "site": {
                "title": "My Blog"
            }
        });
        assert_eq!(
            hbs.render_template("{{meta_title}}", &data).unwrap(),
            "My Awesome Blog Meta"
        );
    }

    #[test]
    fn test_meta_title_helper_post() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("meta_title", Box::new(meta_title_helper));

        let data = json!({
            "site": {
                "title": "My Blog"
            },
            "post": {
                "title": "A Great Post"
            }
        });
        assert_eq!(
            hbs.render_template("{{meta_title}}", &data).unwrap(),
            "A Great Post - My Blog"
        );
    }

    #[test]
    fn test_meta_title_helper_post_meta() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("meta_title", Box::new(meta_title_helper));

        let data = json!({
            "site": {
                "title": "My Blog"
            },
            "post": {
                "title": "A Great Post",
                "meta_title": "SEO Optimized Post Title"
            }
        });
        assert_eq!(
            hbs.render_template("{{meta_title}}", &data).unwrap(),
            "SEO Optimized Post Title - My Blog"
        );
    }

    #[test]
    fn test_meta_title_helper_product() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("meta_title", Box::new(meta_title_helper));

        let data = json!({
            "site": {
                "title": "Store"
            },
            "cartanza_product": {
                "title": "Cool Gadget"
            }
        });
        assert_eq!(
            hbs.render_template("{{meta_title}}", &data).unwrap(),
            "Cool Gadget - Store"
        );
    }

    #[test]
    fn test_meta_title_helper_product_seo() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("meta_title", Box::new(meta_title_helper));

        let data = json!({
            "site": {
                "title": "Store"
            },
            "cartanza_product": {
                "title": "Cool Gadget",
                "seotitle": "Buy Best Cool Gadget Online"
            }
        });
        assert_eq!(
            hbs.render_template("{{meta_title}}", &data).unwrap(),
            "Buy Best Cool Gadget Online - Store"
        );
    }
}
