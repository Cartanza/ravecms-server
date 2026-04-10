//! Handlebars helper for calculating and displaying reading time.
//! Estimates reading time based on word count (275 wpm) and adds time for images.
//! Supports customizable minute/minutes format strings.
//!
//! Usage: `{{reading_time}}` or `{{reading_time minute="1 min read" minutes="% min read"}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn calculate_reading_time(text: &str, image_count: usize) -> usize {
    let word_count = text.split_whitespace().count();
    let words_per_minute = 275;

    // Calculate total seconds
    let mut total_seconds = (word_count as f64 / words_per_minute as f64) * 60.0;

    // Add image time: 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, then 3 for the rest
    for i in 0..image_count {
        let seconds = if i < 10 { 12 - i } else { 3 };
        total_seconds += seconds as f64;
    }

    if total_seconds > 0.0 {
        let mins = (total_seconds / 60.0).ceil() as usize;
        if mins == 0 && word_count > 0 {
            1
        } else {
            mins
        }
    } else {
        0
    }
}

pub fn reading_time_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    // Attempt to find plaintext in the 'post' object at root
    // This supports usage like {{reading_time}} in post.hbs
    let mut text_opt = None;

    if let Some(post) = ctx.data().get("post") {
        if let Some(pt) = post.get("plaintext").and_then(|v| v.as_str()) {
            text_opt = Some(pt);
        } else if let Some(html) = post.get("html").and_then(|v| v.as_str()) {
            // Very basic fallback if plaintext is missing but HTML is there
            text_opt = Some(html);
        }
    }

    let text = match text_opt {
        Some(t) => t,
        None => return Ok(()), // No text, no output
    };

    let image_count = text.matches("<img").count();
    let minutes = calculate_reading_time(text, image_count);

    if minutes == 0 {
        return Ok(());
    }

    // Get format strings from valid options or defaults
    let minute_str = h
        .hash_get("minute")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .unwrap_or("1 min read");
    let minutes_str = h
        .hash_get("minutes")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .unwrap_or("% min read");

    let result = if minutes <= 1 {
        minute_str.to_string()
    } else {
        minutes_str.replace("%", &minutes.to_string())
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
    fn test_reading_time_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("reading_time", Box::new(reading_time_helper));

        // 1 min read
        let data1 = json!({
            "post": {
                "plaintext": "word ".repeat(100)
            }
        });
        assert_eq!(calculate_reading_time(&"word ".repeat(100), 0), 1);
        assert_eq!(
            hbs.render_template("{{reading_time}}", &data1).unwrap(), "1 min read"
        );

        // More than 1 min
        let data2 = json!({
            "post": {
                "plaintext": "word ".repeat(1000)
            }
        });
        // 1000 / 275 = 3.63 -> 4 mins
        assert_eq!(calculate_reading_time(&"word ".repeat(1000), 0), 4);
        assert_eq!(
            hbs.render_template("{{reading_time}}", &data2).unwrap(), "4 min read"
        );

        // Custom format
        assert_eq!(
            hbs.render_template("{{reading_time minute=\"Quick\" minutes=\"% mins\"}}", &data1
            )
            .unwrap(), "Quick"
        );
        assert_eq!(
            hbs.render_template(
                "{{reading_time minute=\"Quick\" minutes=\"% mins\"}}",
                &data2
            )
            .unwrap(),
            "4 mins"
        );
    }
}
