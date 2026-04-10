//! Handlebars helper for comment count.
//! Renders a script tag with data attributes for client-side comment count rendering.
//!
//! Usage: `{{comment_count}}` or `{{comment_count empty="No comments" singular="comment" plural="comments"}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn comment_count_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    // Get the post ID from context - need to find the post object
    let post_id = ctx
        .data()
        .get("post")
        .and_then(|p| p.get("id"))
        .and_then(|id| id.as_str())
        .unwrap_or("");

    if post_id.is_empty() {
        return Ok(());
    }

    // Get hash options with defaults
    let empty = h
        .hash_get("empty")
        .and_then(|v| v.value().as_str())
        .unwrap_or("");

    let singular = h
        .hash_get("singular")
        .and_then(|v| v.value().as_str())
        .unwrap_or("comment");

    let plural = h
        .hash_get("plural")
        .and_then(|v| v.value().as_str())
        .unwrap_or("comments");

    let autowrap_str = h
        .hash_get("autowrap")
        .and_then(|v| v.value().as_str())
        .unwrap_or("true");

    let autowrap = autowrap_str != "false";

    let tag = if autowrap {
        h.hash_get("autowrap")
            .and_then(|v| v.value().as_str())
            .unwrap_or("span")
    } else {
        "script"
    };

    let class_name = h
        .hash_get("class")
        .and_then(|v| v.value().as_str())
        .unwrap_or("");

    // Build the script tag
    let result = format!(
        r#"<script data-ghost-comment-count="{}" data-ghost-comment-count-empty="{}" data-ghost-comment-count-singular="{}" data-ghost-comment-count-plural="{}" data-ghost-comment-count-tag="{}" data-ghost-comment-count-class-name="{}" data-ghost-comment-count-autowrap="{}"></script>"#,
        post_id,
        empty,
        singular,
        plural,
        tag,
        class_name,
        if autowrap { "true" } else { "false" }
    );

    out.write(&result)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_comment_count_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("comment_count", Box::new(comment_count_helper));

        // Basic usage with post id
        let data = json!({
            "post": {
                "id": "test-post-123"
            }
        });

        let result = hbs.render_template("{{comment_count}}", &data).unwrap();
        assert!(result.contains("data-ghost-comment-count=\"test-post-123\""));
        assert!(result.contains("data-ghost-comment-count-singular=\"comment\""));
        assert!(result.contains("data-ghost-comment-count-plural=\"comments\""));

        // Custom options
        let result2 = hbs
            .render_template(
                r#"{{comment_count empty="0" singular="reply" plural="replies"}}"#,
                &data,
            )
            .unwrap();
        assert!(result2.contains("data-ghost-comment-count-empty=\"0\""));
        assert!(result2.contains("data-ghost-comment-count-singular=\"reply\""));
        assert!(result2.contains("data-ghost-comment-count-plural=\"replies\""));
    }
}
