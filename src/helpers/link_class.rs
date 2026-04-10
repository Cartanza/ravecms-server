//! Handlebars helper for generating link CSS classes based on current URL.
//! Outputs "current" class for exact matches and "active" class for parent path matches.
//!
//! Usage: `<a class="{{link_class for="/about/"}}">`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn link_class_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let for_value = h
        .hash_get("for")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .unwrap_or("");

    if for_value.is_empty() {
        out.write("")?;
        return Ok(());
    }

    let current_url = ctx
        .data()
        .get("relativeUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let classes = build_link_classes(current_url, for_value);

    out.write(&classes.join(" "))?;
    Ok(())
}

fn build_link_classes(current_url: &str, href: &str) -> Vec<String> {
    let mut classes = Vec::new();

    if href.is_empty() {
        return classes;
    }

    let stripped_href = href.trim_start_matches('/');
    let stripped_current = current_url.trim_start_matches('/');

    if stripped_href == stripped_current {
        classes.push("current".to_string());
    }

    if stripped_current.starts_with(stripped_href) && stripped_href != stripped_current {
        if href.ends_with('/') || !href.contains('.') {
            classes.push("active".to_string());
        }
    }

    classes
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_link_class_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("link_class", Box::new(link_class_helper));

        // Exact match
        let data1 = json!({ "relativeUrl": "/about/" });
        assert_eq!(
            hbs.render_template("{{link_class for=\"/about/\"}}", &data1)
                .unwrap(), "current"
        );

        // Sub-page (active but not current)
        let data2 = json!({ "relativeUrl": "/about/team/" });
        assert_eq!(
            hbs.render_template("{{link_class for=\"/about/\"}}", &data2)
                .unwrap(), "active"
        );

        // Root mismatch
        let data3 = json!({ "relativeUrl": "/" });
        assert_eq!(
            hbs.render_template("{{link_class for=\"/about/\"}}", &data3)
                .unwrap(),
            ""
        );
    }
}
