pub fn generate_id(text: &str) -> String {
    let slug = slugify(text);
    if slug.is_empty() {
        generate_random_id()
    } else {
        slug
    }
}

fn slugify(text: &str) -> String {
    let mut result = String::new();
    let mut last_was_dash = false;

    for c in text.chars() {
        if c.is_alphanumeric() {
            result.push(c.to_ascii_lowercase());
            last_was_dash = false;
        } else if !result.is_empty() && !last_was_dash {
            result.push('-');
            last_was_dash = true;
        }
    }

    result.trim_matches('-').to_string()
}

fn generate_random_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();

    format!("section-{}", duration.as_millis())
}

pub fn escape_html(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '&' => result.push_str("&amp;"),
            '"' => result.push_str("&quot;"),
            '\'' => result.push_str("&#39;"),
            _ => result.push(c),
        }
    }
    result
}

    #[allow(dead_code)]
    pub fn unescape_html(s: &str) -> String {
        let mut result = s.to_string();
        result = result.replace("&lt;", "<");
        result = result.replace("&gt;", ">");
        result = result.replace("&amp;", "&");
        result = result.replace("&quot;", "\"");
        result = result.replace("&#39;", "'");
        result
    }

    #[allow(dead_code)]
    pub fn strip_tags(html: &str) -> String {
    let mut result = String::new();
    let mut in_tag = false;

    for c in html.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            result.push(c);
        }
    }

    unescape_html(&result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_id() {
        let id = generate_id("Hello World");
        assert!(id.starts_with("hello-world"));
    }

    #[test]
    fn test_escape_html() {
        let input = "<div>Hello & 'World'</div>";
        let result = escape_html(input);
        assert_eq!(result, "&lt;div&gt;Hello &amp; &#39;World&#39;&lt;/div&gt;");
    }

    #[test]
    fn test_strip_tags() {
        let input = "<p>Hello <strong>World</strong></p>";
        let result = strip_tags(input);
        assert_eq!(result, "Hello World");
    }

    #[test]
    fn test_strip_tags_with_entities() {
        let input = "<p>Hello &amp; World</p>";
        let result = strip_tags(input);
        assert_eq!(result, "Hello & World");
    }
}
