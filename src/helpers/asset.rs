//! Handlebars helper for generating asset URLs.
//! Constructs full asset URLs by combining GHOST_URL environment variable
//! with the provided asset path.
//!
//! Usage: `{{asset "css/screen.css"}}`
//! Output: `https://example.com/assets/css/screen.css`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn asset_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let asset_path = h.param(0).ok_or_else(|| {
        handlebars::RenderErrorReason::Other("asset helper requires an asset path parameter".into())
    })?;

    let path_value = asset_path.value();

    if path_value.is_null() {
        return Ok(());
    }

    let path_str = path_value.as_str().ok_or_else(|| {
        handlebars::RenderErrorReason::Other("asset parameter must be a string".into())
    })?;

    if path_str.is_empty() {
        return Ok(());
    }

    let ghost_url = crate::helpers::get_site_url();
    let is_dev = crate::helpers::is_dev();

    let version = if is_dev {
        chrono::Utc::now().timestamp().to_string()
    } else {
        env!("CARGO_PKG_VERSION").to_string()
    };

    let asset_url = format!(
        "{}/assets/{}?v={}",
        ghost_url.trim_end_matches('/'),
        path_str.trim_start_matches('/'),
        version
    );

    out.write(&asset_url)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;
    use std::env;

    #[test]
    fn test_asset_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("asset", Box::new(asset_helper));

        env::set_var("GHOST_URL", "https://example.com");
        env::set_var("APP_ENV", "production");

        let version = env!("CARGO_PKG_VERSION");
        let data = json!({});
        assert_eq!(
            hbs.render_template("{{asset \"css/screen.css\"}}", &data)
                .unwrap(), format!("https://example.com/assets/css/screen.css?v={}", version)
        );
        assert_eq!(
            hbs.render_template("{{asset \"/js/main.js\"}}", &data)
                .unwrap(), format!("https://example.com/assets/js/main.js?v={}", version)
        );
        // Clean up
        env::remove_var("APP_ENV");
    }
}
