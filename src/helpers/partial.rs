//! Handlebars helper for rendering partial templates.
//! Loads and renders a registered Handlebars partial by name.
//!
//! Usage: `{{partial "my-partial"}}`

use crate::models::HBS;
use handlebars::{Context, Helper, HelperResult, Output, RenderContext};
use std::rw::RwLock;
use std::sync::Arc;

pub fn partial_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
    hbs_arc: &Arc<RwLock<Hbs>>,
) -> HelperResult {
    if let Some(template_name) = h.params().get(0).and_then(|p| p.value().as_str()) {
        let hbs = hbs_arc.read();
        if let Some(template) = hbs.get_template(template_name) {
            let rendered = template.render(&serde_json::json!({}))?;
            out.write(&rendered)?;
        }
    }
    Ok(())
}
