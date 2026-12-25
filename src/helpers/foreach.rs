//! Handlebars helper for iterating over arrays with extended metadata.
//! Similar to #each but provides additional variables: @index, @number, @first, @last, @even, @odd.
//! Supports from/limit pagination and block parameters.
//!
//! Usage: `{{#foreach posts}}...{{/foreach}}`

use handlebars::{BlockContext, Context, Helper, HelperResult, Output, RenderContext, Renderable};

pub fn foreach_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let param = h.param(0).ok_or_else(|| {
        handlebars::RenderErrorReason::Other("foreach helper requires a parameter".into())
    })?;

    let from = h
        .hash_get("from")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1);

    let limit = h
        .hash_get("limit")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .and_then(|s| s.parse::<usize>().ok());

    let array = match param.value() {
        serde_json::Value::Array(arr) => {
            let start = from.saturating_sub(1).min(arr.len());
            let end = match limit {
                Some(l) => (start + l).min(arr.len()),
                None => arr.len(),
            };
            &arr[start..end]
        }
        _ => {
            // If it's not an array, just skip rendering the block (similar to {{#each}} in JS)
            return Ok(());
        }
    };

    if array.is_empty() {
        if let Some(else_template) = h.inverse() {
            else_template.render(r, ctx, rc, out)?;
        }
        return Ok(());
    }

    let total = array.len();
    let block_param_pair = h.block_param_pair();
    let block_param_single = if block_param_pair.is_none() {
        h.block_param()
    } else {
        None
    };

    for (i, value) in array.iter().enumerate() {
        let mut block = BlockContext::new();

        if let Some((item_var, index_var)) = block_param_pair {
            let mut base_map = value
                .as_object()
                .cloned()
                .unwrap_or_else(serde_json::Map::new);
            base_map.insert(item_var.to_string(), value.clone());
            base_map.insert(index_var.to_string(), serde_json::Value::from(i));
            block.set_base_value(serde_json::Value::Object(base_map));

            block.set_local_var(item_var, value.clone());
            block.set_local_var(index_var, serde_json::Value::from(i));
        } else if let Some(item_var) = block_param_single {
            let mut base_map = value
                .as_object()
                .cloned()
                .unwrap_or_else(serde_json::Map::new);
            base_map.insert(item_var.to_string(), value.clone());
            block.set_base_value(serde_json::Value::Object(base_map));

            block.set_local_var(item_var, value.clone());
        } else {
            // Common path (`{{#foreach posts}}`): avoid extra Map wrapper/clones
            block.set_base_value(value.clone());
        }

        // Add standard Handlebars/Ghost iteration variables as local vars (@index, @first, etc.)
        block.set_local_var("index", serde_json::Value::from(i));
        block.set_local_var("number", serde_json::Value::from(i + 1));
        block.set_local_var("first", serde_json::Value::Bool(i == 0));
        block.set_local_var("last", serde_json::Value::Bool(i == total - 1));
        block.set_local_var("even", serde_json::Value::Bool(i % 2 == 0));
        block.set_local_var("odd", serde_json::Value::Bool(i % 2 != 0));

        rc.push_block(block);
        if let Some(template) = h.template() {
            template.render(r, ctx, rc, out)?;
        }
        rc.pop_block();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_foreach_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("foreach", Box::new(foreach_helper));

        let data = json!({
            "items": [
                { "name": "A" },
                { "name": "B" },
                { "name": "C" }
            ]
        });

        // Basic iteration
        assert_eq!(
            hbs.render_template("{{#foreach items}}{{name}}{{/foreach}}", &data)
                .unwrap(), "ABC"
        );

        // Iteration with index
        assert_eq!(
            hbs.render_template("{{#foreach items}}{{@index}}:{{name}} {{/foreach}}", &data)
                .unwrap(), "0:A 1:B 2:C "
        );

        // first/last helpers
        assert_eq!(hbs.render_template("{{#foreach items}}{{#if @first}}FIRST:{{/if}}{{name}}{{#if @last}}:LAST{{/if}} {{/foreach}}", &data).unwrap(), "FIRST:A B C:LAST ");

        // limit
        assert_eq!(
            hbs.render_template("{{#foreach items limit=\"2\"}}{{name}}{{/foreach}}", &data)
                .unwrap(), "AB"
        );

        // from (1-indexed start)
        assert_eq!(
            hbs.render_template("{{#foreach items from=\"2\"}}{{name}}{{/foreach}}", &data)
                .unwrap(), "BC"
        );

        // else block
        assert_eq!(
            hbs.render_template(
                "{{#foreach empty_list}}A{{else}}EMPTY{{/foreach}}", &json!({"empty_list": []})
            )
            .unwrap(), "EMPTY"
        );
    }
}
