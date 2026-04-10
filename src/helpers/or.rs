//! Handlebars helper for logical OR operations.
//! Checks if any of the provided parameters are truthy.
//!
//! Usage: `{{#if (or condition1 condition2)}}...{{/if}}`

use handlebars::{Context, Helper, HelperResult, JsonValue, Output, RenderContext};

pub fn or_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    for param in h.params() {
        let val = param.value();
        let is_truthy = match val {
            JsonValue::Bool(b) => *b,
            JsonValue::String(s) => {
                !s.is_empty() && s != "false" && s != "undefined" && s != "null"
            }
            JsonValue::Number(n) => n.as_f64().unwrap_or(0.0) != 0.0,
            JsonValue::Null => false,
            JsonValue::Array(a) => !a.is_empty(),
            JsonValue::Object(_) => true,
        };
        if is_truthy {
            out.write("true")?;
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_or_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("or", Box::new(or_helper));

        assert_eq!(
            hbs.render_template("{{#if (or true false)}}true{{/if}}", &json!({}))
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#if (or false false)}}true{{/if}}", &json!({}))
                .unwrap(), ""
        );
        assert_eq!(
            hbs.render_template("{{#if (or \"\" \"a\")}}true{{/if}}", &json!({}))
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#if (or 0 1)}}true{{/if}}", &json!({}))
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#if (or 0 0)}}true{{/if}}", &json!({}))
                .unwrap(),
            ""
        );
    }
}
