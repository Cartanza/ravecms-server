use handlebars::{Context, Helper, HelperResult, Output, RenderContext, RenderErrorReason};

pub fn starts_with_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let target = h.param(0).ok_or_else(|| {
        RenderErrorReason::Other("starts_with helper requires a target string parameter".into())
    })?;
    let prefix = h.param(1).ok_or_else(|| {
        RenderErrorReason::Other("starts_with helper requires a prefix string parameter".into())
    })?;

    let target_str = target.value().as_str().unwrap_or("");
    let prefix_str = prefix.value().as_str().unwrap_or("");

    if target_str.starts_with(prefix_str) {
        out.write("true")?;
    }

    Ok(())
}
