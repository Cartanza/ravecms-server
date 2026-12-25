//! Handlebars helper for generating Ghost theme head metadata.
//! Outputs canonical URL, Open Graph tags, Twitter cards, JSON-LD schema,
//! and various scripts (Stripe, webmentions, members portal, search, announcement bar).
//!
//! Usage: `{{ghost_head}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

pub fn ghost_head_helper<'reg, 'rc>(
    _h: &Helper<'rc>,
    _r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let mut head = Vec::new();

    // Data from context
    let site = ctx.data().get("site").and_then(|v| v.as_object());

    // if let Some(site_obj) = site {
    //     println!(
    //         "[DEBUG ghost_head] site object has content_api_key: {:?}",
    //         site_obj.get("content_api_key")
    //     );
    // }

    let post = ctx.data().get("post").and_then(|v| v.as_object());
    let default_config = ctx.data().get("default_config");
    let relative_url = ctx
        .data()
        .get("relativeUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("/");

    if let Some(site_obj) = site {
        let site_title = site_obj
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Cartanza");
        let site_description = site_obj
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let base_url = crate::helpers::get_site_url();
        let site_url = site_obj
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or(&base_url)
            .trim_end_matches('/');
        let canonical_url = format!("{}{}", site_url, relative_url);
        let cover_image = site_obj.get("cover_image").and_then(|v| v.as_str());
        let twitter_site = site_obj
            .get("twitter")
            .and_then(|v| v.as_str())
            .unwrap_or("@ghost");
        let facebook_site = site_obj
            .get("facebook")
            .and_then(|v| v.as_str())
            .unwrap_or("https://www.facebook.com/ghost");

        // 1. Basic Metadata
        head.push(format!(
            r#"<link rel="canonical" href="{}">"#,
            canonical_url
        ));
        head.push(r#"<meta name="referrer" content="no-referrer-when-downgrade">"#.to_string());

        if let Some(meta_desc) = site_obj.get("meta_description").and_then(|v| v.as_str()) {
            head.push(format!(
                r#"<meta name="description" content="{}">"#,
                meta_desc
            ));
        }

        // 2. Open Graph & Twitter
        let (title, description, image) = if let Some(p) = post {
            let t = p
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(site_title);
            let d = p
                .get("custom_excerpt")
                .and_then(|v| v.as_str())
                .or_else(|| p.get("meta_description").and_then(|v| v.as_str()))
                .unwrap_or(site_description);
            let i = p
                .get("feature_image")
                .and_then(|v| v.as_str())
                .or(cover_image);
            (t, d, i)
        } else {
            (site_title, site_description, cover_image)
        };

        head.push(format!(
            r#"<meta property="og:site_name" content="{}">"#,
            site_title
        ));
        head.push(format!(
            r#"<meta property="og:type" content="{}">"#,
            if post.is_some() { "article" } else { "website" }
        ));
        head.push(format!(r#"<meta property="og:title" content="{}">"#, title));
        head.push(format!(
            r#"<meta property="og:description" content="{}">"#,
            description
        ));
        head.push(format!(
            r#"<meta property="og:url" content="{}">"#,
            canonical_url
        ));

        if let Some(img) = image {
            let img_url = resolve_image_url(img, site_url);
            head.push(format!(
                r#"<meta property="og:image" content="{}">"#,
                img_url
            ));
            head.push(r#"<meta property="og:image:width" content="1200">"#.to_string());
            head.push(r#"<meta property="og:image:height" content="840">"#.to_string());
            head.push(format!(
                r#"<meta name="twitter:image" content="{}">"#,
                img_url
            ));
        }

        head.push(format!(
            r#"<meta property="article:publisher" content="{}">"#,
            facebook_site
        ));
        head.push(r#"<meta name="twitter:card" content="summary_large_image">"#.to_string());
        head.push(format!(
            r#"<meta name="twitter:title" content="{}">"#,
            title
        ));
        head.push(format!(
            r#"<meta name="twitter:description" content="{}">"#,
            description
        ));
        head.push(format!(
            r#"<meta name="twitter:url" content="{}">"#,
            canonical_url
        ));
        head.push(format!(
            r#"<meta name="twitter:site" content="{}">"#,
            twitter_site
        ));

        // 3. JSON-LD
        let schema_type = if post.is_some() { "Article" } else { "WebSite" };
        let mut schema = serde_json::json!({
            "@context": "https://schema.org",
            "@type": schema_type,
            "publisher": {
                "@type": "Organization",
                "name": site_title,
                "url": format!("{}/", site_url),
                "logo": {
                    "@type": "ImageObject",
                    "url": format!("{}/favicon.ico", site_url),
                    "width": 48,
                    "height": 48
                }
            },
            "url": canonical_url,
            "mainEntityOfPage": canonical_url,
            "description": description
        });

        if let Some(img) = image {
            let img_url = resolve_image_url(img, site_url);
            if let Some(obj) = schema.as_object_mut() {
                obj.insert(
                    "image".to_string(),
                    serde_json::json!({
                        "@type": "ImageObject",
                        "url": img_url,
                        "width": 1200,
                        "height": 840
                    }),
                );
            }
        }

        if let Ok(schema_str) = serde_json::to_string_pretty(&schema) {
            // Prevent </script> breakout inside JSON-LD script blocks
            let safe_schema = schema_str.replace("</", "<\\/");
            head.push(format!(
                r#"<script type="application/ld+json">
{}
    </script>"#,
                safe_schema
            ));
        }

        // 4. Generator & RSS
        head.push(r#"<meta name="generator" content="Ghost 5.96">"#.to_string());
        head.push(format!(
            r#"<link rel="alternate" type="application/rss+xml" title="{}" href="{}/rss/">"#,
            handlebars::html_escape(site_title),
            handlebars::html_escape(site_url)
        ));

        // 5. Scripts & Styles
        if let Some(icon) = site_obj.get("icon").and_then(|v| v.as_str()) {
            if !icon.is_empty() {
                let icon_url = resolve_image_url(icon, site_url);
                head.push(format!(
                    r#"<link rel="icon" href="{}">"#,
                    handlebars::html_escape(&icon_url)
                ));
            }
        }

        // Standard Ghost head assets
        head.push(r#"<script defer src="https://js.stripe.com/v3/"></script>"#.to_string());
        head.push(
            format!(r#"<link href="{}/webmentions/receive/" rel="webmention">"#, site_url)
        );
        head.push(r#"<script defer src="/public/cards.min.js?v=3e51ac4e11"></script>"#.to_string());
        head.push(
            r#"<link rel="stylesheet" type="text/css" href="/public/cards.min.css?v=3e51ac4e11">"#
                .to_string(),
        );
        head.push(
            r#"<script defer src="/public/member-attribution.min.js?v=3e51ac4e11"></script>"#
                .to_string(),
        );

        let members_enabled = site_obj
            .get("members_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let donations_enabled = site_obj
            .get("donations_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let locale = site_obj
            .get("locale")
            .and_then(|v| v.as_str())
            .unwrap_or("en");

        let is_portal_preview = ctx
            .data()
            .get("is_portal_preview")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if members_enabled || donations_enabled || is_portal_preview {
            if let Some(config_obj) = default_config.and_then(|c| c.as_object()) {
                if let Some(portal_config) = config_obj.get("portal").and_then(|p| p.as_object()) {
                    let mut script_url = portal_config
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let version = portal_config
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    script_url = script_url.replace("~{version}", version);

                    let content_api_key = site_obj
                        .get("content_api_key")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");

                    // println!(
                    //     "[DEBUG ghost_head] content_api_key from site_obj: {}",
                    //     content_api_key
                    // );
                    let accent_color = site_obj
                        .get("accent_color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");

                    let mut attrs = vec![
                        format!("data-ghost=\"{}/\"", site_url),
                        format!("data-key=\"{}\"", content_api_key),
                        format!("data-api=\"{}/ghost/api/content/\"", site_url),
                        format!("data-locale=\"{}\"", locale),
                    ];

                    if !accent_color.is_empty() {
                        attrs.push(format!("data-accent-color=\"{}\"", accent_color));
                    }

                    head.push(format!(
                        r#"<script defer src="{}" id="ghost-portal-js" {} crossorigin="anonymous"></script>"#,
                        script_url,
                        attrs.join(" ")
                    ));

                    head.push(r#"<style id="gh-members-styles">.gh-post-upgrade-cta-content, .gh-post-upgrade-cta { display: flex; flex-direction: column; align-items: center; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Oxygen, Ubuntu, Cantarell, 'Open Sans', 'Helvetica Neue', sans-serif; text-align: center; } .gh-post-upgrade-cta-content { padding: 40px; background: #f0f0f0; border-radius: 8px; } .gh-post-upgrade-cta h2 { margin: 0 0 8px; font-size: 28px; line-height: 1.1; font-weight: 700; } .gh-post-upgrade-cta p { margin: 20px 0 0; font-size: 18px; line-height: 1.5; color: rgba(0,0,0,0.5); } .gh-post-upgrade-cta-button { display: inline-block; margin: 28px 0 0; padding: 10px 20px; background: #111; border-radius: 6px; font-size: 16px; font-weight: 600; color: #fff; text-decoration: none; }</style>"#.to_string());
                }
            }
        }

        // Search Script (Sodo Search)
        if let Some(config_obj) = default_config.and_then(|c| c.as_object()) {
            if let Some(search_config) = config_obj.get("sodoSearch").and_then(|s| s.as_object()) {
                let mut search_url = search_config
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mut style_url = search_config
                    .get("styles")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                // If they are relative, make them absolute
                if search_url.starts_with('/') {
                    search_url = format!("{}{}", site_url, search_url);
                }
                if style_url.starts_with('/') {
                    style_url = format!("{}{}", site_url, style_url);
                }

                let content_api_key = site_obj
                    .get("content_api_key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                head.push(format!(
                    r#"<script defer src="{}" data-key="{}" data-styles="{}" data-sodo-search="{}" data-locale="{}" crossorigin="anonymous"></script>"#,
                    search_url, content_api_key, style_url, site_url, locale
                ));
            }
        }

        // Announcement Bar
        let preview = site_obj
            .get("_preview")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let ann_content = site_obj
            .get("announcement_content")
            .and_then(|v| v.as_str());
        let ann_visibility = site_obj.get("announcement_visibility");
        let is_filled = ann_content.is_some()
            && match ann_visibility {
                Some(serde_json::Value::String(s)) => !s.is_empty() && s != "[]",
                Some(serde_json::Value::Array(a)) => !a.is_empty(),
                _ => false,
            };

        if is_filled || preview {
            if let Some(config_obj) = default_config.and_then(|c| c.as_object()) {
                if let Some(ann_config) = config_obj
                    .get("announcementBar")
                    .and_then(|a| a.as_object())
                {
                    let mut script_url = ann_config
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let version = ann_config
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    script_url = script_url.replace("~{version}", version);

                    let mut attrs = vec![
                        format!(r#"data-announcement-bar="{}""#, site_url),
                        format!(r#"data-api-url="{}/members/api/announcement""#, site_url),
                    ];

                    if preview {
                        if let Some(ann) = site_obj
                            .get("announcement_content")
                            .and_then(|v| v.as_str())
                        {
                            attrs.push(format!(
                                r#"data-announcement="{}""#,
                                handlebars::html_escape(ann)
                            ));
                        }
                        if let Some(bg) = site_obj
                            .get("announcement_background")
                            .and_then(|v| v.as_str())
                        {
                            attrs.push(format!(
                                r#"data-announcement-background="{}""#,
                                handlebars::html_escape(bg)
                            ));
                        }
                        attrs.push(r#"data-preview="true""#.to_string());
                    }

                    head.push(format!(
                        r#"<script defer src="{}" {} crossorigin="anonymous"></script>"#,
                        handlebars::html_escape(&script_url),
                        attrs.join(" ")
                    ));
                }
            }
        }

        if let Some(accent_color) = site_obj.get("accent_color").and_then(|v| v.as_str()) {
            let trimmed = accent_color.trim();
            let is_valid_hex = trimmed.starts_with('#')
                && matches!(trimmed.len(), 4 | 5 | 7 | 9)
                && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit());
            if is_valid_hex {
                head.push(format!(
                    r#"<style>:root {{--ghost-accent-color: {};}}</style>"#,
                    trimmed
                ));
            }
        }

        if let Some(codeinjection) = site_obj.get("codeinjection_head").and_then(|v| v.as_str()) {
            if !codeinjection.is_empty() {
                head.push(codeinjection.to_string());
            }
        }
    }

    if let Some(post_obj) = post {
        if let Some(codeinjection) = post_obj.get("codeinjection_head").and_then(|v| v.as_str()) {
            if !codeinjection.is_empty() {
                head.push(codeinjection.to_string());
            }
        }
    }

    let result = head.join("\n    ");
    out.write(&result)?;
    Ok(())
}

fn resolve_image_url(url: &str, site_url: &str) -> String {
    let base_url = site_url.trim_end_matches('/');
    let clean_url = url.replace("__GHOST_URL__", base_url);
    if let Some(pos) = clean_url.find("/content/images/") {
        format!("{}{}", base_url, &clean_url[pos..])
    } else if !clean_url.starts_with("http://") && !clean_url.starts_with("https://") {
        format!("{}/{}", base_url, clean_url.trim_start_matches('/'))
    } else {
        clean_url
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_ghost_head_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("ghost_head", Box::new(ghost_head_helper));

        let site_url = crate::helpers::get_site_url();
        let site_url = site_url.trim_end_matches('/');

        let data = json!({
            "site": {
                "title": "My Blog",
                "url": "https://example.com",
                "meta_description": "A blog about stuff",
                "cover_image": "__GHOST_URL__/content/images/cover.jpg"
            },
            "relativeUrl": "/welcome/"
        });

        let output = hbs.render_template("{{ghost_head}}", &data).unwrap();

        assert!(output.contains("<link rel=\"canonical\" href=\"https://example.com/welcome/\">"));
        assert!(output.contains("<meta name=\"description\" content=\"A blog about stuff\">"));
        assert!(output.contains("<meta property=\"og:title\" content=\"My Blog\">"));
        assert!(output.contains("<meta name=\"generator\" content=\"Ghost 5.96\">"));

        // Verify __GHOST_URL__ replacement
        assert!(output.contains(
            "<meta property=\"og:image\" content=\"https://example.com/content/images/cover.jpg\">"
        ));
        assert!(output.contains("<meta name=\"twitter:image\" content=\"https://example.com/content/images/cover.jpg\">"));
    }
}
