//! Handlebars helper for less-than numeric comparison.
//!
//! Usage: `{{#if (lt value1 value2)}}...{{/if}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn lt_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let v1 = h.param(0).and_then(|v| {
        v.value().as_f64().or_else(|| {
            v.value().as_str().and_then(|s| s.parse::<f64>().ok())
        })
    });
    let v2 = h.param(1).and_then(|v| {
        v.value().as_f64().or_else(|| {
            v.value().as_str().and_then(|s| s.parse::<f64>().ok())
        })
    });

    if let (Some(n1), Some(n2)) = (v1, v2) {
        if n1 < n2 {
            out.write("true")?;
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
    fn test_lt_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("lt", Box::new(lt_helper));

        assert_eq!(
            hbs.render_template("{{#if (lt 1 2)}}true{{/if}}", &json!({}))
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#if (lt 1 1)}}true{{/if}}", &json!({}))
                .unwrap(), ""
        );
        assert_eq!(
            hbs.render_template("{{#if (lt 2 1)}}true{{/if}}", &json!({}))
                .unwrap(),
            ""
        );
    }
}
