use serde::{Deserialize, Serialize};

mod nodes;
mod transforms;
mod utils;

pub use nodes::*;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RenderOptions {
    pub site_url: Option<String>,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub post_url: Option<String>,
    #[serde(skip)]
    pub db_pool: Option<sqlx::MySqlPool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderResult {
    pub html: String,
    pub plaintext: String,
}

pub struct LexicalRenderer;

impl LexicalRenderer {
    pub fn new() -> Self {
        Self
    }

    pub async fn render(
        &self,
        lexical_json: &str,
        options: RenderOptions,
    ) -> Result<RenderResult, String> {
        let root: LexicalRoot = serde_json::from_str(lexical_json)
            .map_err(|e| format!("Failed to parse lexical JSON: {}", e))?;

        let mut html_output = Vec::new();
        let mut plaintext_output = Vec::new();

        if let Some(root_node) = &root.root {
            for child in &root_node.children {
                let node = nodes::parse_lexical_node(child);
                let (html, plaintext) = self.export_node(&node, &options).await;
                html_output.push(html);
                plaintext_output.push(plaintext);
            }
        }

        let html = html_output.join("");
        let plaintext = plaintext_output.join("").trim().to_string();

        Ok(RenderResult { html, plaintext })
    }

    pub(crate) fn export_node<'a>(
        &'a self,
        node: &'a LexicalNode,
        options: &'a RenderOptions,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = (String, String)> + Send + 'a>> {
        Box::pin(async move {
            let is_email = options.target == "email";
            let post_url = options.post_url.as_deref().unwrap_or("");
            let (html, text) = match node {
                LexicalNode::Paragraph(p) => {
                    let (children_html, children_text) = self.export_children(&p.children, options).await;
                    (format!("<p>{}</p>", children_html), children_text)
                }
                LexicalNode::ListItem(_) => (String::new(), String::new()),
                LexicalNode::Heading(h) => {
                    let tag = match h.tag.as_deref() {
                        Some("h1") => "h1",
                        Some("h2") => "h2",
                        Some("h3") => "h3",
                        Some("h4") => "h4",
                        Some("h5") => "h5",
                        Some("h6") => "h6",
                        _ => "h1",
                    };
                    let (children_html, children_text) = self.export_children(&h.children, options).await;
                    let id = utils::generate_id(&children_text);
                    (
                        format!("<{} id=\"{}\">{}</{}>" , tag, id, children_html, tag),
                        children_text,
                    )
                }
                LexicalNode::Quote(q) => {
                    let (children_html, children_text) = self.export_children(&q.children, options).await;
                    (
                        format!("<blockquote>{}</blockquote>", children_html),
                        children_text,
                    )
                }
                LexicalNode::List(l) => self.export_list(l, options).await,
                LexicalNode::Image(img) => {
                    if is_email {
                        (nodes::render_image_email(img), String::new())
                    } else {
                        (nodes::render_image(img), String::new())
                    }
                }
                LexicalNode::Video(v) => {
                    if is_email {
                        (nodes::render_video_email(v, post_url), String::new())
                    } else {
                        (nodes::render_video(v), String::new())
                    }
                }
                LexicalNode::Audio(_a) => {
                    if is_email {
                        // Audio players can't play in email
                        (String::new(), String::new())
                    } else {
                        (nodes::render_audio(_a), String::new())
                    }
                }
                LexicalNode::CodeBlock(cb) => (nodes::render_codeblock(cb), String::new()),
                LexicalNode::Html(html_node) => (nodes::render_html(html_node), String::new()),
                LexicalNode::Bookmark(b) => {
                    if is_email {
                        (nodes::render_bookmark_email(b), String::new())
                    } else {
                        (nodes::render_bookmark(b), String::new())
                    }
                }
                LexicalNode::Embed(e) => {
                    if is_email {
                        (nodes::render_embed_email(e), String::new())
                    } else {
                        (nodes::render_embed(e), String::new())
                    }
                }
                LexicalNode::File(_f) => {
                    if is_email {
                        // File downloads don't work in email
                        (String::new(), String::new())
                    } else {
                        (nodes::render_file(_f), String::new())
                    }
                }
                LexicalNode::Gallery(g) => {
                    if is_email {
                        (nodes::render_gallery_email(g), String::new())
                    } else {
                        (nodes::render_gallery(g), String::new())
                    }
                }
                LexicalNode::Callout(c) => (nodes::render_callout(c), String::new()),
                LexicalNode::Aside(a) => (nodes::render_aside(a), String::new()),
                LexicalNode::Button(b) => {
                    if is_email {
                        (nodes::render_button_email(b), String::new())
                    } else {
                        (nodes::render_button(b), String::new())
                    }
                }
                LexicalNode::Toggle(t) => {
                    if is_email {
                        (nodes::render_toggle_email(t), String::new())
                    } else {
                        (nodes::render_toggle(t), String::new())
                    }
                }
                LexicalNode::Signup(_s) => {
                    if is_email {
                        // Signup forms don't work in email
                        (String::new(), String::new())
                    } else {
                        (nodes::render_signup(_s), String::new())
                    }
                }
                LexicalNode::EmailCta(e) => (nodes::render_email_cta(e), String::new()),
                LexicalNode::Product(p) => {
                    if is_email {
                        (nodes::render_product_email(p), String::new())
                    } else {
                        (nodes::render_product(p), String::new())
                    }
                }
                LexicalNode::ProductCollection(pc) => {
                    if is_email {
                        (nodes::render_product_collection_email(pc), String::new())
                    } else {
                        (nodes::render_product_collection(pc), String::new())
                    }
                }
                LexicalNode::Collection(c) => (nodes::render_collection(c, options).await, String::new()),
                LexicalNode::Header(_h) => {
                    if is_email {
                        // Header/hero cards don't render in email
                        (String::new(), String::new())
                    } else {
                        (nodes::render_header(_h), String::new())
                    }
                }
                LexicalNode::HorizontalRule(_) => (String::from("<hr></hr>"), String::new()),
                LexicalNode::Paywall(_) => (nodes::render_paywall(), String::new()),
                LexicalNode::Email(e) => (nodes::render_email(e), String::new()),
                LexicalNode::Markdown(m) => (nodes::render_markdown(m), String::new()),
                LexicalNode::FileCard(_fc) => {
                    if is_email {
                        // File cards don't work in email
                        (String::new(), String::new())
                    } else {
                        (nodes::render_file_card(_fc), String::new())
                    }
                }
                LexicalNode::Table(t) => (nodes::render_table(self, t, options).await, String::new()),
                LexicalNode::TableRow(tr) => (nodes::render_table_row(self, tr, options).await, String::new()),
                LexicalNode::TableCell(tc) => (nodes::render_table_cell(self, tc, options).await, String::new()),
                LexicalNode::Text(t) => transforms::export_text(t),
                LexicalNode::LineBreak(_) => (String::from("<br>"), String::from("\n")),
                LexicalNode::Link(l) => transforms::export_link(l, self),
                LexicalNode::Unknown => (String::new(), String::new()),
            };
            (html, text)
        })
    }

    async fn export_children(&self, children: &[LexicalNode], options: &RenderOptions) -> (String, String) {
        let mut html_parts = Vec::new();
        let mut text_parts = Vec::new();

        for child in children {
            let (html, text) = self.export_node(child, options).await;
            if !html.is_empty() {
                html_parts.push(html);
            }
            if !text.is_empty() {
                text_parts.push(text);
            }
        }

        (html_parts.join(""), text_parts.join(""))
    }

    fn export_list<'a>(
        &'a self,
        list: &'a ListNode,
        options: &'a RenderOptions,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = (String, String)> + Send + 'a>> {
        Box::pin(async move {
            let tag = if list.list_type.as_deref() == Some("ordered") {
                "ol"
            } else {
                "ul"
            };

            let mut output = Vec::new();
            let mut text_parts = Vec::new();

            for child in &list.children {
                if let LexicalNode::ListItem(li) = child {
                    let (li_html, li_text) = self.export_list_item(li, options).await;
                    output.push(li_html);
                    text_parts.push(li_text);
                }
            }

            let list_content = output.join("");
            let start = list.start.unwrap_or(1);
            let start_attr = if start != 1 && start != 0 {
                format!(" start=\"{}\"", start)
            } else {
                String::new()
            };

            let html = format!("<{}>{}{}</{}>", tag, start_attr, list_content, tag);
            let plaintext = text_parts.join("\n");

            (html, plaintext)
        })
    }

    async fn export_list_item(&self, item: &ListItemNode, options: &RenderOptions) -> (String, String) {
        let (_children_html, children_text) = self.export_children(&item.children, options).await;

        let mut html_parts = Vec::new();

        for child in &item.children {
            match child {
                LexicalNode::List(l) => {
                    let (sub_html, _) = self.export_list(l, options).await;
                    html_parts.push(sub_html);
                }
                _ => {
                    let (child_html, _) = self.export_node(child, options).await;
                    html_parts.push(child_html);
                }
            }
        }

        let html = format!("<li>{}</li>", html_parts.join(""));
        (html, children_text)
    }
}

impl Default for LexicalRenderer {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)]
pub async fn render_lexical(lexical_json: &str) -> Result<RenderResult, String> {
    render_lexical_with_options(lexical_json, RenderOptions::default()).await
}

