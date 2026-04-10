//! Handlebars helper for not-equal comparison.
//! Checks if two values are not equal.
//!
//! Usage: `{{#if (ne value1 value2)}}...{{/if}}`

use handlebars::{Context, Helper, HelperResult, JsonValue, Output, RenderContext};

pub fn ne_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let v1_val = h.param(0).map(|v| v.value()).unwrap_or(&JsonValue::Null);
    let v2_val = h.param(1).map(|v| v.value()).unwrap_or(&JsonValue::Null);

    // Try numeric comparison first
    let n1 = v1_val.as_f64().or_else(|| v1_val.as_str().and_then(|s| s.parse::<f64>().ok()));
    let n2 = v2_val.as_f64().or_else(|| v2_val.as_str().and_then(|s| s.parse::<f64>().ok()));

    let are_not_equal = if let (Some(num1), Some(num2)) = (n1, n2) {
        (num1 - num2).abs() >= f64::EPSILON
    } else {
        v1_val != v2_val
    };

    if are_not_equal {
        out.write("true")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_ne_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("ne", Box::new(ne_helper));

        // Equal strings
        assert_eq!(
            hbs.render_template("{{#if (ne \"a\" \"a\")}}true{{/if}}", &json!({}))
                .unwrap(), ""
        );
        // Not equal strings
        assert_eq!(
            hbs.render_template("{{#if (ne \"a\" \"b\")}}true{{/if}}", &json!({}))
                .unwrap(), "true"
        );
        // Equal numbers
        assert_eq!(
            hbs.render_template("{{#if (ne 1 1)}}true{{/if}}", &json!({}))
                .unwrap(), ""
        );
        // Not equal numbers
        assert_eq!(
            hbs.render_template("{{#if (ne 1 2)}}true{{/if}}", &json!({}))
                .unwrap(), "true"
        );
        // Mixed types (loose matching: "1" == 1, so ne is false)
        assert_eq!(
            hbs.render_template("{{#if (ne \"1\" 1)}}true{{/if}}", &json!({}))
                .unwrap(),
            ""
        );
    }
}
