use scraper::{ElementRef, Html};
use serde_json::json;

fn blank_document() -> serde_json::Value {
    json!({
        "root": {
            "children": [{
                "children": [],
                "direction": null,
                "format": "",
                "indent": 0,
                "type": "paragraph",
                "version": 1
            }],
            "direction": null,
            "format": "",
            "indent": 0,
            "type": "root",
            "version": 1
        }
    })
}

pub struct HtmlToLexical;

impl HtmlToLexical {
    pub fn new() -> Self {
        Self
    }

    pub fn convert(&self, html: &str) -> String {
        if html.trim().is_empty() {
            return blank_document().to_string();
        }

        let document = Html::parse_fragment(html);
        let mut children: Vec<serde_json::Value> = Vec::new();

        for element in document
            .root_element()
            .children()
            .filter_map(|n| ElementRef::wrap(n))
        {
            if let Some(node) = self.process_node(element) {
                children.push(node);
            }
        }

        if children.is_empty() {
            children.push(json!({
                "children": [],
                "direction": null,
                "format": "",
                "indent": 0,
                "type": "paragraph",
                "version": 1
            }));
        }

        let result = json!({
            "root": {
                "children": children,
                "direction": null,
                "format": "",
                "indent": 0,
                "type": "root",
                "version": 1
            }
        });

        result.to_string()
    }

    fn process_node(&self, element: ElementRef) -> Option<serde_json::Value> {
        let tag_name = element.value().name().to_lowercase();

        match tag_name.as_str() {
            "p" => self.parse_paragraph(element),
            "h1" => self.parse_heading(element, "h1"),
            "h2" => self.parse_heading(element, "h2"),
            "h3" => self.parse_heading(element, "h3"),
            "h4" => self.parse_heading(element, "h4"),
            "h5" => self.parse_heading(element, "h5"),
            "h6" => self.parse_heading(element, "h6"),
            "blockquote" => self.parse_quote(element),
            "ul" => self.parse_list(element, "unordered"),
            "ol" => self.parse_list(element, "ordered"),
            "pre" | "code" => self.parse_code_block(element),
            "hr" => Some(self.parse_horizontal_rule()),
            "img" => self.parse_image(element),
            "a" => self.parse_link(element),
            "div" | "section" | "article" | "span" => self.parse_div(element),
            "br" => Some(self.parse_line_break()),
            _ => None,
        }
    }

    fn parse_paragraph(&self, element: ElementRef) -> Option<serde_json::Value> {
        let children = self.parse_text_content(element);
        if children.is_empty() {
            return None;
        }

        Some(json!({
            "children": children,
            "direction": "ltr",
            "format": "",
            "indent": 0,
            "type": "paragraph",
            "version": 1
        }))
    }

    fn parse_heading(&self, element: ElementRef, tag: &str) -> Option<serde_json::Value> {
        let children = self.parse_text_content(element);
        if children.is_empty() {
            return None;
        }

        Some(json!({
            "children": children,
            "direction": "ltr",
            "format": "",
            "indent": 0,
            "type": "heading",
            "tag": tag,
            "version": 1
        }))
    }

    fn parse_quote(&self, element: ElementRef) -> Option<serde_json::Value> {
        let children: Vec<serde_json::Value> = element
            .children()
            .filter_map(|n| ElementRef::wrap(n))
            .filter_map(|el| self.process_node(el))
            .collect();

        if children.is_empty() {
            return None;
        }

        Some(json!({
            "children": children,
            "direction": "ltr",
            "format": "",
            "indent": 0,
            "type": "quote",
            "version": 1
        }))
    }

    fn parse_list(&self, element: ElementRef, list_type: &str) -> Option<serde_json::Value> {
        let children: Vec<serde_json::Value> = element
            .children()
            .filter_map(|n| ElementRef::wrap(n))
            .filter(|el| el.value().name() == "li")
            .filter_map(|el| self.parse_list_item(el))
            .collect();

        if children.is_empty() {
            return None;
        }

        Some(json!({
            "children": children,
            "direction": "ltr",
            "format": "",
            "indent": 0,
            "listType": list_type,
            "start": 1,
            "type": "list",
            "version": 1
        }))
    }

