//! Handlebars helper for retrieving site settings.
//! Looks up setting values from settings, all_settings, or context.
//! Supports __GHOST_URL__ token replacement in string values.
//!
//! Usage: `{{setting "key"}}` or `{{setting "key" "default_value"}}`

use handlebars::{Context, Handlebars, Helper, HelperResult, JsonValue, Output, RenderContext};

pub fn setting_helper(
    h: &Helper,
    _: &Handlebars,
    ctx: &Context,
    _: &mut RenderContext,
    out: &mut dyn Output,
) -> HelperResult {
    let key = h.param(0).and_then(|v| v.value().as_str()).unwrap_or("");
    let default = h
        .param(1)
        .map(|v| v.value().clone())
        .unwrap_or(JsonValue::Null);

    // Try finding in "settings", "all_settings", "site_settings", or directly in context
    let settings_source = ctx
        .data()
        .get("settings")
        .or_else(|| ctx.data().get("all_settings"))
        .or_else(|| ctx.data().get("site_settings"))
        .or_else(|| ctx.data().get(key));

    let value = match settings_source {
        Some(s) if s.is_object() => s.get(key).cloned(),
        Some(s) if s.is_array() => {
            // Handle site_settings as array of {key, value} objects
            if let Some(arr) = s.as_array() {
                for item in arr {
                    if let Some(item_obj) = item.as_object() {
                        if let Some(item_key) = item_obj.get("key") {
                            if item_key.as_str() == Some(key) {
                                if let Some(val) = item_obj.get("value") {
                                    return write_value(val, &default, out);
                                }
                            }
                        }
                    }
                }
            }
            None
        }
        Some(s) => Some(s.clone()),
        None => None,
    };

    write_value(&value.unwrap_or(JsonValue::Null), &default, out)
}

fn write_value(val: &JsonValue, default: &JsonValue, out: &mut dyn Output) -> HelperResult {
    if let Some(val_str) = val.as_str() {
        if val_str.contains("__GHOST_URL__") {
            let ghost_url =
                std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
            let base_url = ghost_url.trim_end_matches('/');
            let replaced = val_str.replace("__GHOST_URL__", base_url);
            out.write(&replaced)?;
        } else {
            out.write(val_str)?;
        }
        return Ok(());
    }

    if !val.is_null() {
        out.write(&val.to_string())?;
        return Ok(());
    }

    // Fallback to default
    if let Some(s) = default.as_str() {
        out.write(s)?;
    } else if !default.is_null() {
        out.write(&default.to_string())?;
    }

    Ok(())
}
