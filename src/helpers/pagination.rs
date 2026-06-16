//! Handlebars helper for rendering pagination navigation.
//! Usage: `{{pagination}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};
use serde_json::Value;

pub fn pagination_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    // Get pagination object from context
    let pagination = ctx
        .data()
        .get("pagination")
        .and_then(|v| v.as_object());

    if pagination.is_none() {
        // If no pagination data, don't render anything
        return Ok(());
    }

    let p = pagination.unwrap();
    let page = p.get("page").and_then(|v| v.as_i64()).unwrap_or(1);
    let pages = p.get("pages").and_then(|v| v.as_i64()).unwrap_or(1);
    let prev = p.get("prev").and_then(|v| v.as_i64());
    let next = p.get("next").and_then(|v| v.as_i64());

    // We can either render a string directly or try to render a template if registered.
    // In Ghost, this is usually a template named 'pagination'.
    if r.has_template("pagination") {
        // Create a new data context for the template
        let mut data = serde_json::Map::new();
        data.insert("page".to_string(), Value::Number(page.into()));
        data.insert("pages".to_string(), Value::Number(pages.into()));
        if let Some(prev_val) = prev {
            data.insert("prev".to_string(), Value::Number(prev_val.into()));
        } else {
            data.insert("prev".to_string(), Value::Null);
        }
        if let Some(next_val) = next {
            data.insert("next".to_string(), Value::Number(next_val.into()));
        } else {
            data.insert("next".to_string(), Value::Null);
        }

        // Add other properties if they exist
        for (k, v) in p {
            if !data.contains_key(k) {
                data.insert(k.clone(), v.clone());
            }
        }

        let rendered = r.render("pagination", &Value::Object(data))
            .map_err(|e| handlebars::RenderError::from(e))?;
        out.write(&rendered)?;
    } else {
        // Fallback to default HTML if no template is registered
        out.write("<nav class=\"pagination\">\n")?;
        
        if let Some(prev_page) = prev {
            out.write(&format!(
                "    <a class=\"newer-posts\" href=\"/page/{}/\"><span aria-hidden=\"true\">&larr;</span> Newer Posts</a>\n",
                prev_page
            ))?;
        }

        out.write(&format!(
            "    <span class=\"page-number\">Page {} of {}</span>\n",
            page, pages
        ))?;

        if let Some(next_page) = next {
            out.write(&format!(
                "    <a class=\"older-posts\" href=\"/page/{}/\">Older Posts <span aria-hidden=\"true\">&rarr;</span></a>\n",
                next_page
            ))?;
        }

        out.write("</nav>\n")?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_pagination_helper_default() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("pagination", Box::new(pagination_helper));

        let data = json!({
            "pagination": {
                "page": 2,
                "pages": 3,
                "prev": 1,
                "next": 3,
                "total": 30,
                "limit": 10
            }
        });

        let output = hbs.render_template("{{pagination}}", &data).unwrap();
        assert!(output.contains("<nav class=\"pagination\">"));
        assert!(output.contains("Page 2 of 3"));
        assert!(output.contains(" Newer Posts"));
        assert!(output.contains("Older Posts "));
    }
}