    fn parse_list_item(&self, element: ElementRef) -> Option<serde_json::Value> {
        let mut children: Vec<serde_json::Value> = Vec::new();

        for el in element.children().filter_map(|n| ElementRef::wrap(n)) {
            let tag = el.value().name();
            if tag == "ul" || tag == "ol" {
                if let Some(node) =
                    self.parse_list(el, if tag == "ol" { "ordered" } else { "unordered" })
                {
                    children.push(node);
                }
            } else if let Some(node) = self.process_node(el) {
                children.push(node);
            }
        }

        if children.is_empty() {
            let text = element.text().collect::<String>().trim().to_string();
            if !text.is_empty() {
                children.push(json!({
                    "children": [self.create_text_node(&text)],
                    "direction": "ltr",
                    "format": "",
                    "indent": 0,
                    "type": "paragraph",
                    "version": 1
                }));
            }
        }

        Some(json!({
            "children": children,
            "type": "listitem",
            "version": 1
        }))
    }

    fn parse_code_block(&self, element: ElementRef) -> Option<serde_json::Value> {
        let code = element.text().collect::<String>();

        Some(json!({
            "type": "code",
            "language": "",
            "children": [self.create_text_node(&code)]
        }))
    }

    fn parse_horizontal_rule(&self) -> serde_json::Value {
        json!({
            "type": "horizontalrule",
            "version": 1
        })
    }

    fn parse_image(&self, element: ElementRef) -> Option<serde_json::Value> {
        let src = element.value().attr("src").unwrap_or("");
        let alt = element.value().attr("alt").unwrap_or("");
        let title = element.value().attr("title").unwrap_or("");

        if src.is_empty() {
            return None;
        }

        Some(json!({
            "type": "image",
            "src": src,
            "alt": alt,
            "title": title,
            "version": 1
        }))
    }

    fn parse_link(&self, element: ElementRef) -> Option<serde_json::Value> {
        let href = element.value().attr("href").unwrap_or("");
        let text = element.text().collect::<String>().trim().to_string();

        if href.is_empty() || text.is_empty() {
            return None;
        }

        Some(json!({
            "children": [self.create_text_node(&text)],
            "type": "link",
            "url": href,
            "version": 1
        }))
    }

    fn parse_div(&self, element: ElementRef) -> Option<serde_json::Value> {
        let mut children: Vec<serde_json::Value> = Vec::new();

        for el in element.children().filter_map(|n| ElementRef::wrap(n)) {
            if let Some(node) = self.process_node(el) {
                children.push(node);
            }
        }

        if children.is_empty() {
            let text = element.text().collect::<String>().trim().to_string();
            if !text.is_empty() {
                return self.parse_paragraph(element);
            }
            return None;
        }

        if children.len() == 1 {
            return children.into_iter().next();
        }

        Some(json!({
            "children": children,
            "direction": "ltr",
            "format": "",
            "indent": 0,
            "type": "paragraph",
            "version": 1
        }))
    }

    fn parse_line_break(&self) -> serde_json::Value {
        json!({
            "type": "linebreak",
            "version": 1
        })
    }

