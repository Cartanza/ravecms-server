//! Handlebars helper for rendering post/page content HTML.
//! Retrieves HTML content from context and performs URL replacement
//! for the __GHOST_URL__ placeholder token.
//!
//! Usage: `{{content}}` or `{{content html}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};
use std::env;

pub fn content_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    // 1. Get the HTML content from the context (usually "html" field of the post)
    // The helper is called as {{content}}, so "this" should be the post object if inside {{#post}}...{{/post}}
    // or {{#with post}}...{{/with}}

    // Attempt to get "html" from the current context
    let html_value = ctx
        .data()
        .get("html")
        .or_else(|| ctx.data().get("post").and_then(|p| p.get("html")));

    let html_str = match html_value.and_then(|v| v.as_str()) {
        Some(s) => s,
        None => "", // No content or not a string
    };

    if html_str.is_empty() {
        return Ok(());
    }

    // 2. Perform URL replacement (__GHOST_URL__)
    // Patterned after asset.rs/user request
    let ghost_url = env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());

    // We want to replace "__GHOST_URL__" with the actual URL.
    // __GHOST_URL__ usually doesn't have a trailing slash in the placeholder,
    // but GHOST_URL env var might.

    let base_url = ghost_url.trim_end_matches('/');

    // Simple string replacement
    // Note: This replaces ALL occurrences in the HTML.
    let processed_html = html_str.replace("__GHOST_URL__", base_url);

    // 3. Truncation (Optional / Basic implementation)
    // The JS version supports 'words' and 'characters'.
    // Implementing HTML-aware truncation is hard without a parser.
    // For now, I will skip truncation to avoid breaking HTML tags, unless strictly requested.
    // The user strictly requested "__GHOST_URL__" replacement.

    // 4. Output
    // Handlebars helpers output "safe string" implicitly if we write to output?
    // We want raw HTML.
    out.write(&processed_html)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_content_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("content", Box::new(content_helper));

        env::set_var("GHOST_URL", "https://example.com");

        // Plain HTML
        let data1 = json!({ "html": "<p>Hello world</p>" });
        assert_eq!(
            hbs.render_template("{{content}}", &data1).unwrap(), "<p>Hello world</p>"
        );

        // HTML with __GHOST_URL__
        let data2 = json!({
            "post": {
                "html": "<img src=\"__GHOST_URL__/images/pic.jpg\">"
            }
        });
        assert_eq!(
            hbs.render_template("{{content}}", &data2).unwrap(), "<img src=\"https://example.com/images/pic.jpg\">"
        );
    }
}
