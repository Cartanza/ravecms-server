//! Handlebars helper for generating anchor tags with active state.
//! Creates <a> elements with optional activeClass when URL matches current page.
//!
//! Usage: `{{#link href="/about/"}}About{{/link}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext, Renderable};

pub fn link_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let href = h
        .hash_get("href")
        .and_then(|v| v.value().as_str())
        .unwrap_or("#");
    let active_class = h
        .hash_get("activeClass")
        .and_then(|v| v.value().as_str())
        .unwrap_or("");

    // In a real application, you'd get the current URL from the context
    let current_url = ctx
        .data()
        .get("relativeUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let is_active = if href == "/" {
        current_url == "/"
    } else {
        current_url == href || current_url.starts_with(href)
    };

    let class_attr = if is_active && !active_class.is_empty() {
        format!(" class=\"{}\"", handlebars::html_escape(active_class))
    } else {
        String::new()
    };

    let lower_href = href.trim().to_lowercase();
    let safe_href = if lower_href.starts_with("javascript:")
        || lower_href.starts_with("vbscript:")
        || lower_href.starts_with("data:")
    {
        "#".to_string()
    } else {
        handlebars::html_escape(href)
    };

    out.write(&format!("<a href=\"{}\"{}>", safe_href, class_attr))?;

    if let Some(t) = h.template() {
        t.render(r, ctx, rc, out)?;
    }

    out.write("</a>")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_link_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("link", Box::new(link_helper));

        // Basic link
        let data1 = json!({ "relativeUrl": "/home/" });
        assert_eq!(
            hbs.render_template("{{#link href=\"/about/\"}}About{{/link}}", &data1)
                .unwrap(), "<a href=\"/about/\">About</a>"
        );

        // Active link
        let data2 = json!({ "relativeUrl": "/about/" });
        assert_eq!(
            hbs.render_template("{{#link href=\"/about/\" activeClass=\"active\"}}About{{/link}}", &data2
            )
            .unwrap(), "<a href=\"/about/\" class=\"active\">About</a>"
        );
    }
}
