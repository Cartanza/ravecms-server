//! Handlebars helper for context checking.
//! Checks if current page context matches one or more specified values.
//! Supports checking against string or array contexts.
//!
//! Usage: `{{#is "home"}}...{{/is}}` or `{{#is "post, page"}}...{{/is}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext, Renderable};

pub fn is_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let context_param = h.param(0).ok_or_else(|| {
        handlebars::RenderErrorReason::Other("is helper requires a context parameter".into())
    })?;

    let context_str = context_param.value().as_str().ok_or_else(|| {
        handlebars::RenderErrorReason::Other("is parameter must be a string".into())
    })?;

    let values: Vec<&str> = context_str.split(',').map(|v| v.trim()).collect();

    let current_context = get_current_context(ctx);

    let matches = values.iter().any(|v| current_context.contains(v));

    if matches {
        if let Some(template) = h.template() {
            template.render(r, ctx, rc, out)?;
        }
    } else if let Some(inverse) = h.inverse() {
        inverse.render(r, ctx, rc, out)?;
    }

    Ok(())
}

fn get_current_context(ctx: &Context) -> String {
    if let Some(data) = ctx.data().get("context") {
        if let Some(context_str) = data.as_str() {
            return context_str.to_string();
        } else if let Some(context_arr) = data.as_array() {
            return context_arr
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(",");
        }
    }

    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_is_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("is", Box::new(is_helper));

        // String context
        let data1 = json!({ "context": "home" });
        assert_eq!(
            hbs.render_template("{{#is \"home\"}}true{{/is}}", &data1)
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#is \"post\"}}true{{else}}false{{/is}}", &data1)
                .unwrap(), "false"
        );

        // Array context
        let data2 = json!({ "context": ["post", "paged"] });
        assert_eq!(
            hbs.render_template("{{#is \"post\"}}true{{/is}}", &data2)
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#is \"paged\"}}true{{/is}}", &data2)
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#is \"home\"}}true{{else}}false{{/is}}", &data2)
                .unwrap(), "false"
        );

        // Multiple check
        assert_eq!(
            hbs.render_template("{{#is \"home, None, post\"}}true{{/is}}", &data2)
                .unwrap(),
            "true"
        );
    }
}
