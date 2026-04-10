//! Handlebars inner helper for limiting array elements.
//! Returns a new array with only the first N elements.
//! Used as inner helper: `{{#each (limit array 5)}}...{{/each}}`
//!
//! Usage: `(limit array 5)`

use handlebars::{
    Context, Handlebars, Helper, HelperDef, RenderContext, RenderErrorReason, ScopedJson,
};
use serde_json::Value;

pub struct LimitHelper;

impl HelperDef for LimitHelper {
    fn call_inner<'reg: 'rc, 'rc>(
        &self,
        h: &Helper<'rc>,
        _: &'reg Handlebars<'reg>,
        _: &'rc Context,
        _: &mut RenderContext<'reg, 'rc>,
    ) -> Result<ScopedJson<'rc>, handlebars::RenderError> {
        let list = h
            .param(0)
            .and_then(|v| v.value().as_array())
            .ok_or_else(|| {
                handlebars::RenderError::from(RenderErrorReason::Other(
                    "Param 0 should be an array".to_string(),
                ))
            })?;
        let limit = h.param(1).and_then(|v| v.value().as_u64()).ok_or_else(|| {
            handlebars::RenderError::from(RenderErrorReason::Other(
                "Param 1 should be a number".to_string(),
            ))
        })? as usize;

        let limited: Vec<_> = list.iter().take(limit).cloned().collect();
        Ok(ScopedJson::Derived(Value::Array(limited)))
    }
}
