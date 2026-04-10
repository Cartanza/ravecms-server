use handlebars::{Helper, HelperResult, Output};

pub fn encode_helper(
    h: &Helper,
    _: &handlebars::Handlebars,
    _: &handlebars::Context,
    _: &mut handlebars::RenderContext,
    out: &mut dyn Output,
) -> HelperResult {
    let param = h
        .param(0)
        .ok_or_else(|| handlebars::RenderErrorReason::Other("Param not found for helper \"encode\"".into()))?;

    let value = if let Some(text) = param.value().as_str() {
        text.to_string()
    } else {
        param.value().to_string()
    };

    let encoded = urlencoding::encode(&value);
    out.write(encoded.as_ref())?;

    Ok(())
}
