//! Handlebars helper for generating post excerpts.
//! Truncates text by word count (default 50) or character count.
//! Falls back to custom_excerpt field if available.
//!
//! Usage: `{{excerpt}}` or `{{excerpt words="20"}}` or `{{excerpt characters="100"}}`


use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn excerpt_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let custom_excerpt = ctx.data().get("custom_excerpt").and_then(|v| v.as_str());
    let meta_description = ctx.data().get("meta_description").and_then(|v| v.as_str());
    let auto_excerpt = ctx.data().get("excerpt").and_then(|v| v.as_str());

    let excerpt_text = custom_excerpt
        .or(meta_description)
        .or(auto_excerpt)
        .unwrap_or("");

    let parse_usize = |val: &serde_json::Value| -> Option<usize> {
        val.as_u64().map(|u| u as usize).or_else(|| {
            val.as_str()
                .and_then(|s| s.trim().parse::<usize>().ok())
        })
    };

    let words = h.hash_get("words").map(|v| v.value()).and_then(parse_usize);
    let characters = h.hash_get("characters").map(|v| v.value()).and_then(parse_usize);

    let is_custom = custom_excerpt.is_some() || meta_description.is_some();

    let result = if let Some(char_limit) = characters {
        if excerpt_text.chars().count() > char_limit {
            let chars = excerpt_text.chars();
            let truncated: String = chars.take(char_limit).collect();
            truncated + "..."
        } else {
            excerpt_text.to_string()
        }
    } else if let Some(word_limit) = words {
        let words_vec: Vec<&str> = excerpt_text.split_whitespace().collect();
        if words_vec.len() > word_limit {
            words_vec[..word_limit].join(" ") + "..."
        } else {
            excerpt_text.to_string()
        }
    } else if is_custom {
        // Ghost behavior: If it is a custom excerpt, don't truncate by default
        excerpt_text.to_string()
    } else {
        // Default truncation for auto-generated excerpts
        let word_limit = 50;
        let words_vec: Vec<&str> = excerpt_text.split_whitespace().collect();
        if words_vec.len() > word_limit {
            words_vec[..word_limit].join(" ") + "..."
        } else {
            excerpt_text.to_string()
        }
    };

    out.write(&result)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_excerpt_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("excerpt", Box::new(excerpt_helper));

        let data = json!({
            "custom_excerpt": "This is a custom excerpt that should not be truncated by default even if it is long."
        });

        // Custom excerpt: No truncation by default
        assert_eq!(
            hbs.render_template("{{excerpt}}", &data).unwrap(), "This is a custom excerpt that should not be truncated by default even if it is long."
        );

        // Word limit (explicit)
        assert_eq!(
            hbs.render_template("{{excerpt words=\"3\"}}", &data)
                .unwrap(), "This is a..."
        );
        
        // Character limit (explicit, numeric)
        assert_eq!(
            hbs.render_template("{{excerpt characters=10}}", &data)
                .unwrap(), "This is a ..."
        );

        // Meta description fallback
        let data_meta = json!({
            "meta_description": "Meta description content"
        });
        assert_eq!(
            hbs.render_template("{{excerpt}}", &data_meta).unwrap(), "Meta description content"
        );
    }

    #[test]
    fn test_excerpt_fallback() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("excerpt", Box::new(excerpt_helper));

        let data = json!({
            "excerpt": "This is an auto excerpt. It should be truncated by default because it is an automated ones and not a custom one provided by user."
        });

        // Auto excerpt: Default truncation at 50 words (here shorter, so no truncation)
        assert_eq!(
            hbs.render_template("{{excerpt}}", &data).unwrap(), "This is an auto excerpt. It should be truncated by default because it is an automated ones and not a custom one provided by user."
        );

        // Auto excerpt: Truncation at 3 words
        assert_eq!(
            hbs.render_template("{{excerpt words=3}}", &data).unwrap(), "This is an..."
        );
    }
}
