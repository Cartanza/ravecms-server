//! Handlebars helper for translating text.
//! Looks up translations in the locales provided in the context.
//!
//! Usage: `{{t "Subscribe to our newsletter"}}`
//! Default: returns the input string if no translation is found.

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn t_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let text_param = h.param(0).ok_or_else(|| {
        handlebars::RenderErrorReason::Other("t helper requires a string parameter".into())
    })?;

    let text_value = text_param.value().as_str().unwrap_or("");

    if text_value.is_empty() {
        return Ok(());
    }

    // Try to find translation in context
    let translation = if let Some(locales) = ctx.data().get("__locales").and_then(|v| v.as_object()) {
        if let Some(t) = locales.get(text_value).and_then(|v| v.as_str()) {
            t.to_string()
        } else {
            text_value.to_string()
        }
    } else {
        text_value.to_string()
    };

    out.write(&translation)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_t_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("t", Box::new(t_helper));

        let locales = json!({
            "Subscribe to our newsletter": "Odebírat náš newsletter"
        });

        let data = json!({
            "__locales": locales
        });

        assert_eq!(
            hbs.render_template("{{t \"Subscribe to our newsletter\"}}", &data)
                .unwrap(),
            "Odebírat náš newsletter"
        );

        assert_eq!(
            hbs.render_template("{{t \"Unknown text\"}}", &data)
                .unwrap(),
            "Unknown text"
        );
    }
}
