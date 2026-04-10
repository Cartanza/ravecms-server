//! Handlebars helper for conditional matching with operators.
//! Supports equality and comparison operators: >, >=, <, <=, !=, ne.
//! Can be used with 2 params (equality) or 3 params (operators).
//!
//! Usage: `{{#match value ">" 5}}...{{/match}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext, Renderable};

pub fn match_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let v = h.param(0).map(|v| v.value());
    let op = h.param(1).map(|v| v.value().as_str()).flatten();
    let e = h.param(2).map(|v| v.value());

    let result = if let (Some(v), Some(op), Some(e)) = (v, op, e) {
        match op {
            ">" => v
                .as_f64()
                .and_then(|v1| e.as_f64().map(|v2| v1 > v2))
                .unwrap_or(false),
            ">=" => v
                .as_f64()
                .and_then(|v1| e.as_f64().map(|v2| v1 >= v2))
                .unwrap_or(false),
            "<" => v
                .as_f64()
                .and_then(|v1| e.as_f64().map(|v2| v1 < v2))
                .unwrap_or(false),
            "<=" => v
                .as_f64()
                .and_then(|v1| e.as_f64().map(|v2| v1 <= v2))
                .unwrap_or(false),
            "!=" | "ne" => v != e,
            _ => v == e,
        }
    } else if let Some(first_param) = v {
        // Handle single param as truthy check, or 2 params as equality
        if let Some(second_param_val) = h.param(1).map(|v| v.value()) {
            first_param == second_param_val
        } else {
            // Single parameter truthiness (like ghost's match helper)
            match first_param {
                serde_json::Value::Bool(b) => *b,
                serde_json::Value::Null => false,
                serde_json::Value::String(s) => !s.is_empty(),
                serde_json::Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
                _ => true,
            }
        }
    } else {
        false
    };

    if result {
        if let Some(template) = h.template() {
            template.render(r, ctx, rc, out)?;
        }
    } else if let Some(else_template) = h.inverse() {
        else_template.render(r, ctx, rc, out)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_match_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("match", Box::new(match_helper));

        // Equality (2 params)
        assert_eq!(
            hbs.render_template("{{#match a \"1\"}}true{{/match}}", &json!({"a": "1"}))
                .unwrap(), "true"
        );

        // Operators (3 params)
        assert_eq!(
            hbs.render_template("{{#match a \">\" 5}}true{{else}}false{{/match}}", &json!({"a": 10})
            )
            .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template("{{#match a \">\" 15}}true{{else}}false{{/match}}", &json!({"a": 10})
            )
            .unwrap(), "false"
        );
        assert_eq!(
            hbs.render_template("{{#match a \"<=\" 10}}true{{/match}}", &json!({"a": 10}))
                .unwrap(), "true"
        );
        assert_eq!(
            hbs.render_template(
                "{{#match a \"!=\" \"b\"}}true{{/match}}",
                &json!({"a": "a"})
            )
            .unwrap(),
            "true"
        );
    }
}
