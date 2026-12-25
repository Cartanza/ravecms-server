use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::services::lexical_renderer::utils::{self, escape_html};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LexicalRoot {
    pub root: Option<RootNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RootNode {
    #[serde(default)]
    pub children: Vec<Value>,
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub direction: Option<String>,
    pub format: Option<String>,
    pub indent: Option<i32>,
}

pub fn parse_lexical_node(value: &Value) -> LexicalNode {
    let obj = match value.as_object() {
        Some(o) => o,
        None => return LexicalNode::Unknown,
    };

    let node_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");

    match node_type {
        "text" | "extended-text" => parse_text_node(value),
        "paragraph" => parse_paragraph_node(value),
        "heading" => parse_heading_node(value),
        "quote" => parse_quote_node(value),
        "list" => parse_list_node(value),
        "listitem" => parse_list_item_node(value),
        "image" => parse_image_node(value),
        "video" => parse_video_node(value),
        "audio" => parse_audio_node(value),
        "code" => parse_code_block_node(value),
        "html" => parse_html_node(value),
        "bookmark" => parse_bookmark_node(value),
        "embed" => parse_embed_node(value),
        "file" => parse_file_node(value),
        "file-card" => parse_file_card_node(value),
        "gallery" => parse_gallery_node(value),
        "callout" => parse_callout_node(value),
        "aside" => parse_aside_node(value),
        "button" => parse_button_node(value),
        "toggle" => parse_toggle_node(value),
        "signup" => parse_signup_node(value),
        "email-cta" => parse_email_cta_node(value),
        "product" => parse_product_node(value),
        "product-collection" => parse_product_collection_node(value),
        "collection" => parse_collection_node(value),
        "header" => parse_header_node(value),
        "table" => parse_table_node(value),
        "tablerow" => parse_table_row_node(value),
        "tablecell" => parse_table_cell_node(value),
        "horizontalrule" => LexicalNode::HorizontalRule(HorizontalRuleNode {
            node_type: Some("horizontalrule".to_string()),
            version: obj
                .get("version")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32),
        }),
        "paywall" => LexicalNode::Paywall(PaywallNode {
            node_type: Some("paywall".to_string()),
            version: obj
                .get("version")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32),
        }),
        "email" => parse_email_node(value),
        "markdown" => parse_markdown_node(value),
        "linebreak" => LexicalNode::LineBreak(LineBreakNode {
            node_type: Some("linebreak".to_string()),
            version: obj
                .get("version")
                .and_then(|v| v.as_i64())
                .map(|v| v as i32),
        }),
        "link" => parse_link_node(value),
        _ => LexicalNode::Unknown,
    }
}

fn parse_text_node(value: &Value) -> LexicalNode {
    LexicalNode::Text(TextNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        text: value.get("text").and_then(|v| v.as_str()).map(String::from),
        format: value
            .get("format")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        style: value
            .get("style")
            .and_then(|v| v.as_str())
            .map(String::from),
        mode: value.get("mode").and_then(|v| v.as_str()).map(String::from),
        detail: value
            .get("detail")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    })
}

fn parse_paragraph_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::Paragraph(ParagraphNode {
        children,
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        direction: value
            .get("direction")
            .and_then(|v| v.as_str())
            .map(String::from),
        format: value
            .get("format")
            .and_then(|v| v.as_str())
            .map(String::from),
        indent: value
            .get("indent")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    })
}

fn parse_heading_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::Heading(HeadingNode {
        children,
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        tag: value.get("tag").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        direction: value
            .get("direction")
            .and_then(|v| v.as_str())
            .map(String::from),
        format: value
            .get("format")
            .and_then(|v| v.as_str())
            .map(String::from),
        indent: value
            .get("indent")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    })
}

fn parse_quote_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::Quote(QuoteNode {
        children,
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        direction: value
            .get("direction")
            .and_then(|v| v.as_str())
            .map(String::from),
        format: value
            .get("format")
            .and_then(|v| v.as_str())
            .map(String::from),
        indent: value
            .get("indent")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    })
}

fn parse_list_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::List(ListNode {
        children,
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        list_type: value
            .get("listType")
            .and_then(|v| v.as_str())
            .map(String::from),
        start: value
            .get("start")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        direction: value
            .get("direction")
            .and_then(|v| v.as_str())
            .map(String::from),
        format: value
            .get("format")
            .and_then(|v| v.as_str())
            .map(String::from),
        indent: value
            .get("indent")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    })
}

fn parse_list_item_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::ListItem(ListItemNode {
        children,
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        value: value
            .get("value")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    })
}

fn parse_image_node(value: &Value) -> LexicalNode {
    LexicalNode::Image(ImageNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        src: value.get("src").and_then(|v| v.as_str()).map(String::from),
        alt: value.get("alt").and_then(|v| v.as_str()).map(String::from),
        title: value
            .get("title")
            .and_then(|v| v.as_str())
            .map(String::from),
        caption: value
            .get("caption")
            .and_then(|v| v.as_str())
            .map(String::from),
        width: value
            .get("width")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        height: value
            .get("height")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        href: value.get("href").and_then(|v| v.as_str()).map(String::from),
        card_width: value
            .get("cardWidth")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_video_node(value: &Value) -> LexicalNode {
    LexicalNode::Video(VideoNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        src: value.get("src").and_then(|v| v.as_str()).map(String::from),
        caption: value
            .get("caption")
            .and_then(|v| v.as_str())
            .map(String::from),
        title: value
            .get("title")
            .and_then(|v| v.as_str())
            .map(String::from),
        width: value
            .get("width")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        height: value
            .get("height")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        preload: value
            .get("preload")
            .and_then(|v| v.as_str())
            .map(String::from),
        html: value.get("html").and_then(|v| v.as_str()).map(String::from),
        thumbnail_src: value
            .get("thumbnailSrc")
            .and_then(|v| v.as_str())
            .map(String::from),
        custom_thumbnail_src: value
            .get("customThumbnailSrc")
            .and_then(|v| v.as_str())
            .map(String::from),
        card_width: value
            .get("cardWidth")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_audio_node(value: &Value) -> LexicalNode {
    LexicalNode::Audio(AudioNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        src: value.get("src").and_then(|v| v.as_str()).map(String::from),
        title: value
            .get("title")
            .and_then(|v| v.as_str())
            .map(String::from),
        duration: value.get("duration").and_then(|v| v.as_f64()),
    })
}

fn parse_code_block_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::CodeBlock(CodeBlockNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        language: value
            .get("language")
            .and_then(|v| v.as_str())
            .map(String::from),
        children,
    })
}

fn parse_html_node(value: &Value) -> LexicalNode {
    LexicalNode::Html(HtmlNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        html: value.get("html").and_then(|v| v.as_str()).map(String::from),
    })
}

fn parse_bookmark_node(value: &Value) -> LexicalNode {
    let meta_val = value.get("metadata");

    let title = value
        .get("title")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            meta_val
                .and_then(|m| m.get("title"))
                .and_then(|v| v.as_str())
                .map(String::from)
        });
    let description = value
        .get("description")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            meta_val
                .and_then(|m| m.get("description"))
                .and_then(|v| v.as_str())
                .map(String::from)
        });
    let author = value
        .get("author")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            meta_val
                .and_then(|m| m.get("author"))
                .and_then(|v| v.as_str())
                .map(String::from)
        });
    let publisher = value
        .get("publisher")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            meta_val
                .and_then(|m| m.get("publisher"))
                .and_then(|v| v.as_str())
                .map(String::from)
        });
    let icon = value
        .get("icon")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            meta_val
                .and_then(|m| m.get("icon"))
                .and_then(|v| v.as_str())
                .map(String::from)
        });
    let thumbnail = value
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| {
            meta_val.and_then(|m| m.get("thumbnail")).and_then(|v| {
                if let Some(s) = v.as_str() {
                    Some(s.to_string())
                } else {
                    v.get("url").and_then(|u| u.as_str()).map(String::from)
                }
            })
        });

    let final_metadata = if title.is_some()
        || description.is_some()
        || author.is_some()
        || publisher.is_some()
        || icon.is_some()
        || thumbnail.is_some()
    {
        Some(BookmarkMetadata {
            title: title.clone(),
            description: description.clone(),
            author: author.clone(),
            publisher: publisher.clone(),
            icon: icon.clone(),
            thumbnail: thumbnail
                .clone()
                .map(|t| BookmarkThumbnail { url: Some(t) }),
        })
    } else {
        None
    };

    LexicalNode::Bookmark(BookmarkNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        url: value.get("url").and_then(|v| v.as_str()).map(String::from),
        metadata: final_metadata,
        caption: value
            .get("caption")
            .and_then(|v| v.as_str())
            .map(String::from),
        title,
        description,
        author,
        publisher,
        icon,
        thumbnail,
    })
}

