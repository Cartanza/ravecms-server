//! Handlebars helper for serializing values to JSON string.
//! Converts any Handlebars value to its JSON representation.
//!
//! Usage: `{{to_json value}}`

use handlebars::{Context, Handlebars, Helper, HelperResult, Output, RenderContext};

pub fn to_json_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _r: &'reg Handlebars<'reg>,
    _ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let param = h.param(0).ok_or(handlebars::RenderErrorReason::Other(
        "json helper requires at least 1 parameter".into(),
    ))?;
    let value = param.value();
    let json_str = serde_json::to_string(value).map_err(|e| {
        handlebars::RenderErrorReason::Other(format!("Failed to serialize to JSON: {}", e))
    })?;
    out.write(&json_str)?;
    Ok(())
}
