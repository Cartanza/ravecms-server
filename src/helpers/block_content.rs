use handlebars::{Context, Helper, HelperResult, Output, RenderContext, Renderable, StringOutput};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    pub static BLOCKS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

pub fn clear_blocks() {
    BLOCKS.with(|b| b.borrow_mut().clear());
}

pub fn get_blocks() -> HashMap<String, String> {
    BLOCKS.with(|b| b.borrow().clone())
}

// {{{block "name"}}}
pub fn block_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let name = h.param(0)
        .and_then(|v| v.value().as_str())
        .ok_or_else(|| handlebars::RenderErrorReason::Other("block helper requires a name".into()))?;

    // Ensure it exists in the map so it gets replaced with at least an empty string
    BLOCKS.with(|blocks| {
        blocks.borrow_mut().entry(name.to_string()).or_insert_with(String::new);
    });

    // Output a unique placeholder string that we will replace after render
    out.write(&format!("<!-- __BLOCK_{}__ -->", name))?;
    Ok(())
}

// {{#contentFor "name"}}...{{/contentFor}}
pub fn content_for_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    _: &mut dyn Output,
) -> HelperResult {
    let name = h.param(0)
        .and_then(|v| v.value().as_str())
        .ok_or_else(|| handlebars::RenderErrorReason::Other("contentFor helper requires a name".into()))?;

    if let Some(template) = h.template() {
        let mut block_output = StringOutput::new();
        template.render(r, ctx, rc, &mut block_output)?;
        let content = block_output.into_string()?;

        BLOCKS.with(|blocks| {
            let mut b = blocks.borrow_mut();
            b.entry(name.to_string())
                .and_modify(|existing| existing.push_str(&content))
                .or_insert(content);
        });
    }

    Ok(())
}
