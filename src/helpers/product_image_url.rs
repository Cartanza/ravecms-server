use handlebars::{Context, Helper, HelperResult, Output, RenderContext, RenderErrorReason};

pub fn product_image_url_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let param = h.param(0).ok_or_else(|| {
        RenderErrorReason::Other("product_image_url helper requires an image path parameter".into())
    })?;

    let src = param.value().as_str().unwrap_or("").trim();
    
    if src.is_empty() {
        return Ok(());
    }

    if src.starts_with("http://") || src.starts_with("https://") || src.starts_with("//") {
        out.write(src)?;
    } else if src.contains("://") {
        // Fallback for any absolute URL containing a protocol
        out.write(src)?;
    } else if src.starts_with('/') {
        out.write(src)?;
    } else {
        out.write("/content/images/products/")?;
        out.write(src)?;
    }

    Ok(())
}
