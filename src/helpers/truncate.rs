//! Handlebars helper for truncating text.
//! Truncates string to a limit and appends ellipses if exceeded.
//!
//! Usage: `{{truncate string limit}}`
//! E.g., `{{truncate description 100}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn truncate_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let text = h.param(0).and_then(|v| v.value().as_str()).unwrap_or("");
    let limit = h.param(1)
        .and_then(|v| v.value().as_u64())
        .map(|u| u as usize)
        .unwrap_or(100);

    let char_count = text.chars().count();
    if char_count > limit {
        let truncated: String = text.chars().take(limit).collect();
        out.write(&format!("{}...", truncated))?;
    } else {
        out.write(text)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_truncate_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("truncate", Box::new(truncate_helper));

        let data = json!({
            "desc": "This is a very long description that needs to be truncated."
        });

        assert_eq!(
            hbs.render_template("{{truncate desc 10}}", &data).unwrap(),
            "This is a ..."
        );

        assert_eq!(
            hbs.render_template("{{truncate desc 100}}", &data).unwrap(),
            "This is a very long description that needs to be truncated."
        );
    }
}
