//! Handlebars helper for processing image URLs.
//! Handles __GHOST_URL__ token replacement and supports absolute/relative URL options.
//! Note: Image resizing (size/format parameters) is prepared but not fully implemented.
//!
//! Usage: `{{img_url image}}` or `{{img_url image absolute="true"}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext, RenderErrorReason};
use std::env;

pub fn img_url_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    // 1. Get the requested image URL (first parameter)
    let param = h.param(0).ok_or_else(|| {
        RenderErrorReason::Other("img_url helper requires an image URL parameter".into())
    })?;

    let url_value = param.value();

    if url_value.is_null() {
        return Ok(());
    }

    if url_value.is_object() || url_value.is_array() {
        return Ok(());
    }

    let raw_url = match url_value.as_str() {
        Some(s) => s,
        None => return Ok(()),
    };

    if raw_url.is_empty() {
        return Ok(());
    }

    // 2. Parse options
    let absolute_requested = h
        .hash_get("absolute")
        .and_then(|v| v.value().as_str())
        .map(|s| s == "true")
        .unwrap_or(false);

    let _size = h
        .hash_get("size")
        .and_then(|v| v.value().as_str())
        .unwrap_or("original");
    let _format = h
        .hash_get("format")
        .and_then(|v| v.value().as_str())
        .unwrap_or("webp");

    // 3. Process URL
    let ghost_url = env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let base_url = ghost_url.trim_end_matches('/');

    // First replace internal token
    let mut final_url = raw_url.replace("__GHOST_URL__", base_url);

    // Detect internal image
    let is_internal = final_url.contains("/content/images/");

    // Inject size and format for internal images if requested
    if is_internal {
        let size_str = match _size {
            "xs" => Some("w160"),
            "s" => Some("w320"),
            "m" => Some("w600"),
            "l" => Some("w1000"),
            "xl" => Some("w1600"),
            other if other.starts_with('w') => Some(other),
            _ => None,
        };

        if size_str.is_some() || h.hash_get("format").is_some() {
            if let Some(pos) = final_url.find("/content/images/") {
                let prefix = &final_url[..pos + "/content/images/".len()];
                let suffix = &final_url[pos + "/content/images/".len()..];

                let mut middle = String::new();
                if let Some(s) = size_str {
                    middle.push_str(&format!("size/{}/", s));
                }
                if let Some(f) = h.hash_get("format").and_then(|v| v.value().as_str()) {
                    middle.push_str(&format!("format/{}/", f));
                }

                final_url = format!("{}{}{}", prefix, middle, suffix);
            }
        }
    }
    if absolute_requested {
        // Enforce absolute
        if let Some(pos) = final_url.find("/content/images/") {
            final_url = format!("{}{}", base_url, &final_url[pos..]);
        } else if !final_url.starts_with("http://") && !final_url.starts_with("https://") {
            final_url = format!("{}/{}", base_url, final_url.trim_start_matches('/'));
        }
    } else {
        // Enforce relative (default behavior for internal images in output)
        // If it contains /content/images/, extract relative path from /content/images/
        if let Some(pos) = final_url.find("/content/images/") {
            final_url = final_url[pos..].to_string();
        } else if final_url.starts_with(base_url) {
            final_url = final_url[base_url.len()..].to_string();
            if final_url.is_empty() {
                final_url = "/".to_string();
            }
        }
    }

    out.write(&final_url)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_img_url_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("img_url", Box::new(img_url_helper));

        // Basic URL
        let data = json!({});
        assert_eq!(
            hbs.render_template("{{img_url \"/content/images/site.png\"}}", &data)
                .unwrap(), "/content/images/site.png"
        );

        // Ghost URL token replaced but made relative by default
        env::set_var("GHOST_URL", "https://example.com");
        assert_eq!(
            hbs.render_template(
                "{{img_url \"__GHOST_URL__/content/images/site.png\"}}", &data
            )
            .unwrap(),
            "/content/images/site.png"
        );

        // Explicit absolute
        assert_eq!(
            hbs.render_template("{{img_url \"/content/images/site.png\" absolute=\"true\"}}", &data
            )
            .unwrap(), "https://example.com/content/images/site.png"
        );

        // Size injection
        assert_eq!(
            hbs.render_template("{{img_url \"/content/images/photo.jpg\" size=\"m\"}}", &data
            )
            .unwrap(), "/content/images/size/w600/photo.jpg"
        );

        // Size alias xs -> w160
        assert_eq!(
            hbs.render_template("{{img_url \"/content/images/photo.jpg\" size=\"xs\"}}", &data
            )
            .unwrap(), "/content/images/size/w160/photo.jpg"
        );

        // Format injection
        assert_eq!(
            hbs.render_template("{{img_url \"/content/images/photo.jpg\" format=\"webp\"}}", &data
            )
            .unwrap(), "/content/images/format/webp/photo.jpg"
        );

        // Size + Format
        assert_eq!(
            hbs.render_template(
                "{{img_url \"/content/images/photo.jpg\" size=\"s\" format=\"webp\"}}",
                &data
            )
            .unwrap(),
            "/content/images/size/w320/format/webp/photo.jpg"
        );
    }
}
