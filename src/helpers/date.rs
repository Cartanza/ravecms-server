//! Handlebars helper for date formatting.
//! Parses date strings and formats them according to Moment.js-like format tokens.
//! Supports custom format strings and falls back to post's published_at.
//!
//! Usage: `{{date}}` or `{{date format="MMMM YYYY"}}`

use chrono::NaiveDateTime;
use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn date_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    // 1. Determine the date string/value to use
    let date_val = if let Some(param) = h.param(0) {
        let val = param.value();
        if val.is_object() {
            val.get("published_at")
                .or_else(|| val.get("created_at"))
                .or_else(|| val.get("updated_at"))
                .unwrap_or(val)
        } else {
            val
        }
    } else {
        // Try global post published_at as fallback
        ctx.data()
            .get("post")
            .and_then(|p| p.get("published_at"))
            .unwrap_or(&serde_json::Value::Null)
    };

    let date_str = if let Some(s) = date_val.as_str() {
        s.to_string()
    } else if date_val.is_null() {
        // If no date found, default to current local time (useful for footer copyright)
        chrono::Local::now()
            .naive_local()
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string()
    } else {
        // Fallback for cases where it might be a number or something else
        date_val.to_string()
    };

    // Parse the date (NaiveDateTime usually from SQLx)
    // Format is likely ISO 8601ish or what serde_json outputs
    // 2023-01-01T00:00:00...
    let parsed_date = NaiveDateTime::parse_from_str(&date_str, "%Y-%m-%dT%H:%M:%S%.f")
        .or_else(|_| NaiveDateTime::parse_from_str(&date_str, "%Y-%m-%dT%H:%M:%S"));

    if let Ok(dt) = parsed_date {
        let format_template = h
            .hash_get("format")
            .and_then(|v| v.value().as_str())
            .map(|s| s.trim())
            .unwrap_or("DD MMM YYYY"); // Default "ll"ish

        // Convert simplistic Moment.js tokens to Chrono tokens
        // Order matters: longer tokens first (e.g., MMMM before MM)
        let chrono_fmt = format_template
            .replace("YYYY", "%Y")
            .replace("YY", "%y")
            .replace("MMMM", "%B")
            .replace("MMM", "%b")
            .replace("MM", "%m")
            // D in Moment is day of month (1-31). Chrono %e is space-padded ( 1-31).
            .replace("DD", "%d")
            .replace("D", "%e")
            .replace("HH", "%H")
            .replace("hh", "%I")
            .replace("h", "%l")
            .replace("mm", "%M")
            .replace("ss", "%S")
            .replace("A", "%p")
            .replace("a", "%P");

        let result = dt.format(&chrono_fmt).to_string();
        out.write(&result)?;
    } else {
        // If parsing failed, maybe just output the raw string (safest fallback)
        out.write(&date_str)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_date_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("date", Box::new(date_helper));

        // ISO format date
        let data = json!({
            "post": {
                "published_at": "2023-12-25T10:00:00"
            }
        });

        // Default format
        assert_eq!(
            hbs.render_template("{{date}}", &data).unwrap(), "25 Dec 2023"
        );

        // Custom format
        assert_eq!(
            hbs.render_template("{{date format=\"YYYY-MM-DD\"}}", &data)
                .unwrap(), "2023-12-25"
        );

        // Specific parameter
        assert_eq!(
            hbs.render_template("{{date \"2024-01-01T12:00:00\" format=\"MMM D, YYYY\"}}", &json!({}))
                .unwrap(), "Jan  1, 2024"
        );

        // Object parameter
        let data_obj = json!({"item": {"published_at": "2025-05-20T00:00:00"}});
        assert_eq!(
            hbs.render_template("{{date item format=\"MMMM YYYY\"}}", &data_obj)
                .unwrap(),
            "May 2025"
        );
    }
}
