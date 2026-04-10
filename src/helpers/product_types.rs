//! Handlebars helpers for product type and vendor lookups.
//! product_types_by_id_helper: Finds product type title by ID.
//! product_vendors_by_id_helper: Finds vendor title by ID.
//!
//! Usage: `{{product_types_by_id type_id}}` or `{{product_vendors_by_id vendor_id}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext, RenderErrorReason};

pub fn product_types_by_id_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let param = h.param(0);
    let product_types = h.param(1);

    let product_types_id = if let Some(v) = param {
        v.value().as_str().unwrap_or("").to_string()
    } else {
        return Err(handlebars::RenderError::from(RenderErrorReason::Other(
            "Helper 'product_types_by_id' requires a parameter".to_string(),
        )));
    };

    let product_types_value = if let Some(v) = product_types {
        v.value().clone()
    } else {
        ctx.data()
            .get("product_types")
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    };

    if !product_types_id.is_empty() && !product_types_value.is_null() {
        if let Some(types) = product_types_value.as_array() {
            for t in types {
                if let Some(id) = t.get("id").and_then(|v| v.as_str()) {
                    if id == product_types_id {
                        if let Some(title) = t.get("title").and_then(|v| v.as_str()) {
                            out.write(title)?;
                            return Ok(());
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

pub fn product_vendors_by_id_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let param = h.param(0);
    let product_vendors = h.param(1);

    let product_vendors_id = if let Some(v) = param {
        v.value().as_str().unwrap_or("").to_string()
    } else {
        return Err(handlebars::RenderError::from(RenderErrorReason::Other(
            "Helper 'product_vendors_by_id' requires a parameter".to_string(),
        )));
    };

    let product_vendors_value = if let Some(v) = product_vendors {
        v.value().clone()
    } else {
        ctx.data()
            .get("product_vendors")
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    };

    if !product_vendors_id.is_empty() && !product_vendors_value.is_null() {
        if let Some(vendors) = product_vendors_value.as_array() {
            for v in vendors {
                if let Some(id) = v.get("id").and_then(|v| v.as_str()) {
                    if id == product_vendors_id {
                        if let Some(title) = v.get("title").and_then(|v| v.as_str()) {
                            out.write(title)?;
                            return Ok(());
                        }
                    }
                }
            }
        }
    }

    Ok(())
}
