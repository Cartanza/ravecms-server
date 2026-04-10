//! Handlebars helper for rendering Ghost comments section.
//! Outputs a placeholder comments section when comment_id is present on the post.
//! Note: Full Ghost Comments UI integration requires external Ghost infrastructure.
//!
//! Usage: `{{comments}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn comments_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    // 1. Check if we are in a post context
    let post = match ctx.data().get("post") {
        Some(p) => p,
        None => return Ok(()),
    };

    let comment_id = post.get("comment_id").and_then(|v| v.as_str());

    // Ghost checks "comments_enabled" setting or post status.
    // For now, if we have a comment_id, we assume we might want comments.

    if let Some(id) = comment_id {
        // The real implementation injects a script tag that loads the Ghost Comments UI.
        // Since we don't have the full Ghost ecosystem (Members, API keys),
        // we will output a placeholder structure that matches what a theme expects to see.
        //
        // Themes usually just output {{comments}} and expect a section to appear.
        // The Ghost helper outputs a <script> tag.

        let output = format!(
            r#"
            <section class="gh-comments">
                <div class="gh-comments-placeholder">
                    <!-- Rust-Axum: Comments for post {} are enabled but the UI is not connected. -->
                </div>
            </section>
            "#,
            id
        );

        out.write(&output)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_comments_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("comments", Box::new(comments_helper));

        // Post with comment_id
        let data1 = json!({
            "post": { "comment_id": "123" }
        });
        let output = hbs.render_template("{{comments}}", &data1).unwrap();
        assert!(output.contains("<section class=\"gh-comments\">"));
        assert!(output.contains("Comments for post 123"));

        // Post without comment_id
        let data2 = json!({ "post": {} });
        assert_eq!(hbs.render_template("{{comments}}", &data2).unwrap(), "");
    }
}