fn parse_embed_node(value: &Value) -> LexicalNode {
    LexicalNode::Embed(EmbedNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        url: value.get("url").and_then(|v| v.as_str()).map(String::from),
        html: value.get("html").and_then(|v| v.as_str()).map(String::from),
        embed_type: value
            .get("embedType")
            .and_then(|v| v.as_str())
            .map(String::from),
        metadata: value.get("metadata").and_then(|m| {
            Some(EmbedMetadata {
                thumbnail_url: m
                    .get("thumbnail_url")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                thumbnail_width: m
                    .get("thumbnail_width")
                    .and_then(|v| v.as_i64())
                    .map(|v| v as i32),
                thumbnail_height: m
                    .get("thumbnail_height")
                    .and_then(|v| v.as_i64())
                    .map(|v| v as i32),
                title: m.get("title").and_then(|v| v.as_str()).map(String::from),
                author_name: m
                    .get("author_name")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                provider_name: m
                    .get("provider_name")
                    .and_then(|v| v.as_str())
                    .map(String::from),
            })
        }),
        caption: value
            .get("caption")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_file_node(value: &Value) -> LexicalNode {
    LexicalNode::File(FileNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        src: value.get("src").and_then(|v| v.as_str()).map(String::from),
        title: value
            .get("title")
            .and_then(|v| v.as_str())
            .map(String::from),
        file_name: value
            .get("fileName")
            .and_then(|v| v.as_str())
            .map(String::from),
        mime_type: value
            .get("mimeType")
            .and_then(|v| v.as_str())
            .map(String::from),
        size: value.get("size").and_then(|v| v.as_str()).map(String::from),
    })
}

fn parse_gallery_node(value: &Value) -> LexicalNode {
    let images: Option<Vec<GalleryImage>> =
        value.get("images").and_then(|v| v.as_array()).map(|arr| {
            arr.iter()
                .filter_map(|img_val| serde_json::from_value(img_val.clone()).ok())
                .collect()
        });

    LexicalNode::Gallery(GalleryNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        images,
        caption: value
            .get("caption")
            .and_then(|v| v.as_str())
            .map(String::from),
        layout: value
            .get("layout")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_callout_node(value: &Value) -> LexicalNode {
    LexicalNode::Callout(CalloutNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        callout_text: value
            .get("calloutText")
            .and_then(|v| v.as_str())
            .map(String::from),
        callout_emoji: value
            .get("calloutEmoji")
            .and_then(|v| v.as_str())
            .map(String::from),
        background_color: value
            .get("backgroundColor")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_aside_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::Aside(AsideNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        children,
    })
}

fn parse_file_card_node(value: &Value) -> LexicalNode {
    LexicalNode::FileCard(FileCardNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        src: value.get("src").and_then(|v| v.as_str()).map(String::from),
        title: value.get("title").and_then(|v| v.as_str()).map(String::from),
        file_name: value.get("fileName").and_then(|v| v.as_str()).map(String::from),
        mime_type: value.get("mimeType").and_then(|v| v.as_str()).map(String::from),
        size: value.get("size").and_then(|v| v.as_str()).map(String::from),
    })
}

fn parse_button_node(value: &Value) -> LexicalNode {
    LexicalNode::Button(ButtonNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        button_text: value
            .get("buttonText")
            .and_then(|v| v.as_str())
            .map(String::from),
        button_url: value
            .get("buttonUrl")
            .and_then(|v| v.as_str())
            .map(String::from),
        alignment: value
            .get("alignment")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_toggle_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::Toggle(ToggleNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        heading: value
            .get("heading")
            .and_then(|v| v.as_str())
            .map(String::from),
        content: value
            .get("content")
            .and_then(|v| v.as_str())
            .map(String::from),
        children,
    })
}

fn parse_signup_node(value: &Value) -> LexicalNode {
    LexicalNode::Signup(SignupNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        text: value.get("text").and_then(|v| v.as_str()).map(String::from),
        button_text: value
            .get("buttonText")
            .and_then(|v| v.as_str())
            .map(String::from),
        success: value
            .get("success")
            .and_then(|v| v.as_str())
            .map(String::from),
        signup_url: value
            .get("signupUrl")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_email_cta_node(value: &Value) -> LexicalNode {
    LexicalNode::EmailCta(EmailCtaNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        button_text: value
            .get("buttonText")
            .and_then(|v| v.as_str())
            .map(String::from),
        button_url: value
            .get("buttonUrl")
            .and_then(|v| v.as_str())
            .map(String::from),
        show_button: value.get("showButton").and_then(|v| v.as_bool()),
        alignment: value
            .get("alignment")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_product_node(value: &Value) -> LexicalNode {
    LexicalNode::Product(ProductNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        product_image_src: value
            .get("productImageSrc")
            .and_then(|v| v.as_str())
            .map(String::from),
        product_image_width: value
            .get("productImageWidth")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        product_image_height: value
            .get("productImageHeight")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        product_title: value
            .get("productTitle")
            .and_then(|v| v.as_str())
            .map(String::from),
        product_description: value
            .get("productDescription")
            .and_then(|v| v.as_str())
            .map(String::from),
        product_rating_enabled: value.get("productRatingEnabled").and_then(|v| v.as_bool()),
        product_star_rating: value
            .get("productStarRating")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        product_button_enabled: value.get("productButtonEnabled").and_then(|v| v.as_bool()),
        product_button: value
            .get("productButton")
            .and_then(|v| v.as_str())
            .map(String::from),
        product_slug: value
            .get("productSlug")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_product_collection_node(value: &Value) -> LexicalNode {
    LexicalNode::ProductCollection(ProductCollectionNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        collection_image_src: value
            .get("collectionImageSrc")
            .and_then(|v| v.as_str())
            .map(String::from),
        collection_image_width: value
            .get("collectionImageWidth")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        collection_image_height: value
            .get("collectionImageHeight")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        collection_title: value
            .get("collectionTitle")
            .and_then(|v| v.as_str())
            .map(String::from),
        collection_description: value
            .get("collectionDescription")
            .and_then(|v| v.as_str())
            .map(String::from),
        collection_button_enabled: value
            .get("collectionButtonEnabled")
            .and_then(|v| v.as_bool()),
        collection_button: value
            .get("collectionButton")
            .and_then(|v| v.as_str())
            .map(String::from),
        collection_slug: value
            .get("collectionSlug")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_collection_node(value: &Value) -> LexicalNode {
    LexicalNode::Collection(CollectionNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        collection: value
            .get("collection")
            .and_then(|v| v.as_str())
            .map(String::from),
        limit: value
            .get("limit")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32)
            .or_else(|| value.get("postCount").and_then(|v| v.as_i64()).map(|v| v as i32)),
        layout: value
            .get("layout")
            .and_then(|v| v.as_str())
            .map(String::from),
        columns: value
            .get("columns")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        header: value
            .get("header")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_header_node(value: &Value) -> LexicalNode {
    LexicalNode::Header(HeaderNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        alignment: value.get("alignment").and_then(|v| v.as_str()).map(String::from),
        button_text: value.get("buttonText").and_then(|v| v.as_str()).map(String::from),
        button_enabled: value.get("buttonEnabled").and_then(|v| v.as_bool()),
        button_url: value.get("buttonUrl").and_then(|v| v.as_str()).map(String::from),
        header: value.get("header").and_then(|v| v.as_str()).map(String::from),
        subheader: value.get("subheader").and_then(|v| v.as_str()).map(String::from),
        background_image_src: value.get("backgroundImageSrc").and_then(|v| v.as_str()).map(String::from),
        background_image_width: value.get("backgroundImageWidth").and_then(|v| v.as_i64()).map(|v| v as i32),
        background_image_height: value.get("backgroundImageHeight").and_then(|v| v.as_i64()).map(|v| v as i32),
        background_size: value.get("backgroundSize").and_then(|v| v.as_str()).map(String::from),
        background_color: value.get("backgroundColor").and_then(|v| v.as_str()).map(String::from),
        button_color: value.get("buttonColor").and_then(|v| v.as_str()).map(String::from),
        layout: value.get("layout").and_then(|v| v.as_str()).map(String::from),
        text_color: value.get("textColor").and_then(|v| v.as_str()).map(String::from),
        button_text_color: value.get("buttonTextColor").and_then(|v| v.as_str()).map(String::from),
        swapped: value.get("swapped").and_then(|v| v.as_bool()),
        accent_color: value.get("accentColor").and_then(|v| v.as_str()).map(String::from),
    })
}

fn parse_table_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::Table(TableNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value.get("version").and_then(|v| v.as_i64()).map(|v| v as i32),
        children,
    })
}

fn parse_table_row_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::TableRow(TableRowNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value.get("version").and_then(|v| v.as_i64()).map(|v| v as i32),
        children,
    })
}

fn parse_table_cell_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::TableCell(TableCellNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value.get("version").and_then(|v| v.as_i64()).map(|v| v as i32),
        children,
        col_span: value.get("colSpan").and_then(|v| v.as_i64()).map(|v| v as i32),
        row_span: value.get("rowSpan").and_then(|v| v.as_i64()).map(|v| v as i32),
        header_state: value.get("headerState").and_then(|v| v.as_i64()).map(|v| v as i32),
    })
}

fn parse_email_node(value: &Value) -> LexicalNode {
    LexicalNode::Email(EmailNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        html: value.get("html").and_then(|v| v.as_str()).map(String::from),
    })
}

fn parse_markdown_node(value: &Value) -> LexicalNode {
    LexicalNode::Markdown(MarkdownNode {
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        markdown: value
            .get("markdown")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

fn parse_link_node(value: &Value) -> LexicalNode {
    let children: Vec<LexicalNode> = value
        .get("children")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(parse_lexical_node).collect())
        .unwrap_or_default();

    LexicalNode::Link(LinkNode {
        children,
        node_type: value.get("type").and_then(|v| v.as_str()).map(String::from),
        version: value
            .get("version")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
        url: value.get("url").and_then(|v| v.as_str()).map(String::from),
        rel: value.get("rel").and_then(|v| v.as_str()).map(String::from),
        title: value
            .get("title")
            .and_then(|v| v.as_str())
            .map(String::from),
        target: value
            .get("target")
            .and_then(|v| v.as_str())
            .map(String::from)
            .map(Some),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LexicalNode {
    Text(TextNode),
    Paragraph(ParagraphNode),
    Heading(HeadingNode),
    Quote(QuoteNode),
    List(ListNode),
    ListItem(ListItemNode),
    Image(ImageNode),
    Video(VideoNode),
    Audio(AudioNode),
    CodeBlock(CodeBlockNode),
    Html(HtmlNode),
    Bookmark(BookmarkNode),
    Embed(EmbedNode),
    File(FileNode),
    Gallery(GalleryNode),
    Callout(CalloutNode),
    Aside(AsideNode),
    Button(ButtonNode),
    Toggle(ToggleNode),
    Signup(SignupNode),
    EmailCta(EmailCtaNode),
    Product(ProductNode),
    ProductCollection(ProductCollectionNode),
    Collection(CollectionNode),
    Header(HeaderNode),
    HorizontalRule(HorizontalRuleNode),
    Paywall(PaywallNode),
    Email(EmailNode),
    Markdown(MarkdownNode),
    FileCard(FileCardNode),
    Table(TableNode),
    TableRow(TableRowNode),
    TableCell(TableCellNode),
    LineBreak(LineBreakNode),
    Link(LinkNode),
    Unknown,
}

impl Default for LexicalNode {
    fn default() -> Self {
        LexicalNode::Unknown
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ParagraphNode {
    #[serde(default)]
    pub children: Vec<LexicalNode>,
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub direction: Option<String>,
    pub format: Option<String>,
    pub indent: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadingNode {
    #[serde(default)]
    pub children: Vec<LexicalNode>,
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub tag: Option<String>,
    pub version: Option<i32>,
    pub direction: Option<String>,
    pub format: Option<String>,
    pub indent: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteNode {
    #[serde(default)]
    pub children: Vec<LexicalNode>,
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub direction: Option<String>,
    pub format: Option<String>,
    pub indent: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListNode {
    #[serde(default)]
    pub children: Vec<LexicalNode>,
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub list_type: Option<String>,
    pub start: Option<i32>,
    pub version: Option<i32>,
    pub direction: Option<String>,
    pub format: Option<String>,
    pub indent: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListItemNode {
    #[serde(default)]
    pub children: Vec<LexicalNode>,
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub value: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub text: Option<String>,
    pub format: Option<i32>,
    pub style: Option<String>,
    pub mode: Option<String>,
    pub detail: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkNode {
    #[serde(default)]
    pub children: Vec<LexicalNode>,
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub url: Option<String>,
    #[serde(rename = "rel")]
    pub rel: Option<String>,
    pub title: Option<String>,
    #[serde(rename = "target doors")]
    pub target: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineBreakNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub src: Option<String>,
    pub alt: Option<String>,
    pub title: Option<String>,
    pub caption: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub href: Option<String>,
    #[serde(rename = "cardWidth")]
    pub card_width: Option<String>,
}

pub fn render_image(node: &ImageNode) -> String {
    let src = node.src.as_deref().unwrap_or("");
    let alt = node.alt.as_deref().unwrap_or("");
    let title = node.title.as_deref().unwrap_or("");
    let caption = node.caption.as_deref().unwrap_or("");
    let card_width = node.card_width.as_deref().unwrap_or("regular");

    if src.trim().is_empty() {
        return String::new();
    }

    // Resolve internal paths/placeholders
    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    let src = if src.starts_with("__GHOST_URL__") {
        src.replace("__GHOST_URL__", ghost_url_base)
    } else if src.starts_with("/content/images/") {
        format!("{}{}", ghost_url_base, src)
    } else if src.starts_with('/') {
        format!("{}{}", ghost_url_base, src)
    } else if src.starts_with("http") {
        src.to_string()
    } else {
        format!("{}/content/images/{}", ghost_url_base, src)
    };

    let mut figure_classes = String::from("kg-card kg-image-card");
    if card_width != "regular" {
        figure_classes.push_str(&format!(" kg-width-{}", card_width));
    }
    if !caption.is_empty() {
        figure_classes.push_str(" kg-card-hascaption");
    }

    let safe_url = |raw: &str| -> String {
        let lower = raw.trim().to_lowercase();
        if lower.starts_with("javascript:")
            || lower.starts_with("vbscript:")
            || lower.starts_with("data:")
        {
            "#".to_string()
        } else {
            escape_html(raw)
        }
    };

    let mut img_attrs = format!(
        "src=\"{}\" class=\"kg-image\" alt=\"{}\" loading=\"lazy\"",
        safe_url(&src),
        escape_html(alt)
    );

    if !title.is_empty() {
        img_attrs.push_str(&format!(" title=\"{}\"", escape_html(title)));
    }

    if let (Some(w), Some(h)) = (node.width, node.height) {
        img_attrs.push_str(&format!(" width=\"{}\" height=\"{}\"", w, h));
    }

    let mut inner_html = format!("<img {}>", img_attrs);
    if let Some(href) = &node.href {
        if !href.is_empty() {
            inner_html = format!("<a href=\"{}\">{}</a>", safe_url(href), inner_html);
        }
    }

    let mut html = format!(
        "<figure class=\"{}\">{}</figure>",
        figure_classes, inner_html
    );

    if !caption.is_empty() {
        html = format!(
            "<figure class=\"{}\">{}<figcaption>{}</figcaption></figure>",
            figure_classes, inner_html, caption
        );
    }

    html
}

/// Email version of image rendering - resizes to 600px max for Outlook,
/// drops srcset/sizes which email clients don't support.
pub fn render_image_email(node: &ImageNode) -> String {
    let src = node.src.as_deref().unwrap_or("");
    let alt = node.alt.as_deref().unwrap_or("");
    let title = node.title.as_deref().unwrap_or("");
    let caption = node.caption.as_deref().unwrap_or("");
    let card_width = node.card_width.as_deref().unwrap_or("regular");

    if src.trim().is_empty() {
        return String::new();
    }

    // Resolve __GHOST_URL__ placeholder to actual URL
    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');
    let src = if src.starts_with("__GHOST_URL__") {
        src.replace("__GHOST_URL__", ghost_url_base)
    } else if src.starts_with("/content/images/") {
        format!("{}{}", ghost_url_base, src)
    } else if src.starts_with('/') {
        format!("{}{}", ghost_url_base, src)
    } else if src.starts_with("http") {
        src.to_string()
    } else {
        format!("{}/content/images/{}", ghost_url_base, src)
    };
    let src = src.as_str();

    let mut figure_classes = String::from("kg-card kg-image-card");
    if card_width != "regular" {
        figure_classes.push_str(&format!(" kg-width-{}", card_width));
    }
    if !caption.is_empty() {
        figure_classes.push_str(" kg-card-hascaption");
    }

    // Resize to 600px max width for Outlook compatibility
    let (email_width, email_height) = if let (Some(w), Some(h)) = (node.width, node.height) {
        if w >= 600 {
            let ratio = 600.0 / w as f64;
            (600, (h as f64 * ratio).round() as i32)
        } else {
            (w, h)
        }
    } else {
        (0, 0)
    };

    let mut img_attrs = format!("src=\"{}\" class=\"kg-image\" alt=\"{}\"", src, alt);

    if !title.is_empty() {
        img_attrs.push_str(&format!(" title=\"{}\"", title));
    }

    if email_width > 0 {
        img_attrs.push_str(&format!(
            " width=\"{}\" height=\"{}\"",
            email_width, email_height
        ));
    }

    // No srcset or sizes for email - email clients don't support them

    let mut html = if !caption.is_empty() {
        format!(
            "<figure class=\"{}\">\n<img {}>\n<figcaption>{}</figcaption>\n</figure>",
            figure_classes, img_attrs, caption
        )
    } else {
        format!(
            "<figure class=\"{}\">\n<img {}>\n</figure>",
            figure_classes, img_attrs
        )
    };

    if let Some(href) = &node.href {
        if !href.is_empty() {
            html = format!(
                "<figure class=\"{}\">\n<a href=\"{}\"><img {}></a>\n</figure>",
                figure_classes, href, img_attrs
            );
        }
    }

    html
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub src: Option<String>,
    pub caption: Option<String>,
    pub title: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub preload: Option<String>,
    pub html: Option<String>,
    #[serde(rename = "thumbnailSrc")]
    pub thumbnail_src: Option<String>,
    #[serde(rename = "customThumbnailSrc")]
    pub custom_thumbnail_src: Option<String>,
    #[serde(rename = "cardWidth")]
    pub card_width: Option<String>,
}

pub fn render_video(node: &VideoNode) -> String {
    let src = node.src.as_deref().unwrap_or("");
    let caption = node.caption.as_deref().unwrap_or("");
    let width = node.width.unwrap_or(0);
    let height = node.height.unwrap_or(0);

    if src.trim().is_empty() && node.html.as_deref().unwrap_or("").is_empty() {
        return String::new();
    }

    let mut html = if let Some(video_html) = &node.html {
        video_html.clone()
    } else {
        format!(
            "<video src=\"{}\"{} {} preload=\"{}\"></video>",
            src,
            if width > 0 {
                format!(" width=\"{}\"", width)
            } else {
                String::new()
            },
            if height > 0 {
                format!(" height=\"{}\"", height)
            } else {
                String::new()
            },
            node.preload.as_deref().unwrap_or("auto")
        )
    };

    if !caption.is_empty() {
        html = format!("<figure class=\"kg-card kg-video-card kg-card-hascaption\">{}<figcaption>{}</figcaption></figure>", html, caption);
    } else {
        html = format!("<figure class=\"kg-card kg-video-card\">{}</figure>", html);
    }

    html
}

/// Email version of video rendering - shows a thumbnail with play button overlay
/// that links to the post URL, since videos can't play inline in emails.
pub fn render_video_email(node: &VideoNode, post_url: &str) -> String {
    let src = node.src.as_deref().unwrap_or("");
    let caption = node.caption.as_deref().unwrap_or("");

    if src.trim().is_empty() && node.html.as_deref().unwrap_or("").is_empty() {
        return String::new();
    }

    let width = node.width.unwrap_or(600);
    let height = node.height.unwrap_or(400);
    let thumbnail_src = node
        .custom_thumbnail_src
        .as_deref()
        .or(node.thumbnail_src.as_deref())
        .unwrap_or("");

    // Build card classes
    let mut card_classes = vec!["kg-card", "kg-video-card"];
    if let Some(cw) = &node.card_width {
        if !cw.is_empty() {
            card_classes.push("kg-width-wide");
        }
    }
    if !caption.is_empty() {
        card_classes.push("kg-card-hascaption");
    }
    let card_classes_str = card_classes.join(" ");

    let email_max_width: i32 = 600;
    let aspect_ratio = width as f64 / height as f64;
    let email_spacer_width = (email_max_width as f64 / 4.0).round() as i32;
    let email_spacer_height = (email_max_width as f64 / aspect_ratio).round() as i32;
    let poster_spacer_src = format!(
        "https://img.spacergif.org/v1/{}x{}/0a/spacer.png",
        email_spacer_width, email_spacer_height
    );

    // Outlook VML fallback calculations
    let outlook_circle_left = (email_max_width / 2) - 39;
    let outlook_circle_top = (email_spacer_height / 2) - 39;
    let outlook_play_left = (email_max_width / 2) - 11;
    let outlook_play_top = (email_spacer_height / 2) - 17;

    let caption_html = if !caption.is_empty() {
        format!("<figcaption>{}</figcaption>", caption)
    } else {
        String::new()
    };

    format!(
        concat!(
            "<figure class=\"{card_classes}\">\n",
            "<!--[if !mso !vml]-->\n",
            "<a class=\"kg-video-preview\" href=\"{post_url}\" aria-label=\"Play video\" style=\"mso-hide: all\">\n",
            "    <table cellpadding=\"0\" cellspacing=\"0\" border=\"0\" width=\"100%\" background=\"{thumb}\" role=\"presentation\" style=\"background: url('{thumb}') left top / cover; mso-hide: all\">\n",
            "        <tr style=\"mso-hide: all\">\n",
            "            <td width=\"25%\" style=\"visibility: hidden; mso-hide: all\">\n",
            "                <img src=\"{spacer}\" alt=\"\" width=\"100%\" border=\"0\" style=\"display:block; height: auto; opacity: 0; visibility: hidden; mso-hide: all;\">\n",
            "            </td>\n",
            "            <td width=\"50%\" align=\"center\" valign=\"middle\" style=\"vertical-align: middle; mso-hide: all;\">\n",
            "                <div class=\"kg-video-play-button\" style=\"mso-hide: all\"><div style=\"mso-hide: all\"></div></div>\n",
            "            </td>\n",
            "            <td width=\"25%\" style=\"mso-hide: all\">&nbsp;</td>\n",
            "        </tr>\n",
            "    </table>\n",
            "</a>\n",
            "<!--[endif]-->\n",
            "<!--[if vml]>\n",
            "<v:group xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:w=\"urn:schemas-microsoft-com:office:word\" coordsize=\"{max_w},{spacer_h}\" coordorigin=\"0,0\" href=\"{post_url}\" style=\"width:{max_w}px;height:{spacer_h}px;\">\n",
            "    <v:rect fill=\"t\" stroked=\"f\" style=\"position:absolute;width:{max_w};height:{spacer_h};\"><v:fill src=\"{thumb}\" type=\"frame\"/></v:rect>\n",
            "    <v:oval fill=\"t\" strokecolor=\"white\" strokeweight=\"4px\" style=\"position:absolute;left:{ol_cl};top:{ol_ct};width:78;height:78\"><v:fill color=\"black\" opacity=\"30%\" /></v:oval>\n",
            "    <v:shape coordsize=\"24,32\" path=\"m,l,32,24,16,xe\" fillcolor=\"white\" stroked=\"f\" style=\"position:absolute;left:{ol_pl};top:{ol_pt};width:30;height:34;\" />\n",
            "</v:group>\n",
            "<![endif]-->\n",
            "{caption}\n",
            "</figure>",
        ),
        card_classes = card_classes_str,
        post_url = post_url,
        thumb = thumbnail_src,
        spacer = poster_spacer_src,
        max_w = email_max_width,
        spacer_h = email_spacer_height,
        ol_cl = outlook_circle_left,
        ol_ct = outlook_circle_top,
        ol_pl = outlook_play_left,
        ol_pt = outlook_play_top,
        caption = caption_html,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub src: Option<String>,
    pub title: Option<String>,
    pub duration: Option<f64>,
}

pub fn render_audio(node: &AudioNode) -> String {
    let src = node.src.as_deref().unwrap_or("");

    if src.trim().is_empty() {
        return String::new();
    }

    let title = node.title.as_deref().unwrap_or("");
    let lower_src = src.trim().to_lowercase();
    let safe_src = if lower_src.starts_with("javascript:")
        || lower_src.starts_with("vbscript:")
        || lower_src.starts_with("data:")
    {
        String::new()
    } else {
        escape_html(src)
    };

    if title.is_empty() {
        format!("<audio src=\"{}\"></audio>", safe_src)
    } else {
        format!(
            "<figure class=\"kg-card kg-audio-card\"><audio src=\"{}\"></audio><figcaption>{}</figcaption></figure>",
            safe_src,
            escape_html(title)
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeBlockNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub language: Option<String>,
    #[serde(default)]
    pub children: Vec<LexicalNode>,
}

pub fn render_codeblock(node: &CodeBlockNode) -> String {
    let language = node.language.as_deref().unwrap_or("");

    let mut code_content = String::new();
    for child in &node.children {
        if let LexicalNode::Text(t) = child {
            if let Some(text) = &t.text {
                code_content.push_str(text);
            }
        }
    }

    if language.is_empty() {
        format!(
            "<pre><code>{}</code></pre>",
            utils::escape_html(&code_content)
        )
    } else {
        format!(
            "<pre><code class=\"language-{}\">{}</code></pre>",
            language,
            utils::escape_html(&code_content)
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HtmlNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub html: Option<String>,
}

pub fn render_html(node: &HtmlNode) -> String {
    node.html.clone().unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub url: Option<String>,
    pub metadata: Option<BookmarkMetadata>,
    pub caption: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub icon: Option<String>,
    pub thumbnail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub icon: Option<String>,
    pub thumbnail: Option<BookmarkThumbnail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkThumbnail {
    pub url: Option<String>,
}

pub fn render_bookmark(node: &BookmarkNode) -> String {
    let url = node.url.as_deref().unwrap_or("");

    if url.trim().is_empty() {
        return String::new();
    }

    let title = node
        .title
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.title.clone()))
        .unwrap_or_else(|| url.to_string());

    let description = node
        .description
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.description.clone()))
        .unwrap_or_default();

    let icon = node
        .icon
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.icon.clone()))
        .unwrap_or_default();

    let author = node
        .author
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.author.clone()))
        .unwrap_or_default();

    let publisher = node
        .publisher
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.publisher.clone()))
        .unwrap_or_default();

    let thumbnail_url = node
        .thumbnail
        .clone()
        .or_else(|| {
            node.metadata
                .as_ref()
                .and_then(|m| m.thumbnail.as_ref().and_then(|t| t.url.clone()))
        })
        .unwrap_or_default();

    let caption = node.caption.as_deref().unwrap_or("");

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    let icon_html = if !icon.is_empty() {
        let icon_src = if icon.starts_with("__GHOST_URL__") {
            icon.replace("__GHOST_URL__", ghost_url_base)
        } else {
            icon.clone()
        };
        format!(
            r#"<img class="kg-bookmark-icon" src="{}" alt="">"#,
            icon_src
        )
    } else {
        String::new()
    };

    // NOTE: Classes are REVERSED for theme backwards-compatibility!
    // publisher uses kg-bookmark-author class
    // author uses kg-bookmark-publisher class
    let metadata_items: Vec<String> = vec![
        if !icon_html.is_empty() {
            icon_html
        } else {
            String::new()
        },
        if !publisher.is_empty() {
            format!(r#"<span class="kg-bookmark-author">{}</span>"#, publisher)
        } else {
            String::new()
        },
        if !author.is_empty() {
            format!(r#"<span class="kg-bookmark-publisher">{}</span>"#, author)
        } else {
            String::new()
        },
    ];

    let metadata_html: String = metadata_items
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("");

    let thumbnail_html = if !thumbnail_url.is_empty() {
        let thumb_src = if thumbnail_url.starts_with("__GHOST_URL__") {
            thumbnail_url.replace("__GHOST_URL__", ghost_url_base)
        } else {
            thumbnail_url.clone()
        };
        format!(
            r#"<div class="kg-bookmark-thumbnail"><img src="{}" alt="" onerror="this.style.display = 'none'"></div>"#,
            thumb_src
        )
    } else {
        String::new()
    };

    let card_class = if !caption.is_empty() {
        "kg-card kg-bookmark-card kg-card-hascaption"
    } else {
        "kg-card kg-bookmark-card"
    };

    let description_html = if !description.is_empty() {
        format!(
            r#"<div class="kg-bookmark-description">{}</div>"#,
            description
        )
    } else {
        String::new()
    };

    let metadata_wrapper_html = if !metadata_html.is_empty() {
        format!(
            r#"<div class="kg-bookmark-metadata">{}</div>"#,
            metadata_html
        )
    } else {
        String::new()
    };

    let caption_html = if !caption.is_empty() {
        format!(r#"<figcaption>{}</figcaption>"#, caption)
    } else {
        String::new()
    };

    format!(
        "<figure class=\"{}\"><a class=\"kg-bookmark-container\" href=\"{}\"><div class=\"kg-bookmark-content\"><div class=\"kg-bookmark-title\">{}</div>{}{}</div>{}</a>{}</figure>",
        card_class,
        url,
        title,
        description_html,
        metadata_wrapper_html,
        thumbnail_html,
        caption_html
    )
}

/// Email version of bookmark rendering - uses table-based layout with
/// Outlook conditional comments for maximum email client compatibility.
pub fn render_bookmark_email(node: &BookmarkNode) -> String {
    let url = node.url.as_deref().unwrap_or("");

    if url.trim().is_empty() {
        return String::new();
    }

    let title = node
        .title
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.title.clone()))
        .unwrap_or_else(|| url.to_string());

    let description = node
        .description
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.description.clone()))
        .unwrap_or_default();

    let icon = node
        .icon
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.icon.clone()))
        .unwrap_or_default();

    let author = node
        .author
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.author.clone()))
        .unwrap_or_default();

    let publisher = node
        .publisher
        .clone()
        .or_else(|| node.metadata.as_ref().and_then(|m| m.publisher.clone()))
        .unwrap_or_default();

    let thumbnail_url = node
        .thumbnail
        .clone()
        .or_else(|| {
            node.metadata
                .as_ref()
                .and_then(|m| m.thumbnail.as_ref().and_then(|t| t.url.clone()))
        })
        .unwrap_or_default();

    let caption = node.caption.as_deref().unwrap_or("");

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    let resolve_url = |u: &str| -> String {
        if u.starts_with("__GHOST_URL__") {
            u.replace("__GHOST_URL__", ghost_url_base)
        } else {
            u.to_string()
        }
    };

    let caption_class = if !caption.is_empty() {
        " kg-card-hascaption"
    } else {
        ""
    };

    // Icon HTML for the non-Outlook version
    let icon_html = if !icon.is_empty() {
        format!(
            r#"<img class="kg-bookmark-icon" src="{}" alt="">"#,
            resolve_url(&icon)
        )
    } else {
        String::new()
    };

    // Publisher/Author spans (classes reversed for backwards compat)
    let publisher_html = if !publisher.is_empty() {
        format!(
            r#"<span class="kg-bookmark-author" src="{}">{}</span>"#,
            publisher, publisher
        )
    } else {
        String::new()
    };

    let author_html = if !author.is_empty() {
        format!(
            r#"<span class="kg-bookmark-publisher" src="{}">{}</span>"#,
            author, author
        )
    } else {
        String::new()
    };

    let thumbnail_html = if !thumbnail_url.is_empty() {
        let thumb_src = resolve_url(&thumbnail_url);
        format!(
            concat!(
                r#"<div class="kg-bookmark-thumbnail" style="background-image: url('{thumb}')">"#,
                r#"<img src="{thumb}" alt="" onerror="this.style.display='none'"></div>"#,
            ),
            thumb = thumb_src,
        )
    } else {
        String::new()
    };

    let caption_html_out = if !caption.is_empty() {
        format!("<figcaption>{}</figcaption>", caption)
    } else {
        String::new()
    };

    // Outlook icon for VML fallback
    let outlook_icon_html = if !icon.is_empty() {
        format!(
            concat!(
                r#"<td valign="middle" class="kg-bookmark-icon--outlook" style="padding-right: 8px; font-size: 0; line-height: 1.5em;">"#,
                r#"<a href="{url}" style="text-decoration: none; color: #15212A;">"#,
                r#"<img src="{icon}" width="22" height="22" alt=" ">"#,
                r#"</a></td>"#,
            ),
            url = url,
            icon = resolve_url(&icon),
        )
    } else {
        String::new()
    };

    let outlook_author_sep = if !author.is_empty() {
        "&nbsp;&#x2022;&nbsp;"
    } else {
        ""
    };

    format!(
        concat!(
            "<!--[if !mso !vml]-->\n",
            "<figure class=\"kg-card kg-bookmark-card{caption_class}\">\n",
            "    <a class=\"kg-bookmark-container\" href=\"{url}\">\n",
            "        <div class=\"kg-bookmark-content\">\n",
            "            <div class=\"kg-bookmark-title\">{title}</div>\n",
            "            <div class=\"kg-bookmark-description\">{description}</div>\n",
            "            <div class=\"kg-bookmark-metadata\">\n",
            "                {icon}{publisher_span}{author_span}\n",
            "            </div>\n",
            "        </div>\n",
            "        {thumbnail}\n",
            "    </a>\n",
            "    {caption}\n",
            "</figure>\n",
            "<!--[endif]-->\n",
            "<!--[if vml]>\n",
            "<table class=\"kg-card kg-bookmark-card--outlook\" style=\"margin: 0; padding: 0; width: 100%; border: 1px solid #e5eff5; background: #ffffff; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Oxygen, Ubuntu, Cantarell, 'Open Sans', 'Helvetica Neue', sans-serif; border-collapse: collapse; border-spacing: 0;\" width=\"100%\">\n",
            "    <tr>\n",
            "        <td width=\"100%\" style=\"padding: 20px;\">\n",
            "            <table style=\"margin: 0; padding: 0; border-collapse: collapse; border-spacing: 0;\">\n",
            "                <tr>\n",
            "                    <td class=\"kg-bookmark-title--outlook\">\n",
            "                        <a href=\"{url}\" style=\"text-decoration: none; color: #15212A; font-size: 15px; line-height: 1.5em; font-weight: 600;\">\n",
            "                            {title}\n",
            "                        </a>\n",
            "                    </td>\n",
            "                </tr>\n",
            "                <tr>\n",
            "                    <td>\n",
            "                        <div class=\"kg-bookmark-description--outlook\">\n",
            "                            <a href=\"{url}\" style=\"text-decoration: none; margin-top: 12px; color: #738a94; font-size: 13px; line-height: 1.5em; font-weight: 400;\">\n",
            "                                {description}\n",
            "                            </a>\n",
            "                        </div>\n",
            "                    </td>\n",
            "                </tr>\n",
            "                <tr>\n",
            "                    <td class=\"kg-bookmark-metadata--outlook\" style=\"padding-top: 14px; color: #15212A; font-size: 13px; font-weight: 400; line-height: 1.5em;\">\n",
            "                        <table style=\"margin: 0; padding: 0; border-collapse: collapse; border-spacing: 0;\">\n",
            "                            <tr>\n",
            "                                {outlook_icon}\n",
            "                                <td valign=\"middle\" class=\"kg-bookmark-byline--outlook\">\n",
            "                                    <a href=\"{url}\" style=\"text-decoration: none; color: #15212A;\">\n",
            "                                        {publisher}\n",
            "                                        {outlook_author_sep}\n",
            "                                        {author}\n",
            "                                    </a>\n",
            "                                </td>\n",
            "                            </tr>\n",
            "                        </table>\n",
            "                    </td>\n",
            "                </tr>\n",
            "            </table>\n",
            "        </td>\n",
            "    </tr>\n",
            "</table>\n",
            "<div class=\"kg-bookmark-spacer--outlook\" style=\"height: 1.5em;\">&nbsp;</div>\n",
            "<![endif]-->",
        ),
        caption_class = caption_class,
        url = url,
        title = title,
        description = description,
        icon = icon_html,
        publisher_span = publisher_html,
        author_span = author_html,
        thumbnail = thumbnail_html,
        caption = caption_html_out,
        outlook_icon = outlook_icon_html,
        publisher = publisher,
        outlook_author_sep = outlook_author_sep,
        author = author,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbedNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub url: Option<String>,
    pub html: Option<String>,
    #[serde(rename = "embedType")]
    pub embed_type: Option<String>,
    pub metadata: Option<EmbedMetadata>,
    pub caption: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbedMetadata {
    pub thumbnail_url: Option<String>,
    pub thumbnail_width: Option<i32>,
    pub thumbnail_height: Option<i32>,
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub provider_name: Option<String>,
}

pub fn render_embed(node: &EmbedNode) -> String {
    if let Some(html) = &node.html {
        if !html.is_empty() {
            return format!("<figure class=\"kg-card kg-embed-card\">{}</figure>", html);
        }
    }

    let url = node.url.as_deref().unwrap_or("");
    if url.is_empty() {
        return String::new();
    }

    format!(
        "<figure class=\"kg-card kg-embed-card\"><blockquote class=\"embedly-card\" data-card-controls=\"0\"><a href=\"{}\"></a></blockquote></figure>",
        url
    )
}

/// Email version of embed rendering.
/// For video embeds with thumbnails: renders a clickable thumbnail with play button overlay.
/// For other embeds: passes through the raw HTML (email clients will strip iframes/scripts).
pub fn render_embed_email(node: &EmbedNode) -> String {
    let url = node.url.as_deref().unwrap_or("");
    let embed_type = node.embed_type.as_deref().unwrap_or("");
    let caption = node.caption.as_deref().unwrap_or("");

    // For video embeds with thumbnail metadata, render a clickable thumbnail
    if embed_type == "video" {
        if let Some(ref metadata) = node.metadata {
            if let Some(ref thumbnail_url) = metadata.thumbnail_url {
                if !thumbnail_url.is_empty() && !url.is_empty() {
                    let thumb_width = metadata.thumbnail_width.unwrap_or(480);
                    let thumb_height = metadata.thumbnail_height.unwrap_or(270);

                    let email_max_width = 600;
                    let aspect_ratio = thumb_width as f64 / thumb_height as f64;
                    let spacer_width = email_max_width / 4;
                    let spacer_height = (email_max_width as f64 / aspect_ratio).round() as i32;

                    let play_oval_left = (email_max_width / 2) - 39;
                    let play_oval_top = (spacer_height / 2) - 39;
                    let play_shape_left = (email_max_width / 2) - 11;
                    let play_shape_top = (spacer_height / 2) - 17;

                    let mut html = format!(
                        r#"<figure class="kg-card kg-embed-card">
<!--[if !mso !vml]-->
<a class="kg-video-preview" href="{url}" aria-label="Play video" style="mso-hide: all">
    <table cellpadding="0" cellspacing="0" border="0" width="100%" background="{thumbnail_url}" role="presentation" style="background: url('{thumbnail_url}') left top / cover; mso-hide: all">
        <tr style="mso-hide: all">
            <td width="25%" style="visibility: hidden; mso-hide: all">
                <img src="https://img.spacergif.org/v1/{spacer_width}x{spacer_height}/0a/spacer.png" alt="" width="100%" border="0" style="display:block; height: auto; opacity: 0; visibility: hidden; mso-hide: all;">
            </td>
            <td width="50%" align="center" valign="middle" style="vertical-align: middle; mso-hide: all;">
                <div class="kg-video-play-button" style="mso-hide: all"><div style="mso-hide: all"></div></div>
            </td>
            <td width="25%" style="mso-hide: all">&nbsp;</td>
        </tr>
    </table>
</a>
<!--[endif]-->

<!--[if vml]>
<v:group xmlns:v="urn:schemas-microsoft-com:vml" xmlns:w="urn:schemas-microsoft-com:office:word" coordsize="{email_max_width},{spacer_height}" coordorigin="0,0" href="{url}" style="width:{email_max_width}px;height:{spacer_height}px;">
    <v:rect fill="t" stroked="f" style="position:absolute;width:{email_max_width};height:{spacer_height};"><v:fill src="{thumbnail_url}" type="frame"/></v:rect>
    <v:oval fill="t" strokecolor="white" strokeweight="4px" style="position:absolute;left:{play_oval_left};top:{play_oval_top};width:78;height:78"><v:fill color="black" opacity="30%" /></v:oval>
    <v:shape coordsize="24,32" path="m,l,32,24,16,xe" fillcolor="white" stroked="f" style="position:absolute;left:{play_shape_left};top:{play_shape_top};width:30;height:34;" />
</v:group>
<![endif]-->"#
                    );

                    if !caption.is_empty() {
                        html.push_str(&format!("\n<figcaption>{}</figcaption>", caption));
                    }

                    html.push_str("\n</figure>");
                    return html;
                }
            }
        }
    }

    // For non-video embeds or video without thumbnail, pass through the HTML
    // (Twitter blockquotes will show as text, iframes will be stripped by email clients)
    if let Some(html) = &node.html {
        if !html.is_empty() {
            let mut figure_classes = "kg-card kg-embed-card".to_string();
            if !caption.is_empty() {
                figure_classes.push_str(" kg-card-hascaption");
            }
            let caption_html = if !caption.is_empty() {
                format!("<figcaption>{}</figcaption>", caption)
            } else {
                String::new()
            };
            return format!(
                "<figure class=\"{}\">{}{}</figure>",
                figure_classes, html, caption_html
            );
        }
    }

    if url.is_empty() {
        return String::new();
    }

    // Fallback: just link to the URL
    format!(
        "<figure class=\"kg-card kg-embed-card\"><a href=\"{}\">{}</a></figure>",
        url, url
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub src: Option<String>,
    pub title: Option<String>,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub size: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileCardNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub src: Option<String>,
    pub title: Option<String>,
    #[serde(rename = "fileName")]
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub size: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub children: Vec<LexicalNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableRowNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub children: Vec<LexicalNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableCellNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub children: Vec<LexicalNode>,
    #[serde(rename = "colSpan")]
    pub col_span: Option<i32>,
    #[serde(rename = "rowSpan")]
    pub row_span: Option<i32>,
    #[serde(rename = "headerState")]
    pub header_state: Option<i32>,
}

pub fn render_file(node: &FileNode) -> String {
    let src = node.src.as_deref().unwrap_or("");
    let title = node.title.as_deref().unwrap_or("");
    let file_name = node.file_name.as_deref().unwrap_or("");
    let size = node.size.as_deref().unwrap_or("");

    if src.trim().is_empty() {
        return String::new();
    }

    format!(
        "<figure class=\"kg-card kg-file-card\"><a href=\"{}\" class=\"kg-file-card-container\"><div class=\"kg-file-card-icon\"><svg viewBox=\"0 0 24 24\"><path d=\"M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z\"></path><polyline points=\"14 2 14 8 20 8\"></polyline></svg></div><div class=\"kg-file-card-info\"><div class=\"kg-file-card-title\">{}</div><div class=\"kg-file-card-meta\">{}{}</div></div></a></figure>",
        src,
        if !title.is_empty() { title } else { file_name },
        file_name,
        if !size.is_empty() { format!(" · {}", size) } else { String::new() }
    )
}

pub fn render_file_card(node: &FileCardNode) -> String {
    let src = node.src.as_deref().unwrap_or("");
    let title = node.title.as_deref().unwrap_or("");
    let file_name = node.file_name.as_deref().unwrap_or("");
    let size = node.size.as_deref().unwrap_or("");

    if src.trim().is_empty() {
        return String::new();
    }

    format!(
        "<figure class=\"kg-card kg-file-card\"><a href=\"{}\" class=\"kg-file-card-container\"><div class=\"kg-file-card-icon\"><svg viewBox=\"0 0 24 24\"><path d=\"M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z\"></path><polyline points=\"14 2 14 8 20 8\"></polyline></svg></div><div class=\"kg-file-card-info\"><div class=\"kg-file-card-title\">{}</div><div class=\"kg-file-card-meta\">{}{}</div></div></a></figure>",
        src,
        if !title.is_empty() { title } else { file_name },
        file_name,
        if !size.is_empty() { format!(" · {}", size) } else { String::new() }
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GalleryNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub images: Option<Vec<GalleryImage>>,
    pub caption: Option<String>,
    pub layout: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GalleryImage {
    pub src: Option<String>,
    #[serde(rename = "fileName")]
    pub file_name: Option<String>,
    pub alt: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub caption: Option<String>,
    pub title: Option<String>,
}

pub fn render_gallery(node: &GalleryNode) -> String {
    let images = node.images.as_deref().unwrap_or(&[]);

    let valid_images: Vec<_> = images
        .iter()
        .filter(|img| img.src.is_some())
        .collect();

    if valid_images.is_empty() {
        return String::new();
    }

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    const MAX_IMG_PER_ROW: usize = 3;
    let num_images = valid_images.len();

    let mut rows: Vec<Vec<_>> = Vec::new();
    for (idx, img) in valid_images.iter().enumerate() {
        let mut row_idx = idx / MAX_IMG_PER_ROW;

        // Handle special case: when there's more than 1 image and (n % 3 == 1),
        // the second-to-last image moves to the next row
        if num_images > 1 && (num_images % MAX_IMG_PER_ROW == 1) && idx == num_images - 2 {
            row_idx += 1;
        }

        if rows.len() <= row_idx {
            rows.push(Vec::new());
        }
        rows[row_idx].push(*img);
    }

    let mut container_html = String::new();

    for row in &rows {
        container_html.push_str("<div class=\"kg-gallery-row\">");

        for img in row {
            let src = img.src.as_deref().unwrap_or("");
            let alt = img.alt.as_deref().unwrap_or("");
            let title = img.title.as_deref().unwrap_or("");
            let width = img.width.unwrap_or(0);
            let height = img.height.unwrap_or(0);

            let src = src.to_string();

            // If the URL is just a relative path, ensure we prepend the ghost URL
            let src = if src.starts_with("__GHOST_URL__") {
                src.replace("__GHOST_URL__", ghost_url_base)
            } else if src.starts_with("/content/images/") {
                format!("{}{}", ghost_url_base, src)
            } else if src.starts_with('/') {
                format!(
                    "{}{}",
                    ghost_url_base,
                    src.trim_start_matches('/')
                )
            } else if src.starts_with("http") {
                src.to_string()
            } else {
                format!("{}/content/images/{}", ghost_url_base, src)
            };

            let title_attr = if !title.is_empty() {
                format!(r#" title="{}""#, title)
            } else {
                String::new()
            };

            container_html.push_str(&format!(
                r#"<div class="kg-gallery-image"><img src="{}" width="{}" height="{}" loading="lazy" alt="{}"{}></div>"#,
                src, width, height, alt, title_attr
            ));
        }

        container_html.push_str("</div>");
    }

    let caption = node.caption.as_deref().unwrap_or("");

    if !caption.is_empty() {
        format!(
            r#"<figure class="kg-card kg-gallery-card kg-width-wide kg-card-hascaption"><div class="kg-gallery-container">{}</div><figcaption>{}</figcaption></figure>"#,
            container_html, caption
        )
    } else {
        format!(
            r#"<figure class="kg-card kg-gallery-card kg-width-wide"><div class="kg-gallery-container">{}</div></figure>"#,
            container_html
        )
    }
}

/// Email version of gallery rendering — resizes images to 600px max width
/// and drops srcset/sizes which email clients don't support.
pub fn render_gallery_email(node: &GalleryNode) -> String {
    let images = node.images.as_deref().unwrap_or(&[]);

    let valid_images: Vec<_> = images
        .iter()
        .filter(|img| img.src.is_some() && img.width.is_some() && img.height.is_some())
        .collect();

    if valid_images.is_empty() {
        return String::new();
    }

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    const MAX_IMG_PER_ROW: usize = 3;
    let num_images = valid_images.len();

    let mut rows: Vec<Vec<_>> = Vec::new();
    for (idx, img) in valid_images.iter().enumerate() {
        let mut row_idx = idx / MAX_IMG_PER_ROW;

        if num_images > 1 && (num_images % MAX_IMG_PER_ROW == 1) && idx == num_images - 2 {
            row_idx += 1;
        }

        if rows.len() <= row_idx {
            rows.push(Vec::new());
        }
        rows[row_idx].push(*img);
    }

    let mut container_html = String::new();

    for row in &rows {
        container_html.push_str("<div class=\"kg-gallery-row\">");

        for img in row {
            let src = img.src.as_deref().unwrap_or("");
            let alt = img.alt.as_deref().unwrap_or("");
            let title = img.title.as_deref().unwrap_or("");
            let width = img.width.unwrap_or(0);
            let height = img.height.unwrap_or(0);

            let src = src.to_string();

            let src = if src.starts_with("__GHOST_URL__") {
                src.replace("__GHOST_URL__", ghost_url_base)
            } else if src.starts_with("/content/images/") {
                format!("{}{}", ghost_url_base, src)
            } else if src.starts_with('/') {
                format!(
                    "{}{}",
                    ghost_url_base,
                    src.trim_start_matches('/')
                )
            } else if src.starts_with("http") {
                src.to_string()
            } else {
                format!("{}/content/images/{}", ghost_url_base, src)
            };

            let src = if src.starts_with("__GHOST_URL__") {
                src.replace("__GHOST_URL__", ghost_url_base)
            } else {
                src
            };

            // Resize to 600px max width for email
            let (email_width, email_height) = if width > 600 {
                let ratio = 600.0 / width as f64;
                (600, (height as f64 * ratio).round() as i32)
            } else {
                (width, height)
            };

            let title_attr = if !title.is_empty() {
                format!(r#" title="{}""#, title)
            } else {
                String::new()
            };

            // No srcset or sizes for email
            container_html.push_str(&format!(
                r#"<div class="kg-gallery-image"><img src="{}" width="{}" height="{}" alt="{}"{}></div>"#,
                src, email_width, email_height, alt, title_attr
            ));
        }

        container_html.push_str("</div>");
    }

    let caption = node.caption.as_deref().unwrap_or("");

    if !caption.is_empty() {
        format!(
            r#"<figure class="kg-card kg-gallery-card kg-width-wide kg-card-hascaption"><div class="kg-gallery-container">{}</div><figcaption>{}</figcaption></figure>"#,
            container_html, caption
        )
    } else {
        format!(
            r#"<figure class="kg-card kg-gallery-card kg-width-wide"><div class="kg-gallery-container">{}</div></figure>"#,
            container_html
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalloutNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    #[serde(rename = "calloutText")]
    pub callout_text: Option<String>,
    #[serde(rename = "calloutEmoji")]
    pub callout_emoji: Option<String>,
    #[serde(rename = "backgroundColor")]
    pub background_color: Option<String>,
}

pub fn render_callout(node: &CalloutNode) -> String {
    let mut background_color = node.background_color.as_deref().unwrap_or("white");

    if background_color.is_empty()
        || !background_color
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-')
    {
        background_color = "white";
    }

    let callout_text = node.callout_text.as_deref().unwrap_or("");
    let callout_emoji = node.callout_emoji.as_deref().unwrap_or("");

    format!(
        "<div class=\"kg-card kg-callout-card kg-callout-card-{}\">{}<div class=\"kg-callout-text\">{}</div></div>",
        background_color,
        if !callout_emoji.is_empty() {
            format!("<div class=\"kg-callout-emoji\">{}</div>", callout_emoji)
        } else {
            String::new()
        },
        callout_text
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsideNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    #[serde(default)]
    pub children: Vec<LexicalNode>,
}

pub fn render_aside(node: &AsideNode) -> String {
    let mut content = String::new();
    for child in &node.children {
        content.push_str(&render_node_as_html(child));
    }
    format!("<aside>{}</aside>", content)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ButtonNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    #[serde(rename = "buttonText")]
    pub button_text: Option<String>,
    #[serde(rename = "buttonUrl")]
    pub button_url: Option<String>,
    pub alignment: Option<String>,
}

pub fn render_button(node: &ButtonNode) -> String {
    let button_url = node.button_url.as_deref().unwrap_or("");

    if button_url.trim().is_empty() {
        return String::new();
    }

    let button_text = node.button_text.as_deref().unwrap_or("Button Title");
    let alignment = node.alignment.as_deref().unwrap_or("center");

    // Build card classes - always include kg-card kg-button-card
    let card_classes = if alignment.is_empty() {
        "kg-card kg-button-card".to_string()
    } else {
        format!("kg-card kg-button-card kg-align-{}", alignment)
    };

    format!(
        "<div class=\"{}\"><a class=\"kg-btn kg-btn-accent\" href=\"{}\">{}</a></div>",
        card_classes, button_url, button_text
    )
}

/// Email version of button rendering - uses table-based layout for
/// reliable rendering across email clients.
pub fn render_button_email(node: &ButtonNode) -> String {
    let button_url = node.button_url.as_deref().unwrap_or("");

    if button_url.trim().is_empty() {
        return String::new();
    }

    let button_text = node.button_text.as_deref().unwrap_or("Button Title");
    let alignment = node.alignment.as_deref().unwrap_or("center");

    format!(
        concat!(
            "<p><div class=\"btn btn-accent\">\n",
            "<table border=\"0\" cellspacing=\"0\" cellpadding=\"0\" align=\"{alignment}\">\n",
            "    <tr>\n",
            "        <td align=\"center\">\n",
            "            <a href=\"{url}\">{text}</a>\n",
            "        </td>\n",
            "    </tr>\n",
            "</table>\n",
            "</div></p>",
        ),
        alignment = alignment,
        url = button_url,
        text = button_text,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub heading: Option<String>,
    pub content: Option<String>,
    #[serde(default)]
    pub children: Vec<LexicalNode>,
}

pub fn render_toggle(node: &ToggleNode) -> String {
    let heading = node.heading.as_deref().unwrap_or("");

    let content = if let Some(content_str) = &node.content {
        content_str.clone()
    } else {
        let mut content = String::new();
        for child in &node.children {
            content.push_str(&render_node_as_html(child));
        }
        content
    };

    format!(
        "<div class=\"kg-card kg-toggle-card\" data-kg-toggle-state=\"close\"><div class=\"kg-toggle-heading\"><h4 class=\"kg-toggle-heading-text\">{}</h4><button class=\"kg-toggle-card-icon\" aria-label=\"Expand toggle to read content\"><svg id=\"Regular\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path class=\"cls-1\" d=\"M23.25,7.311,12.53,18.03a.749.749,0,0,1-1.06,0L.75,7.311\"></path></svg></button></div><div class=\"kg-toggle-content\">{}</div></div>",
        heading, content
    )
}

/// Email version of toggle rendering - renders as a simple bordered box
/// with heading and content always visible (no interactive toggle in email).
pub fn render_toggle_email(node: &ToggleNode) -> String {
    let heading = node.heading.as_deref().unwrap_or("");

    let content = if let Some(content_str) = &node.content {
        content_str.clone()
    } else {
        let mut content = String::new();
        for child in &node.children {
            content.push_str(&render_node_as_html(child));
        }
        content
    };

    format!(
        concat!(
            "<div style=\"background: transparent; border: 1px solid rgba(124, 139, 154, 0.25); border-radius: 4px; padding: 20px; margin-bottom: 1.5em;\">\n",
            "    <h4 style=\"font-size: 1.375rem; font-weight: 600; margin-bottom: 8px; margin-top:0px\">{heading}</h4>\n",
            "    <div style=\"font-size: 1rem; line-height: 1.5; margin-bottom: -1.5em;\">{content}</div>\n",
            "</div>",
        ),
        heading = heading,
        content = content,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignupNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub text: Option<String>,
    #[serde(rename = "buttonText")]
    pub button_text: Option<String>,
    pub success: Option<String>,
    #[serde(rename = "signupUrl")]
    pub signup_url: Option<String>,
}

pub fn render_signup(node: &SignupNode) -> String {
    let text = node.text.as_deref().unwrap_or("");
    let button_text = node.button_text.as_deref().unwrap_or("Subscribe");
    let success = node.success.as_deref().unwrap_or("");
    let signup_url = node.signup_url.as_deref().unwrap_or("#");

    format!(
        "<div class=\"kg-card kg-signup-card\"><div class=\"kg-signup-content\"><p>{}</p></div><form class=\"kg-signup-form\" action=\"{}\" method=\"post\"><button class=\"kg-signup-button\">{}</button></form>{}</div>",
        text,
        signup_url,
        button_text,
        if !success.is_empty() { format!("<div class=\"kg-signup-success\" hidden>{}</div>", success) } else { String::new() }
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailCtaNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub button_text: Option<String>,
    pub button_url: Option<String>,
    #[serde(rename = "showButton")]
    pub show_button: Option<bool>,
    pub alignment: Option<String>,
}

pub fn render_email_cta(node: &EmailCtaNode) -> String {
    let button_text = node.button_text.as_deref().unwrap_or("Subscribe");
    let button_url = node.button_url.as_deref().unwrap_or("#");
    let show_button = node.show_button.unwrap_or(true);
    let alignment = node.alignment.as_deref().unwrap_or("center");

    let button_html = if show_button {
        format!(
            "<a href=\"{}\" class=\"kg-cta-button\">{}</a>",
            button_url, button_text
        )
    } else {
        String::new()
    };

    format!(
        "<div class=\"kg-card kg-cta-card kg-align-{}\">{}</div>",
        alignment, button_html
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub product_image_src: Option<String>,
    pub product_image_width: Option<i32>,
    pub product_image_height: Option<i32>,
    pub product_title: Option<String>,
    pub product_description: Option<String>,
    pub product_rating_enabled: Option<bool>,
    pub product_star_rating: Option<i32>,
    pub product_button_enabled: Option<bool>,
    pub product_button: Option<String>,
    pub product_slug: Option<String>,
}

pub fn render_product(node: &ProductNode) -> String {
    let title = node.product_title.as_deref().unwrap_or("");
    let description = node.product_description.as_deref().unwrap_or("");
    let image_src = node.product_image_src.as_deref().unwrap_or("");
    let image_width = node.product_image_width;
    let image_height = node.product_image_height;
    let rating_enabled = node.product_rating_enabled.unwrap_or(false);
    let star_rating = node.product_star_rating.unwrap_or(5);
    let button_enabled = node.product_button_enabled.unwrap_or(false);
    let button = node.product_button.as_deref().unwrap_or("");
    let slug = node.product_slug.as_deref().unwrap_or("");

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    let image_html = if !image_src.is_empty() {
        let src = if image_src.starts_with("__GHOST_URL__") {
            image_src.replace("__GHOST_URL__", ghost_url_base)
        } else if image_src.starts_with("/content/images/") {
            format!("{}{}", ghost_url_base, image_src)
        } else if image_src.starts_with('/') {
            format!(
                "{}{}",
                ghost_url_base,
                image_src.trim_start_matches('/')
            )
        } else if image_src.starts_with("http") {
            image_src.to_string()
        } else {
            format!("{}/content/images/products/{}", ghost_url_base, image_src)
        };

        let width_attr = image_width
            .map(|w| format!(r#" width="{}""#, w))
            .unwrap_or_default();
        let height_attr = image_height
            .map(|h| format!(r#" height="{}""#, h))
            .unwrap_or_default();

        format!(
            r#"<a href="/products/{}/"><img src="{}"{}{} class="kg-product-card-image" loading="lazy" /></a>"#,
            slug, src, width_attr, height_attr
        )
    } else {
        String::new()
    };

    let star_icon = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12.729,1.2l3.346,6.629,6.44.638a.805.805,0,0,1,.5,1.374l-5.3,5.253,1.965,7.138a.813.813,0,0,1-1.151.935L12,19.934,5.48,23.163a.813.813,0,0,1-1.151-.935L6.294,15.09.99,9.837a.805.805,0,0,1,.5-1.374l6.44-.638L11.271,1.2A.819.819,0,0,1,12.729,1.2Z"/></svg>"#;

    let rating_html = if rating_enabled {
        let stars: Vec<String> = (1..=5)
            .map(|i| {
                let active_class = if star_rating >= i {
                    "kg-product-card-rating-active"
                } else {
                    ""
                };
                format!(
                    r#"<span class="{} kg-product-card-rating-star">{}</span>"#,
                    active_class, star_icon
                )
            })
            .collect();

        format!(
            r#"<div class="kg-product-card-rating">{}</div>"#,
            stars.join("")
        )
    } else {
        String::new()
    };

    let button_html = if button_enabled && !button.is_empty() && !slug.is_empty() {
        format!(
            r#"<a href="/products/{}/" class="kg-product-card-button kg-product-card-btn-accent"><span>{}</span></a>"#,
            slug, button
        )
    } else {
        String::new()
    };

    if title.is_empty()
        && description.is_empty()
        && image_html.is_empty()
        && button_html.is_empty()
        && !rating_enabled
    {
        return String::new();
    }

    format!(
        r#"<div class="kg-card kg-product-card">
    <div class="kg-product-card-container">
        {}
        <div class="kg-product-card-title-container">
            <h4 class="kg-product-card-title">{}</h4>
        </div>
        {}
        <div class="kg-product-card-description">{}</div>
        {}
    </div>
</div>"#,
        image_html, title, rating_html, description, button_html
    )
}

/// Email version of product rendering - uses table-based layout with inline
/// styles. Star ratings use a static image instead of SVG.
pub fn render_product_email(node: &ProductNode) -> String {
    let title = node.product_title.as_deref().unwrap_or("");
    let description = node.product_description.as_deref().unwrap_or("");
    let image_src = node.product_image_src.as_deref().unwrap_or("");
    let image_width = node.product_image_width;
    let image_height = node.product_image_height;
    let rating_enabled = node.product_rating_enabled.unwrap_or(false);
    let star_rating = node.product_star_rating.unwrap_or(5);
    let button_enabled = node.product_button_enabled.unwrap_or(false);
    let button = node.product_button.as_deref().unwrap_or("");
    let slug = node.product_slug.as_deref().unwrap_or("");

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    if title.is_empty() && description.is_empty() && image_src.is_empty() {
        return String::new();
    }

    // Resolve image source
    let resolved_src = if !image_src.is_empty() {
        if image_src.starts_with("__GHOST_URL__") {
            image_src.replace("__GHOST_URL__", ghost_url_base)
        } else if image_src.starts_with("/content/images/") {
            format!("{}{}", ghost_url_base, image_src)
        } else if image_src.starts_with('/') {
            format!(
                "{}{}",
                ghost_url_base,
                image_src.trim_start_matches('/')
            )
        } else if image_src.starts_with("http") {
            image_src.to_string()
        } else {
            format!("{}/content/images/products/{}", ghost_url_base, image_src)
        }
    } else {
        String::new()
    };

    // Resize image dimensions for email (max 560px wide)
    let (email_width, email_height) = if let (Some(w), Some(h)) = (image_width, image_height) {
        if w >= 560 {
            let ratio = 560.0 / w as f64;
            (560, (h as f64 * ratio).round() as i32)
        } else {
            (w, h)
        }
    } else {
        (0, 0)
    };

    let image_html = if !resolved_src.is_empty() {
        let dim_attrs = if email_width > 0 {
            format!(r#" width="{}" height="{}""#, email_width, email_height)
        } else {
            String::new()
        };
        format!(
            concat!(
                "<tr>\n",
                "    <td align=\"center\" style=\"padding-top:0; padding-bottom:0; margin-bottom:0; padding-bottom:0;\">\n",
                "        <a href=\"/products/{slug}/\"><img src=\"{src}\"{dims} style=\"display: block; width: 100%; height: auto; max-width: 100%; border: none; padding-bottom: 16px;\" border=\"0\"/></a>\n",
                "    </td>\n",
                "</tr>",
            ),
            slug = slug,
            src = resolved_src,
            dims = dim_attrs,
        )
    } else {
        String::new()
    };

    let rating_html = if rating_enabled {
        format!(
            concat!(
                "<tr style=\"padding-top:0; padding-bottom:0; margin-bottom:0; padding-bottom:0;\">\n",
                "    <td valign=\"top\">\n",
                "        <img src=\"https://static.ghost.org/v4.0.0/images/star-rating-{rating}.png\" style=\"border: none; width: 96px;\" border=\"0\" />\n",
                "    </td>\n",
                "</tr>",
            ),
            rating = star_rating,
        )
    } else {
        String::new()
    };

    let button_html = if button_enabled && !button.is_empty() && !slug.is_empty() {
        format!(
            concat!(
                "<tr>\n",
                "    <td style=\"padding-top:0; padding-bottom:0; margin-bottom:0; padding-bottom:0;\">\n",
                "        <div class=\"btn btn-accent\" style=\"box-sizing: border-box;display: table;width: 100%;padding-top: 16px;\">\n",
                "            <a href=\"/products/{slug}/\" style=\"overflow-wrap: anywhere;border: solid 1px;border-radius: 5px;box-sizing: border-box;cursor: pointer;display: inline-block;font-size: 14px;font-weight: bold;margin: 0;padding: 0;text-decoration: none;color: #FFFFFF; width: 100%; text-align: center;\"><span style=\"display: block;padding: 12px 25px;\">{button}</span></a>\n",
                "        </div>\n",
                "    </td>\n",
                "</tr>",
            ),
            slug = slug,
            button = button,
        )
    } else {
        String::new()
    };

    format!(
        concat!(
            "<table cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"width:100%; padding:20px; border:1px solid #E9E9E9; border-radius: 5px; margin: 0 0 1.5em; width: 100%;\">\n",
            "{image}\n",
            "<tr>\n",
            "    <td valign=\"top\">\n",
            "        <h4 style=\"font-size: 22px !important; margin-top: 0 !important; margin-bottom: 0 !important; font-weight: 700;\">{title}</h4>\n",
            "    </td>\n",
            "</tr>\n",
            "{rating}\n",
            "<tr>\n",
            "    <td style=\"padding-top:0; padding-bottom:0; margin-bottom:0; padding-bottom:0;\">\n",
            "        <div style=\"padding-top: 8px; opacity: 0.7; font-size: 17px; line-height: 1.4; margin-bottom: -24px;\">{description}</div>\n",
            "    </td>\n",
            "</tr>\n",
            "{button}\n",
            "</table>",
        ),
        image = image_html,
        title = title,
        rating = rating_html,
        description = description,
        button = button_html,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductCollectionNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub collection_image_src: Option<String>,
    pub collection_image_width: Option<i32>,
    pub collection_image_height: Option<i32>,
    pub collection_title: Option<String>,
    pub collection_description: Option<String>,
    pub collection_button_enabled: Option<bool>,
    pub collection_button: Option<String>,
    pub collection_slug: Option<String>,
}

pub fn render_product_collection(node: &ProductCollectionNode) -> String {
    let title = node.collection_title.as_deref().unwrap_or("");
    let description = node.collection_description.as_deref().unwrap_or("");
    let image_src = node.collection_image_src.as_deref().unwrap_or("");
    let image_width = node.collection_image_width;
    let image_height = node.collection_image_height;
    let button_enabled = node.collection_button_enabled.unwrap_or(false);
    let button = node.collection_button.as_deref().unwrap_or("");
    let slug = node.collection_slug.as_deref().unwrap_or("");

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    let image_html = if !image_src.is_empty() {
        let src = if image_src.starts_with("__GHOST_URL__") {
            image_src.replace("__GHOST_URL__", ghost_url_base)
        } else if image_src.starts_with("/content/images/") {
            format!("{}{}", ghost_url_base, image_src)
        } else if image_src.starts_with('/') {
            format!(
                "{}{}",
                ghost_url_base,
                image_src.trim_start_matches('/')
            )
        } else if image_src.starts_with("http") {
            image_src.to_string()
        } else {
            format!("{}/content/images/products/{}", ghost_url_base, image_src)
        };

        let width_attr = image_width
            .map(|w| format!(r#" width="{}""#, w))
            .unwrap_or_default();
        let height_attr = image_height
            .map(|h| format!(r#" height="{}""#, h))
            .unwrap_or_default();

        format!(
            r#"<a href="/collections/{}/"><img src="{}"{}{} class="kg-product-card-image" loading="lazy" /></a>"#,
            slug, src, width_attr, height_attr
        )
    } else {
        String::new()
    };

    let button_html = if button_enabled && !button.is_empty() && !slug.is_empty() {
        format!(
            r#"<a href="/collections/{}/" class="kg-product-card-button kg-product-card-btn-accent"><span>{}</span></a>"#,
            slug, button
        )
    } else {
        String::new()
    };

    if title.is_empty() && description.is_empty() && image_html.is_empty() && button_html.is_empty()
    {
        return String::new();
    }

    format!(
        r#"<div class="kg-card kg-product-collection-card">
    <div class="kg-product-card-container">
        {}
        <div class="kg-product-card-title-container">
            <h4 class="kg-product-card-title">{}</h4>
        </div>
        <div class="kg-product-card-description">{}</div>
        {}
    </div>
</div>"#,
        image_html, title, description, button_html
    )
}

/// Email version of product collection rendering - uses table-based layout
/// with inline styles for email client compatibility.
pub fn render_product_collection_email(node: &ProductCollectionNode) -> String {
    let title = node.collection_title.as_deref().unwrap_or("");
    let description = node.collection_description.as_deref().unwrap_or("");
    let image_src = node.collection_image_src.as_deref().unwrap_or("");
    let image_width = node.collection_image_width;
    let image_height = node.collection_image_height;
    let slug = node.collection_slug.as_deref().unwrap_or("");

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    if title.is_empty() && description.is_empty() && image_src.is_empty() {
        return String::new();
    }

    // Resolve image source
    let resolved_src = if !image_src.is_empty() {
        if image_src.starts_with("__GHOST_URL__") {
            image_src.replace("__GHOST_URL__", ghost_url_base)
        } else if image_src.starts_with("/content/images/") {
            format!("{}{}", ghost_url_base, image_src)
        } else if image_src.starts_with('/') {
            format!(
                "{}{}",
                ghost_url_base,
                image_src.trim_start_matches('/')
            )
        } else if image_src.starts_with("http") {
            image_src.to_string()
        } else {
            format!("{}/content/images/products/{}", ghost_url_base, image_src)
        }
    } else {
        String::new()
    };

    // Resize image dimensions for email (max 560px wide)
    let (email_width, email_height) = if let (Some(w), Some(h)) = (image_width, image_height) {
        if w >= 560 {
            let ratio = 560.0 / w as f64;
            (560, (h as f64 * ratio).round() as i32)
        } else {
            (w, h)
        }
    } else {
        (0, 0)
    };

    let image_html = if !resolved_src.is_empty() {
        let dim_attrs = if email_width > 0 {
            format!(r#" width="{}" height="{}""#, email_width, email_height)
        } else {
            String::new()
        };
        format!(
            concat!(
                "<tr>\n",
                "    <td align=\"center\" style=\"padding-top:0; padding-bottom:0; margin-bottom:0; padding-bottom:0;\">\n",
                "        <a href=\"/collections/{slug}/\"><img src=\"{src}\"{dims} style=\"display: block; width: 100%; height: auto; max-width: 100%; border: none; padding-bottom: 16px;\" border=\"0\"/></a>\n",
                "    </td>\n",
                "</tr>",
            ),
            slug = slug,
            src = resolved_src,
            dims = dim_attrs,
        )
    } else {
        String::new()
    };

    format!(
        concat!(
            "<table cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"width:100%; padding:20px; border:1px solid #E9E9E9; border-radius: 5px; margin: 0 0 1.5em; width: 100%;\">\n",
            "{image}\n",
            "<tr>\n",
            "    <td valign=\"top\">\n",
            "        <h4 style=\"font-size: 22px !important; margin-top: 0 !important; margin-bottom: 0 !important; font-weight: 700;\">{title}</h4>\n",
            "    </td>\n",
            "</tr>\n",
            "<tr>\n",
            "    <td style=\"padding-top:0; padding-bottom:0; margin-bottom:0; padding-bottom:0;\">\n",
            "        <div style=\"padding-top: 8px; opacity: 0.7; font-size: 17px; line-height: 1.4; margin-bottom: -24px;\">{description}</div>\n",
            "    </td>\n",
            "</tr>\n",
            "</table>",
        ),
        image = image_html,
        title = title,
        description = description,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub collection: Option<String>,
    #[serde(alias = "postCount")]
    pub limit: Option<i32>,
    pub layout: Option<String>,
    pub columns: Option<i32>,
    pub header: Option<String>,
}

fn render_collection_placeholder(node: &CollectionNode) -> String {
    let collection = node.collection.as_deref().unwrap_or("latest");
    let limit = node.limit.unwrap_or(3);
    format!(
        "<div class=\"kg-card kg-collection-card\" data-collection=\"{}\" data-limit=\"{}\"></div>",
        collection, limit
    )
}

pub async fn render_collection(
    node: &CollectionNode,
    options: &crate::services::lexical_renderer::RenderOptions,
) -> String {
    let db = match &options.db_pool {
        Some(pool) => pool,
        None => return render_collection_placeholder(node),
    };

    let collection_slug = node.collection.as_deref().unwrap_or("latest");
    let limit = node.limit.unwrap_or(3);
    let layout = node.layout.as_deref().unwrap_or("grid");
    let columns = node.columns.unwrap_or(3);
    let header_title = node.header.as_deref().unwrap_or("");

    #[derive(sqlx::FromRow)]
    struct CollectionRow {
        id: String,
        r#type: String,
        filter: Option<String>,
    }

    #[derive(sqlx::FromRow)]
    struct PostRow {
        slug: Option<String>,
        title: Option<String>,
        feature_image: Option<String>,
        custom_excerpt: Option<String>,
        published_at: Option<chrono::NaiveDateTime>,
        plaintext: Option<String>,
        html: Option<String>,
    }

    // Attempt to query the collection from the database
    let collection_opt = sqlx::query_as::<_, CollectionRow>(
        "SELECT id, type, filter FROM collections WHERE slug = ? OR id = ?"
    )
    .bind(collection_slug)
    .bind(collection_slug)
    .fetch_optional(db)
    .await
    .ok()
    .flatten();

    let posts_result = if let Some(ref col) = collection_opt {
        if col.r#type == "manual" {
            sqlx::query_as::<_, PostRow>(
                r#"SELECT p.slug, p.title, p.feature_image, p.custom_excerpt, p.published_at, p.plaintext, p.html
                   FROM posts p
                   INNER JOIN collections_posts cp ON p.id = cp.post_id
                   WHERE cp.collection_id = ? AND p.type = 'post' AND p.status = 'published'
                   ORDER BY cp.sort_order ASC
                   LIMIT ?"#
            )
            .bind(&col.id)
            .bind(limit)
            .fetch_all(db)
            .await
        } else {
            // Automatic collection
            let mut query = r#"SELECT p.slug, p.title, p.feature_image, p.custom_excerpt, p.published_at, p.plaintext, p.html
                               FROM posts p
                               WHERE p.type = 'post' AND p.status = 'published'"#.to_string();

            let mut filters = if let Some(ref filter_str) = col.filter {
                crate::services::post_service::parse_filter(filter_str)
            } else {
                Vec::new()
            };

            if collection_slug == "featured" && !filters.iter().any(|f| f.field == "featured") {
                filters.push(crate::services::post_service::FilterClause {
                    field: "featured".to_string(),
                    operator: "=".to_string(),
                    value: "true".to_string(),
                });
            }

            let (filter_clause, filter_binds) = crate::services::post_service::build_filter_clause(&filters);
            query.push_str(&filter_clause);
            query.push_str(" ORDER BY p.published_at DESC LIMIT ?");

            let mut q = sqlx::query_as::<_, PostRow>(&query);
            for b in &filter_binds {
                q = q.bind(b);
            }
            q.bind(limit)
                .fetch_all(db)
                .await
        }
    } else {
        // Fallback default automatic collections (latest or featured)
        let mut query = r#"SELECT p.slug, p.title, p.feature_image, p.custom_excerpt, p.published_at, p.plaintext, p.html
                           FROM posts p
                           WHERE p.type = 'post' AND p.status = 'published'"#.to_string();

        let mut filters = Vec::new();
        if collection_slug == "featured" {
            filters.push(crate::services::post_service::FilterClause {
                field: "featured".to_string(),
                operator: "=".to_string(),
                value: "true".to_string(),
            });
        }

        let (filter_clause, filter_binds) = crate::services::post_service::build_filter_clause(&filters);
        query.push_str(&filter_clause);
        query.push_str(" ORDER BY p.published_at DESC LIMIT ?");

        let mut q = sqlx::query_as::<_, PostRow>(&query);
        for b in &filter_binds {
            q = q.bind(b);
        }
        q.bind(limit)
            .fetch_all(db)
            .await
    };

    let posts = match posts_result {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Failed to fetch collection posts: {}", e);
            return render_collection_placeholder(node);
        }
    };

    let site_url = options.site_url.as_deref().unwrap_or("");

    // Generate HTML for each post
    let posts_html: Vec<String> = posts.into_iter().map(|post| {
        let post_slug = post.slug.as_deref().unwrap_or("");
        let url = if site_url.is_empty() {
            format!("/{}", post_slug)
        } else {
            format!("{}/{}", site_url.trim_end_matches('/'), post_slug)
        };

        let title = post.title.as_deref().unwrap_or("Untitled");
        let excerpt = post.custom_excerpt.clone().or_else(|| {
            post.plaintext.as_ref().map(|plain| {
                if plain.chars().count() > 500 {
                    plain.chars().take(500).collect()
                } else {
                    plain.clone()
                }
            })
        }).unwrap_or_default();

        let img_src = post.feature_image.as_ref().map(|img| {
            let base_url = if site_url.is_empty() { "http://localhost:3000" } else { site_url };
            let replaced = img.replace("__GHOST_URL__", base_url.trim_end_matches('/'));
            if replaced.starts_with('/') {
                format!("{}{}", base_url.trim_end_matches('/'), replaced)
            } else {
                replaced
            }
        });

        let publish_date = if let Some(pd) = post.published_at {
            pd.format("%e %b %Y").to_string().trim().to_string()
        } else {
            String::new()
        };

        let image_count = post.html.as_ref().map(|h| h.matches("<img").count()).unwrap_or(0);
        let read_time = crate::helpers::reading_time::calculate_reading_time(
            post.plaintext.as_deref().unwrap_or(""),
            image_count,
        );

        let image_wrapper_class = "kg-collection-card-img";
        let image_class = format!(
            "{}{}",
            if layout == "grid" && (columns == 1 || columns == 2) { " aspect-video" } else { " aspect-[3/2]" },
            if img_src.is_none() { " invisible" } else { "" }
        );

        let img_tag = if let Some(src) = img_src {
            format!(
                "<div class=\"{}\"><img class=\"{}\" src=\"{}\" alt=\"{}\" /></div>",
                image_wrapper_class, image_class, src, title
            )
        } else {
            String::new()
        };

        let title_tag = if !title.is_empty() {
            format!("<h2 class=\"kg-collection-card-post-title\">{}</h2>", title)
        } else {
            String::new()
        };

        let excerpt_tag = if !excerpt.is_empty() {
            format!("<p class=\"kg-collection-card-post-excerpt\">{}</p>", excerpt)
        } else {
            String::new()
        };

        let date_tag = if !publish_date.is_empty() {
            format!("<p>{}</p>", publish_date)
        } else {
            String::new()
        };

        let read_time_tag = if read_time > 0 {
            format!("<p>&nbsp;&middot; {} min</p>", read_time)
        } else {
            String::new()
        };

        format!(
            r#"<a href="{url}" class="kg-collection-card-post-wrapper">
                <div class="kg-collection-card-post">
                    {img_tag}
                    <div class="kg-collection-card-content">
                        {title_tag}
                        {excerpt_tag}
                        <div class="kg-collection-card-post-meta">
                            {date_tag}
                            {read_time_tag}
                        </div>
                    </div>
                </div>
            </a>"#,
            url = url,
            img_tag = img_tag,
            title_tag = title_tag,
            excerpt_tag = excerpt_tag,
            date_tag = date_tag,
            read_time_tag = read_time_tag
        )
    }).collect();

    let card_class = "kg-card kg-collection-card kg-width-wide";
    let header_html = if !header_title.is_empty() {
        format!("<h4 class=\"kg-collection-card-title\">{}</h4>", header_title)
    } else {
        String::new()
    };

    let layout_class = if layout == "list" {
        " kg-collection-card-list"
    } else {
        " kg-collection-card-grid"
    };

    let col_class = if layout == "grid" {
        match columns {
            1 => " columns-1",
            2 => " columns-2",
            3 => " columns-3",
            4 => " columns-4",
            _ => "",
        }
    } else {
        ""
    };

    let collection_class = format!("kg-collection-card-feed{}{}", layout_class, col_class);

    format!(
        r#"<div class="{card_class}" data-kg-collection-slug="{slug}" data-kg-collection-limit="{limit}">
            {header_html}
            <div class="{collection_class}">
                {posts}
            </div>
        </div>"#,
        card_class = card_class,
        slug = collection_slug,
        limit = limit,
        header_html = header_html,
        collection_class = collection_class,
        posts = posts_html.join("")
    )
}

pub async fn render_table(
    renderer: &crate::services::lexical_renderer::LexicalRenderer,
    node: &TableNode,
    options: &crate::services::lexical_renderer::RenderOptions,
) -> String {
    let mut html = String::from("<div class=\"kg-card kg-table-card\"><table>");
    for child in &node.children {
        let (child_html, _) = renderer.export_node(child, options).await;
        html.push_str(&child_html);
    }
    html.push_str("</table></div>");
    html
}

pub async fn render_table_row(
    renderer: &crate::services::lexical_renderer::LexicalRenderer,
    node: &TableRowNode,
    options: &crate::services::lexical_renderer::RenderOptions,
) -> String {
    let mut html = String::from("<tr>");
    for child in &node.children {
        let (child_html, _) = renderer.export_node(child, options).await;
        html.push_str(&child_html);
    }
    html.push_str("</tr>");
    html
}

pub async fn render_table_cell(
    renderer: &crate::services::lexical_renderer::LexicalRenderer,
    node: &TableCellNode,
    options: &crate::services::lexical_renderer::RenderOptions,
) -> String {
    let tag = if node.header_state.unwrap_or(0) > 0 { "th" } else { "td" };
    let mut attrs = String::new();
    if let Some(cs) = node.col_span {
        if cs > 1 {
            attrs.push_str(&format!(" colspan=\"{}\"", cs));
        }
    }
    if let Some(rs) = node.row_span {
        if rs > 1 {
            attrs.push_str(&format!(" rowspan=\"{}\"", rs));
        }
    }

    let mut inner_html = String::new();
    for child in &node.children {
        let (child_html, _) = renderer.export_node(child, options).await;
        inner_html.push_str(&child_html);
    }

    format!("<{tag}{attrs}>{inner_html}</{tag}>")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeaderNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub alignment: Option<String>,
    pub button_text: Option<String>,
    pub button_enabled: Option<bool>,
    pub button_url: Option<String>,
    pub header: Option<String>,
    pub subheader: Option<String>,
    pub background_image_src: Option<String>,
    pub background_image_width: Option<i32>,
    pub background_image_height: Option<i32>,
    pub background_size: Option<String>,
    pub background_color: Option<String>,
    pub button_color: Option<String>,
    pub layout: Option<String>,
    pub text_color: Option<String>,
    pub button_text_color: Option<String>,
    pub swapped: Option<bool>,
    pub accent_color: Option<String>,
}

pub fn render_header(node: &HeaderNode) -> String {
    let alignment = node.alignment.as_deref().unwrap_or("center");
    let button_text = node.button_text.as_deref().unwrap_or("");
    let button_enabled = node.button_enabled.unwrap_or(false);
    let button_url = node.button_url.as_deref().unwrap_or("");
    let header = node.header.as_deref().unwrap_or("");
    let subheader = node.subheader.as_deref().unwrap_or("");
    let background_image_src = node.background_image_src.as_deref().unwrap_or("");
    let background_image_width = node.background_image_width;
    let background_image_height = node.background_image_height;
    let background_size = node.background_size.as_deref().unwrap_or("cover");
    let background_color = node.background_color.as_deref().unwrap_or("#ffffff");
    let button_color = node.button_color.as_deref().unwrap_or("accent");
    let layout = node.layout.as_deref().unwrap_or("center");
    let text_color = node.text_color.as_deref().unwrap_or("#000000");
    let button_text_color = node.button_text_color.as_deref().unwrap_or("#ffffff");
    let swapped = node.swapped.unwrap_or(false);
    let _accent_color = node.accent_color.as_deref().unwrap_or("#000000");

    let ghost_url =
        std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let ghost_url_base = ghost_url.trim_end_matches('/');

    // Build card classes
    let mut card_classes = vec![
        "kg-card".to_string(),
        "kg-header-card".to_string(),
        "kg-v2".to_string(),
    ];

    if layout != "split" {
        card_classes.push(format!("kg-width-{}", layout));
    }

    if layout == "split" {
        card_classes.push("kg-layout-split".to_string());
        card_classes.push("kg-width-full".to_string());
    }

    if swapped && layout == "split" {
        card_classes.push("kg-swapped".to_string());
    }

    if layout == "full" {
        card_classes.push("kg-content-wide".to_string());
    }

    if layout == "split" && background_size == "contain" {
        card_classes.push("kg-content-wide".to_string());
    }

    let card_classes_str = card_classes.join(" ");

    // Background accent and button accent
    let background_accent = if background_color == "accent" {
        "kg-style-accent"
    } else {
        ""
    };
    let button_accent = if button_color == "accent" {
        "kg-style-accent"
    } else {
        ""
    };

    let button_style = if button_color != "accent" {
        format!("background-color: {};", button_color)
    } else {
        String::new()
    };

    let alignment_class = if alignment == "center" {
        "kg-align-center"
    } else {
        ""
    };

    // Background image style
    let background_image_style =
        if background_color != "accent" && (background_image_src.is_empty() || layout == "split") {
            format!("background-color: {}", background_color)
        } else {
            String::new()
        };

    // Process background image
    let mut bg_image_html = String::new();

    if !background_image_src.is_empty() {
        let src = if background_image_src.starts_with("__GHOST_URL__") {
            background_image_src.replace("__GHOST_URL__", ghost_url_base)
        } else if background_image_src.starts_with("/content/images/") {
            format!("{}{}", ghost_url_base, background_image_src)
        } else if background_image_src.starts_with('/') {
            format!(
                "{}{}",
                ghost_url_base,
                background_image_src.trim_start_matches('/')
            )
        } else if background_image_src.starts_with("http") {
            background_image_src.to_string()
        } else {
            format!("{}/content/images/{}", ghost_url_base, background_image_src)
        };

        let width_attr = background_image_width
            .map(|w| format!(" width=\"{}\"", w))
            .unwrap_or_default();
        let height_attr = background_image_height
            .map(|h| format!(" height=\"{}\"", h))
            .unwrap_or_default();

        bg_image_html = format!(
            "<picture style=\"z-index: -1;\"><img class=\"kg-header-card-image\" src=\"{}\"{} {} loading=\"lazy\" alt=\"\" /></picture>",
            src, width_attr, height_attr
        );
    }

    // Slugify function for id attributes
    let slugify = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    };

    // Header (heading)
    let header_html = if !header.is_empty() {
        let header_id = slugify(header);
        format!(
            "<h2 id=\"{}\" class=\"kg-header-card-heading\" style=\"color: {};\" data-text-color=\"{}\">{}</h2>",
            header_id, text_color, text_color, header
        )
    } else {
        String::new()
    };

    // Subheader (subheading)
    let subheader_html = if !subheader.is_empty() {
        let subheader_id = slugify(subheader);
        format!(
            "<p id=\"{}\" class=\"kg-header-card-subheading\" style=\"color: {};\" data-text-color=\"{}\">{}</p>",
            subheader_id, text_color, text_color, subheader
        )
    } else {
        String::new()
    };

    // Button
    let button_html = if button_enabled && !button_url.is_empty() {
        format!(
            "<a href=\"{}\" class=\"kg-header-card-button {}\" style=\"{}{}color: {};\" data-button-color=\"{}\" data-button-text-color=\"{}\">{}</a>",
            button_url,
            button_accent,
            if !button_style.is_empty() { format!("{};", button_style) } else { String::new() },
            if !button_style.is_empty() { "".to_string() } else { "".to_string() },
            button_text_color,
            button_color,
            button_text_color,
            button_text
        )
    } else {
        String::new()
    };

    // Build final HTML
    let wrapper_style = if !background_image_style.is_empty() {
        format!("style=\"{}\"", background_image_style)
    } else {
        String::new()
    };

    let layout_is_split = layout == "split";

    // Image placement: for non-split it's at top, for split it's in content (swapped reverses this)
    let top_image = if !layout_is_split {
        bg_image_html.clone()
    } else {
        String::new()
    };
    let content_image = if layout_is_split {
        bg_image_html
    } else {
        String::new()
    };

    // Build content text div
    let content_text_html =
        if !header_html.is_empty() || !subheader_html.is_empty() || !button_html.is_empty() {
            format!(
                "<div class=\"kg-header-card-text {}\">{}{}{}</div>",
                alignment_class, header_html, subheader_html, button_html
            )
        } else {
            String::new()
        };

    format!(
        "<div class=\"{}\" {} data-background-color=\"{}\" {}>{}<div class=\"kg-header-card-content\">{}{}</div></div>",
        card_classes_str,
        background_accent,
        background_color,
        wrapper_style,
        top_image,
        content_image,
        content_text_html
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorizontalRuleNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaywallNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
}

pub fn render_paywall() -> String {
    String::from("<div class=\"kg-card kg-paywall-divider\"><div class=\"kg-paywall-separator\"></div></div>")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub html: Option<String>,
}

pub fn render_email(node: &EmailNode) -> String {
    node.html.clone().unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkdownNode {
    #[serde(rename = "type")]
    pub node_type: Option<String>,
    pub version: Option<i32>,
    pub markdown: Option<String>,
}

pub fn render_markdown(node: &MarkdownNode) -> String {
    let markdown = node.markdown.as_deref().unwrap_or("");

    let mut options = pulldown_cmark::Options::empty();
    options.insert(pulldown_cmark::Options::ENABLE_TABLES);
    options.insert(pulldown_cmark::Options::ENABLE_FOOTNOTES);
    options.insert(pulldown_cmark::Options::ENABLE_STRIKETHROUGH);
    options.insert(pulldown_cmark::Options::ENABLE_TASKLISTS);
    options.insert(pulldown_cmark::Options::ENABLE_SMART_PUNCTUATION);

    let parser = pulldown_cmark::Parser::new_ext(markdown, options);
    let mut html_output = String::new();
    pulldown_cmark::html::push_html(&mut html_output, parser);

    html_output
}

fn render_node_as_html(node: &LexicalNode) -> String {
    match node {
        LexicalNode::Paragraph(p) => {
            let mut content = String::new();
            for child in &p.children {
                content.push_str(&render_node_as_html(child));
            }
            format!("<p>{}</p>", content)
        }
        LexicalNode::Text(t) => t.text.clone().unwrap_or_default(),
        LexicalNode::LineBreak(_) => "<br>".to_string(),
        _ => String::new(),
    }
}
