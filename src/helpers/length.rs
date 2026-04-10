//! Handlebars helper for getting array length.
//! Returns the number of elements in an array.
//!
//! Usage: `{{length array}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn length_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let length = h
        .param(0)
        .and_then(|v| v.value().as_array())
        .map(|a| a.len())
        .unwrap_or(0);

    out.write(&length.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_length_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("length", Box::new(length_helper));

        assert_eq!(
            hbs.render_template("{{length items}}", &json!({"items": [1, 2, 3]}))
                .unwrap(), "3"
        );
        assert_eq!(
            hbs.render_template("{{length items}}", &json!({"items": []}))
                .unwrap(), "0"
        );
        assert_eq!(
            hbs.render_template("{{length items}}", &json!({})).unwrap(), "0"
        );
    }
}
