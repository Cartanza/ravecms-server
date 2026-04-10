//! Handlebars helper for footer code injection.
//! Retrieves and outputs codeinjection_foot from site settings, posts, or tags.
//!
//! Usage: `{{ghost_foot}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn ghost_foot_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    _r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let mut foot = Vec::new();

    if let Some(settings) = ctx.data().get("settings") {
        if let Some(settings_obj) = settings.as_object() {
            if let Some(codeinjection_foot) = settings_obj
                .get("codeinjection_foot")
                .and_then(|v| v.as_str())
            {
                if !codeinjection_foot.is_empty() {
                    foot.push(codeinjection_foot.to_string());
                }
            }
        }
    }

    if let Some(post) = ctx.data().get("post") {
        if let Some(post_obj) = post.as_object() {
            if let Some(codeinjection_foot) =
                post_obj.get("codeinjection_foot").and_then(|v| v.as_str())
            {
                if !codeinjection_foot.is_empty() {
                    foot.push(codeinjection_foot.to_string());
                }
            }
        }
    }

    if let Some(tag) = ctx.data().get("tag") {
        if let Some(tag_obj) = tag.as_object() {
            if let Some(codeinjection_foot) =
                tag_obj.get("codeinjection_foot").and_then(|v| v.as_str())
            {
                if !codeinjection_foot.is_empty() {
                    foot.push(codeinjection_foot.to_string());
                }
            }
        }
    }

    let result = foot.join(" ");
    out.write(&result)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_ghost_foot_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("ghost_foot", Box::new(ghost_foot_helper));

        let data = json!({
            "settings": {
                "codeinjection_foot": "<script>alert('foot')</script>"
            },
            "post": {
                "codeinjection_foot": "<script>console.log('post')</script>"
            }
        });

        let output = hbs.render_template("{{ghost_foot}}", &data).unwrap();
        assert!(output.contains("<script>alert('foot')</script>"));
        assert!(output.contains("<script>console.log('post')</script>"));
    }
}
