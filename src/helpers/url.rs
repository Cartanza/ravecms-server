//! Handlebars helper for generating URLs from context data.
//! Retrieves URL/slug from post, page, or relativeUrl context.
//! Supports absolute URL generation and encodes special characters.
//!
//! Usage: `{{url}}` or `{{url absolute="true"}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn url_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let absolute = h
        .hash_get("absolute")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .map(|s| s != "false")
        .unwrap_or(false);

    let site_url = ctx
        .data()
        .get("site")
        .and_then(|s| s.as_object())
        .and_then(|s| s.get("url"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let temp_context = rc.context();
    let current_data = temp_context
        .as_ref()
        .map(|c| c.data())
        .unwrap_or_else(|| ctx.data());

    let output_url = if let Some(url_str) = current_data
        .get("url")
        .and_then(|v: &serde_json::Value| v.as_str())
    {
        url_str.to_string()
    } else if let Some(slug_str) = current_data
        .get("slug")
        .and_then(|v: &serde_json::Value| v.as_str())
    {
        format!("/{}", slug_str)
    } else if let Some(post_obj) = ctx.data().get("post").and_then(|v| v.as_object()) {
        let slug = post_obj.get("slug").and_then(|v| v.as_str()).unwrap_or("");
        format!("/{}", slug)
    } else {
        ctx.data()
            .get("relativeUrl")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };

    let final_url = if absolute && !output_url.starts_with("http") {
        let site = site_url.trim_end_matches('/');
        format!("{}{}", site, output_url)
    } else {
        output_url
    };

    match encode_url(&final_url) {
        Ok(encoded) => {
            out.write(&encoded)?;
            Ok(())
        }
        Err(_) => {
            out.write("")?;
            Ok(())
        }
    }
}

fn encode_url(url: &str) -> Result<String, std::fmt::Error> {
    let mut result = String::new();
    let chars: Vec<char> = url.chars().collect();
    let len = chars.len();

    let mut i = 0;
    while i < len {
        match chars[i] {
            '[' => result.push_str("%5B"),
            ']' => result.push_str("%5D"),
            '%' => {
                if i + 2 < len {
                    let p1 = chars[i + 1];
                    let p2 = chars[i + 2];
                    if p1.is_ascii_hexdigit() && p2.is_ascii_hexdigit() {
                        result.push('%');
                        i += 1;
                        continue;
                    }
                }
                result.push_str("%25")
            }
            c => result.push(c),
        }
        i += 1;
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_url_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("url", Box::new(url_helper));

        // Post URL
        let data1 = json!({
            "post": { "slug": "my-post" }
        });
        assert_eq!(hbs.render_template("{{url}}", &data1).unwrap(), "/my-post");

        // Absolute URL
        let data2 = json!({
            "site": { "url": "https://example.com" }, "post": { "slug": "my-post" }
        });
        assert_eq!(
            hbs.render_template("{{url absolute=\"true\"}}", &data2)
                .unwrap(),
            "https://example.com/my-post"
        );

        // Global relativeUrl
        let data3 = json!({ "relativeUrl": "/page/" });
        assert_eq!(hbs.render_template("{{url}}", &data3).unwrap(), "/page/");

        // Encoding
        assert_eq!(
            hbs.render_template("{{url \"/path with [brackets]\"}}", &json!({"relativeUrl": "/path with [brackets]"})
            )
            .unwrap(), "/path with %5Bbrackets%5D"
        );
    }
}
