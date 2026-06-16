//! Handlebars helper for generating paginated URLs.
//! Usage: `{{page_url 2}}` or `{{page_url next}}` or `{{page_url prev}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn page_url_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let page_num = h
        .param(0)
        .and_then(|v| v.value().as_i64())
        .or_else(|| {
            // If it's a string, try to parse it
            h.param(0)
                .and_then(|v| v.value().as_str())
                .and_then(|s| s.parse::<i64>().ok())
        });

    if page_num.is_none() {
        // If no valid page number, just return empty or current URL
        return Ok(());
    }

    let page = page_num.unwrap();
    
    // Get the base relative URL from the context
    let relative_url = ctx
        .data()
        .get("relativeUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("/");

    // Ghost's pagination logic:
    // If page is 1, it's just the base URL (without /page/1/)
    // Otherwise, it's base_url/page/:num/
    
    let base_path = if relative_url.contains("/page/") {
        // Strip existing page part
        relative_url.split("/page/").next().unwrap_or("/")
    } else {
        relative_url
    }.trim_end_matches('/');

    let final_url = if page <= 1 {
        if base_path.is_empty() { "/" .to_string() } else { base_path.to_string() }
    } else {
        format!("{}/page/{}/", base_path, page)
    };

    out.write(&final_url)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_page_url_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("page_url", Box::new(page_url_helper));

        // Test page 1
        let data1 = json!({ "relativeUrl": "/" });
        assert_eq!(hbs.render_template("{{page_url 1}}", &data1).unwrap(), "/");

        // Test page 2
        assert_eq!(hbs.render_template("{{page_url 2}}", &data1).unwrap(), "/page/2/");

        // Test tag page
        let data2 = json!({ "relativeUrl": "/tag/getting-started/" });
        assert_eq!(hbs.render_template("{{page_url 2}}", &data2).unwrap(), "/tag/getting-started/page/2/");

        // Test from within a paginated page
        let data3 = json!({ "relativeUrl": "/tag/getting-started/page/2/" });
        assert_eq!(hbs.render_template("{{page_url 3}}", &data3).unwrap(), "/tag/getting-started/page/3/");
        assert_eq!(hbs.render_template("{{page_url 1}}", &data3).unwrap(), "/tag/getting-started");
    }
}