pub async fn render_lexical_with_options(
    lexical_json: &str,
    options: RenderOptions,
) -> Result<RenderResult, String> {
    let renderer = LexicalRenderer::new();
    renderer.render(lexical_json, options).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_render_empty_paragraph() {
        let lexical = r#"{"root":{"children":[{"children":[],"type":"paragraph","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert_eq!(result.html, "<p></p>");
    }

    #[tokio::test]
    async fn test_render_heading() {
        let lexical = r#"{"root":{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Hello World","type":"text","version":1}],"type":"heading","tag":"h2","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert!(result.html.contains("<h2"));
        assert!(result.html.contains("Hello World"));
    }

    #[tokio::test]
    async fn test_render_text() {
        let lexical = r#"{"root":{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Hello World","type":"text","version":1}],"type":"paragraph","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert_eq!(result.html, "<p>Hello World</p>");
        assert_eq!(result.plaintext, "Hello World");
    }

    #[tokio::test]
    async fn test_render_bold_text() {
        let lexical = r#"{"root":{"children":[{"children":[{"detail":0,"format":1,"mode":"normal","style":"","text":"Hello World","type":"text","version":1}],"type":"paragraph","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert_eq!(result.html, "<p><strong>Hello World</strong></p>");
    }

    #[tokio::test]
    async fn test_render_italic_text() {
        let lexical = r#"{"root":{"children":[{"children":[{"detail":0,"format":2,"mode":"normal","style":"","text":"Hello World","type":"text","version":1}],"type":"paragraph","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert_eq!(result.html, "<p><em>Hello World</em></p>");
    }

    #[tokio::test]
    async fn test_render_ordered_list() {
        let lexical = r#"{"root":{"children":[{"children":[{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Item 1","type":"text","version":1}],"type":"paragraph","version":1}],"type":"listitem","version":1},{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Item 2","type":"text","version":1}],"type":"paragraph","version":1}],"type":"listitem","version":1}],"listType":"ordered","start":1,"type":"list","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert!(result.html.contains("<ol>"));
        assert!(result.html.contains("<li><p>Item 1</p></li>"));
        assert!(result.html.contains("<li><p>Item 2</p></li>"));
    }

    #[tokio::test]
    async fn test_render_unordered_list() {
        let lexical = r#"{"root":{"children":[{"children":[{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Item 1","type":"text","version":1}],"type":"paragraph","version":1}],"type":"listitem","version":1}],"listType":"unordered","start":1,"type":"list","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert!(result.html.contains("<ul>"));
        assert!(result.html.contains("<li><p>Item 1</p></li>"));
    }

    #[tokio::test]
    async fn test_render_horizontal_rule() {
        let lexical = r#"{"root":{"children":[{"type":"horizontalrule","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert_eq!(result.html, "<hr></hr>");
    }

    #[tokio::test]
    async fn test_render_image() {
        let lexical = r#"{"root":{"children":[{"type":"image","src":"https://example.com/image.jpg","alt":"Test image","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert!(result.html.contains("<figure"));
        assert!(result.html.contains("<img"));
        assert!(result
            .html
            .contains("src=\"https://example.com/image.jpg\""));
        assert!(result.html.contains("alt=\"Test image\""));
    }

    #[tokio::test]
    async fn test_render_link() {
        let lexical = r#"{"root":{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Link text","type":"text","version":1}],"type":"paragraph","version":1},{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Link text","type":"text","version":1}],"type":"link","url":"https://example.com","version":1}],"type":"root","version":1}}"#;
        let result = render_lexical(lexical).await.unwrap();
        assert!(result.html.contains("<a href=\"https://example.com\""));
    }
}
