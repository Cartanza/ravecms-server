//! Handlebars helper for string concatenation.
//! Joins multiple parameters into a single string.
//!
//! Usage: `{{concat "prefix-" variable}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn concat_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let mut result = String::new();
    for param in h.params() {
        if let Some(s) = param.value().as_str() {
            result.push_str(s);
        } else {
            result.push_str(&param.value().to_string());
        }
    }
    out.write(&result)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_concat_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("concat", Box::new(concat_helper));

        assert_eq!(
            hbs.render_template("{{concat \"a\" \"b\" \"c\"}}", &json!({}))
                .unwrap(), "abc"
        );
        assert_eq!(
            hbs.render_template("{{concat \"item-\" id}}", &json!({"id": 123}))
                .unwrap(), "item-123"
        );
    }
}
