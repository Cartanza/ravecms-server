//! Handlebars helper for checking array/string inclusion.
//! Checks if a value exists in an array or if a substring exists in a string.
//! Supports block template for matches and inverse for no match.
//!
//! Usage: `{{#includes array "value"}}...{{else}}...{{/includes}}`

use handlebars::{Context, Handlebars, Helper, HelperResult, Output, RenderContext, Renderable};
use serde_json::Value;

pub fn includes_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _r: &'reg Handlebars<'reg>,
    _ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let array = h.param(0).ok_or(handlebars::RenderErrorReason::Other(
        "includes requires at least 1 parameter".into(),
    ))?;
    let value = h.param(1).ok_or(handlebars::RenderErrorReason::Other(
        "includes requires at least 2 parameters".into(),
    ))?;

    let array_ref = array.value();
    let value_ref = value.value();

    let found = match array_ref {
        Value::Array(arr) => {
            let v_str = value_ref.as_str();
            arr.iter()
                .any(|item| item == value_ref || (item.is_string() && item.as_str() == v_str))
        }
        Value::String(s) => {
            if let Some(v_str) = value_ref.as_str() {
                if s == v_str {
                    true
                } else {
                    // Handle potential HTML escaping in subexpression output
                    let unescaped = s
                        .replace("&quot;", "\"")
                        .replace("&amp;", "&")
                        .trim()
                        .to_string();
                    if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&unescaped) {
                        arr.iter().any(|item| {
                            item == value_ref || (item.is_string() && item.as_str() == Some(v_str))
                        })
                    } else if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(s) {
                        arr.iter().any(|item| {
                            item == value_ref || (item.is_string() && item.as_str() == Some(v_str))
                        })
                    } else {
                        s.split(',').any(|part| part.trim() == v_str)
                    }
                }
            } else {
                false
            }
        }
        _ => false,
    };

    if found {
        out.write("true")?;
        if let Some(t) = h.template() {
            t.render(_r, _ctx, _rc, out).ok();
        }
    } else {
        if let Some(t) = h.inverse() {
            t.render(_r, _ctx, _rc, out).ok();
        }
    }

    Ok(())
}
