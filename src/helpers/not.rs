//! Handlebars helper for logical NOT operations.
//! Returns true if the parameter is falsy.
//!
//! Usage: `{{#if (not condition)}}...{{/if}}`

use handlebars::{Context, Helper, HelperResult, JsonValue, Output, RenderContext};

pub fn not_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    if let Some(param) = h.param(0) {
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
        if !is_truthy {
            out.write("true")?;
        }
    } else {
        out.write("true")?;
    }
    Ok(())
}
