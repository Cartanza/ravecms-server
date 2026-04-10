//! Handlebars helper for logical AND operations.
//! Checks if all provided parameters are truthy.
//! Supports booleans, non-empty strings, numbers, arrays, and objects.
//!
//! Usage: `{{#if (and condition1 condition2)}}...{{/if}}`

use handlebars::{Context, Helper, HelperResult, JsonValue, Output, RenderContext};

pub fn and_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let mut all_truthy = !h.params().is_empty();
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
        if !is_truthy {
            all_truthy = false;
            break;
        }
    }
    if all_truthy {
        out.write("true")?;
    }
    Ok(())
}
