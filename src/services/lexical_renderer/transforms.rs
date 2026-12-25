use crate::services::lexical_renderer::nodes::{LinkNode, TextNode};

pub fn export_text(node: &TextNode) -> (String, String) {
    let text = node.text.clone().unwrap_or_default();
    let format = node.format.unwrap_or(0);

    let formatted = apply_formatting(&text, format);
    (formatted, text)
}

fn apply_formatting(text: &str, format: i32) -> String {
    let escaped = escape_html(text);

    if format == 0 {
        return escaped;
    }

    let mut result = escaped;

    if format & 16 != 0 {
        result = format!(
            "<span style=\"text-decoration: underline;\">{}</span>",
            result
        );
    }

    if format & 8 != 0 {
        result = format!(
            "<span style=\"text-decoration: line-through;\">{}</span>",
            result
        );
    }

    if format & 4 != 0 {
        result = format!("<code>{}</code>", result);
    }

    if format & 2 != 0 {
        result = format!("<em>{}</em>", result);
    }

    if format & 1 != 0 {
        result = format!("<strong>{}</strong>", result);
    }

    result
}

pub fn export_link(
    node: &LinkNode,
    _renderer: &crate::services::lexical_renderer::LexicalRenderer,
) -> (String, String) {
    let url = node.url.clone().unwrap_or_default();
    let title = node.title.clone().unwrap_or_default();
    let rel = node.rel.clone().unwrap_or_default();

    let mut children_html = String::new();
    let mut children_text = String::new();

    for child in &node.children {
        match child {
            crate::services::lexical_renderer::LexicalNode::Text(t) => {
                children_html.push_str(&escape_html(&t.text.clone().unwrap_or_default()));
                children_text.push_str(&t.text.clone().unwrap_or_default());
            }
            _ => {}
        }
    }

    if children_html.is_empty() {
        children_html = escape_html(&url);
        children_text = url.clone();
    }

    // Reject dangerous URI schemes (javascript:, vbscript:, data:)
    let trimmed_lower = url.trim().to_lowercase();
    let safe_url = if trimmed_lower.starts_with("javascript:")
        || trimmed_lower.starts_with("vbscript:")
        || trimmed_lower.starts_with("data:")
    {
        "#".to_string()
    } else {
        escape_html(&url)
    };

    let target = node.target.as_ref();
    let target_attr = if target.is_some() {
        " target=\"_blank\""
    } else {
        ""
    };

    let rel_attr = if !rel.is_empty() {
        format!(" rel=\"{}\"", escape_html(&rel))
    } else {
        String::new()
    };

    let title_attr = if !title.is_empty() {
        format!(" title=\"{}\"", escape_html(&title))
    } else {
        String::new()
    };

    let html = format!(
        "<a href=\"{}\"{}{}{}>{}</a>",
        safe_url, target_attr, rel_attr, title_attr, children_html
    );

    (html, children_text)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text() {
        let node = TextNode {
            node_type: Some("text".to_string()),
            version: Some(1),
            text: Some("Hello World".to_string()),
            format: Some(0),
            style: None,
            mode: None,
            detail: None,
        };

        let (html, text) = export_text(&node);
        assert_eq!(html, "Hello World");
        assert_eq!(text, "Hello World");
    }

    #[test]
    fn test_bold_text() {
        let node = TextNode {
            node_type: Some("text".to_string()),
            version: Some(1),
            text: Some("Hello".to_string()),
            format: Some(1),
            style: None,
            mode: None,
            detail: None,
        };

        let (html, text) = export_text(&node);
        assert_eq!(html, "<strong>Hello</strong>");
    }

    #[test]
    fn test_italic_text() {
        let node = TextNode {
            node_type: Some("text".to_string()),
            version: Some(1),
            text: Some("Hello".to_string()),
            format: Some(2),
            style: None,
            mode: None,
            detail: None,
        };

        let (html, text) = export_text(&node);
        assert_eq!(html, "<em>Hello</em>");
    }

    #[test]
    fn test_bold_italic_text() {
        let node = TextNode {
            node_type: Some("text".to_string()),
            version: Some(1),
            text: Some("Hello".to_string()),
            format: Some(3),
            style: None,
            mode: None,
            detail: None,
        };

        let (html, text) = export_text(&node);
        assert_eq!(html, "<strong><em>Hello</em></strong>");
    }

    #[test]
    fn test_escape_html() {
        let input = "<script>alert('xss')</script>";
        let result = escape_html(input);
        assert_eq!(result, "&lt;script&gt;alert(&#39;xss&#39;)&lt;/script&gt;");
    }
}