    fn parse_text_content(&self, element: ElementRef) -> Vec<serde_json::Value> {
        let mut nodes: Vec<serde_json::Value> = Vec::new();

        fn process_recursive(element: ElementRef, nodes: &mut Vec<serde_json::Value>) {
            for child in element.children() {
                if let Some(el) = ElementRef::wrap(child) {
                    let tag = el.value().name();

                    match tag {
                        "strong" | "b" => {
                            let text = el.text().collect::<String>();
                            if !text.is_empty() {
                                nodes.push(json!({
                                    "detail": 0,
                                    "format": 1,
                                    "mode": "normal",
                                    "style": "",
                                    "text": text,
                                    "type": "text",
                                    "version": 1
                                }));
                            }
                        }
                        "em" | "i" => {
                            let text = el.text().collect::<String>();
                            if !text.is_empty() {
                                nodes.push(json!({
                                    "detail": 0,
                                    "format": 2,
                                    "mode": "normal",
                                    "style": "",
                                    "text": text,
                                    "type": "text",
                                    "version": 1
                                }));
                            }
                        }
                        "code" => {
                            let text = el.text().collect::<String>();
                            nodes.push(json!({
                                "detail": 0,
                                "format": 0,
                                "mode": "normal",
                                "style": "font-family: monospace",
                                "text": text,
                                "type": "text",
                                "version": 1
                            }));
                        }
                        "a" => {
                            let href = el.value().attr("href").unwrap_or("");
                            let text = el.text().collect::<String>();
                            nodes.push(json!({
                                "children": [{
                                    "detail": 0,
                                    "format": 0,
                                    "mode": "normal",
                                    "style": "",
                                    "text": text,
                                    "type": "text",
                                    "version": 1
                                }],
                                "type": "link",
                                "url": href,
                                "version": 1
                            }));
                        }
                        "span" => {
                            let text = el.text().collect::<String>();
                            if !text.is_empty() {
                                nodes.push(json!({
                                    "detail": 0,
                                    "format": 0,
                                    "mode": "normal",
                                    "style": "",
                                    "text": text,
                                    "type": "text",
                                    "version": 1
                                }));
                            }
                        }
                        "p" | "div" | "section" | "article" => {
                            process_recursive(el, nodes);
                        }
                        _ => {
                            process_recursive(el, nodes);
                        }
                    }
                } else if child.value().is_text() {
                    let text = child
                        .value()
                        .as_text()
                        .map(|t| t.to_string())
                        .unwrap_or_default();
                    if !text.trim().is_empty() {
                        nodes.push(json!({
                            "detail": 0,
                            "format": 0,
                            "mode": "normal",
                            "style": "",
                            "text": text,
                            "type": "text",
                            "version": 1
                        }));
                    }
                }
            }
        }

        process_recursive(element, &mut nodes);
        nodes
    }

    fn create_text_node(&self, text: &str) -> serde_json::Value {
        json!({
            "detail": 0,
            "format": 0,
            "mode": "normal",
            "style": "",
            "text": text,
            "type": "text",
            "version": 1
        })
    }
}

impl Default for HtmlToLexical {
    fn default() -> Self {
        Self::new()
    }
}

pub fn html_to_lexical(html: &str) -> String {
    let converter = HtmlToLexical::new();
    converter.convert(html)
}

pub fn strip_html_to_plaintext(html: &str) -> String {
    let document = Html::parse_fragment(html);
    let text: String = document
        .root_element()
        .text()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_html() {
        let result = html_to_lexical("");
        assert!(result.contains("\"type\":\"root\""));
    }

    #[test]
    fn test_simple_paragraph() {
        let result = html_to_lexical("<p>Hello World</p>");
        assert!(result.contains("Hello World"));
        assert!(result.contains("\"type\":\"paragraph\""));
    }

    #[test]
    fn test_heading() {
        let result = html_to_lexical("<h1>Title</h1>");
        assert!(result.contains("Title"));
        assert!(result.contains("\"type\":\"heading\""));
        assert!(result.contains("\"tag\":\"h1\""));
    }

    #[test]
    fn test_bold_text() {
        let result = html_to_lexical("<p><strong>Bold</strong> text</p>");
        assert!(result.contains("Bold"));
    }

    #[test]
    fn test_plaintext() {
        let html = "<p>Hello <strong>World</strong></p><h1>Title</h1>";
        let plaintext = strip_html_to_plaintext(html);
        assert_eq!(plaintext, "Hello World Title");
    }
}
