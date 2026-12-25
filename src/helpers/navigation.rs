//! Handlebars helper for rendering navigation menus.
//! Generates <ul> navigation lists from navigation data in context.
//! Supports primary and secondary navigation types.
//! Includes admin navigation helper for Ghost admin panel.
//!
//! Usage: `{{navigation}}` or `{{navigation type="secondary"}}`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext, RenderErrorReason, Renderable, BlockContext};
use std::fs;
use std::path::Path;

pub fn navigation_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let nav_type = h
        .hash_get("type")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .unwrap_or("navigation");

    let key = if nav_type == "secondary" {
        "secondary_navigation"
    } else {
        "navigation"
    };

    let current_url = ctx
        .data()
        .get("relativeUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let navigation_data = ctx
        .data()
        .get(key)
        .or(ctx.data().get("navigation"))
        .or(ctx.data().get("@site").and_then(|s| s.get(key)))
        .or(ctx.data().get("site").and_then(|s| s.get(key)))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_else(Vec::new);

    if navigation_data.is_empty() {
        return Ok(());
    }

    if h.template().is_none() {
        out.write("<ul class=\"nav\">\n")?;
    }

    let site_url = ctx
        .data()
        .get("@site")
        .or(ctx.data().get("site"))
        .and_then(|s| s.get("url"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim_end_matches('/'))
        .unwrap_or("");

    let _current_url = ctx
        .data()
        .get("relativeUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    for item in &navigation_data {
        if let Some(obj) = item.as_object() {
            let label = obj.get("label").and_then(|v| v.as_str());
            let url = obj.get("url").and_then(|v| v.as_str());

            if label.is_some() && url.is_some() {
                let label_str = label.unwrap();
                let mut url_str = url.unwrap().to_string();

                // 1. Resolve relative to absolute if we have a site_url
                if !url_str.starts_with("http") && !site_url.is_empty() {
                    let path = if url_str.starts_with('/') {
                        &url_str
                    } else {
                        &format!("/{}", url_str)
                    };
                    url_str = format!("{}{}", site_url, path);
                }

                // 2. Trim trailing slash if it's not JUST the root "/"
                if url_str.len() > 1 && url_str.ends_with('/') {
                    url_str.pop();
                }

                // If it became just "http://localhost:3000" (no slash at all after domain), that's also fine,
                // but usually we want at least the domain.
                // If it was "http://localhost:3000/", trimming makes it "http://localhost:3000".

                let is_current = is_current_url(&url_str, current_url, site_url);

                let slug = slugify(label_str);

                if let Some(t) = h.template() {
                    let mut block = BlockContext::new();
                    let mut base_map = serde_json::Map::new();
                    base_map.insert("label".to_string(), serde_json::Value::String(label_str.to_string()));
                    base_map.insert("url".to_string(), serde_json::Value::String(url_str.clone()));
                    base_map.insert("slug".to_string(), serde_json::Value::String(slug));
                    base_map.insert("current".to_string(), serde_json::Value::Bool(is_current));

                    block.set_base_value(serde_json::Value::Object(base_map));
                    rc.push_block(block);
                    t.render(_r, ctx, rc, out)?;
                    rc.pop_block();
                } else {
                    let current_class = if is_current { " nav-current" } else { "" };
                    let lower_url = url_str.trim().to_lowercase();
                    let safe_url = if lower_url.starts_with("javascript:")
                        || lower_url.starts_with("vbscript:")
                        || lower_url.starts_with("data:")
                    {
                        "#".to_string()
                    } else {
                        handlebars::html_escape(&url_str)
                    };
                    out.write(&format!(
                        "    <li class=\"nav-{}{}\"><a href=\"{}\">{}</a></li>\n",
                        handlebars::html_escape(&slug),
                        current_class,
                        safe_url,
                        handlebars::html_escape(label_str)
                    ))?;
                }
            }
        }
    }

    if h.template().is_none() {
        out.write("</ul>\n")?;
    }

    Ok(())
}

fn is_current_url(url: &str, current_url: &str, site_url: &str) -> bool {
    if current_url.is_empty() {
        return false;
    }

    let mut absolute_current = current_url.to_string();
    if !absolute_current.starts_with("http") && !site_url.is_empty() {
        let path = if absolute_current.starts_with('/') {
            &absolute_current
        } else {
            &format!("/{}", absolute_current)
        };
        absolute_current = format!("{}{}", site_url, path);
    }

    let stripped_url = url.trim_end_matches('/');
    let stripped_current = absolute_current.trim_end_matches('/');

    stripped_url == stripped_current
}

fn slugify(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_navigation_helper() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("navigation", Box::new(navigation_helper));

        let data = json!({
            "site": { "url": "https://example.com" },
            "navigation": [
                { "label": "Home", "url": "/" },
                { "label": "About", "url": "/about/" }
            ],
            "relativeUrl": "/"
        });

        // Default list output
        let output = hbs.render_template("{{navigation}}", &data).unwrap();
        assert!(output.contains("<ul class=\"nav\">"));
        assert!(output.contains(
            "<li class=\"nav-home nav-current\"><a href=\"https://example.com\">Home</a></li>"
        ));
        assert!(output.contains(
            "<li class=\"nav-about\"><a href=\"https://example.com/about\">About</a></li>"
        ));

        // Custom block output
        let template =
            "{{#navigation}}[{{label}}]({{url}}){{#if current}} <--{{/if}}\n{{/navigation}}";
        let output_block = hbs.render_template(template, &data).unwrap();
        assert!(output_block.contains("[Home](https://example.com) <--"));
        assert!(output_block.contains("[About](https://example.com/about)"));
    }
}

static ICON_MAP: &[(&str, &str)] = &[
     ("dashboard", "M22.272 23.247a.981.981 0 0 0 .978-.978V9.747a1.181 1.181 0 0 0-.377-.8L12 .747l-10.873 8.2a1.181 1.181 0 0 0-.377.8v12.522a.981.981 0 0 0 .978.978Z"),
     ("site", "M1.5 1.497h21v18h-21ZM1.5 7.497h21"),
     ("post", "M22.5 21.75a1.5 1.5 0 0 1-1.5 1.5H3a1.5 1.5 0 0 1-1.5-1.5V2.25A1.5 1.5 0 0 1 3 .75h15.045a1.5 1.5 0 0 1 1.048.426l2.954 2.883a1.5 1.5 0 0 1 .453 1.074V21.75ZM6.047 8.25h12m-12 4.5h12m-12 4.5h6"),
     ("page", "M16.5 21.513a1.5 1.5 0 0 1-1.9 1.446L4.1 20.042A1.5 1.5 0 0 1 3 18.6V2.487a1.5 1.5 0 0 1 1.9-1.446l10.5 3.391a1.5 1.5 0 0 1 1.1 1.445ZM4.5.987h15a1.5 1.5 0 0 1 1.5 1.5v15.75a1.5 1.5 0 0 1-1.5 1.5h-3"),
     ("tag", "M1.061 2.56v6.257a3 3 0 0 0 .878 2.121L13.5 22.5a1.5 1.5 0 0 0 2.121 0l6.879-6.88a1.5 1.5 0 0 0 0-2.121L10.939 1.938a3 3 0 0 0-2.121-.878H2.561a1.5 1.5 0 0 0-1.5 1.5Z"),
     ("form", "M15.5 1.498h-13a1 1 0 0 0-1 1v4a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-4a1 1 0 0 0-1-1Zm0 9h-13a1 1 0 0 0-1 1v4a1 1 0 0 0 1 1h13a1 1 0 0 0 1-1v-4a1 1 0 0 0-1-1Z"),
     ("product", "M12 21.488H4v-10.75a.75.75 0 0 0-1.5 0v10.75c0 .914.586 1.5 1.5 1.5h8a.75.75 0 0 0 0-1.5ZM12.25 21.488h8v-10.75a.75.75 0 0 1 1.5 0v10.75c0 .914-.586 1.5-1.5 1.5h-8a.75.75 0 0 1 0-1.5ZM2.682 6.238h18.636c1.004 0 1.682.546 1.682 1.5v2.25c0 .954-.678 1.5-1.682 1.5H2.682c-1.004 0-1.682-.546-1.682-1.5v-2.25c0-.954.678-1.5 1.682-1.5zm0 1.5c-.239 0-.182-.046-.182 0v2.25c0 .046-.057 0 .182 0h18.636c.239 0 .182.046.182 0v-2.25c0-.046.057 0-.182 0H2.682ZM12.75 22.238V6.988a.75.75 0 0 0-1.5 0v15.25a.75.75 0 0 0 1.5 0ZM3.5 17.25h17a.75.75 0 0 0 0-1.5h-17a.75.75 0 0 0 0 1.5zM7.271 5.457a12.506 12.506 0 0 0 4.51 2.255.75.75 0 0 0 .92-.918 12.473 12.473 0 0 0-2.256-4.511C8.947.777 7.705.657 6.671 1.683c-1.033 1.027-.908 2.273.533 3.714l.067.06zm.458-2.709c.397-.395.702-.366 1.596.528.587.755 1.079 1.6 1.456 2.516a11.002 11.002 0 0 1-2.549-1.487c-.865-.872-.89-1.173-.503-1.557Zm9.355-1.674-.067.06a12.5 12.5 0 0 1-4.512 2.255.75.75 0 0 1-.918-.918 12.502 12.502 0 0 1 2.315-4.579c1.44-1.438 2.681-1.558 3.715-.531 1.033 1.026.908 2.272-.533 3.713zm-.525-2.649c-.397-.395-.702-.366-1.537.46a11.024 11.024 0 0 0-1.515 2.584 11.038 11.038 0 0 0 2.549-1.487c.865-.872.89-1.173.503-1.557Z"),
     ("member", "M22 20.908a3.99 3.99 0 0 0-2.934-3.856C17.172 16.535 14.586 16 12 16c-2.586 0-5.172.535-7.066 1.052A3.99 3.99 0 0 0 2 20.908V23h20v-2.092ZM12 13c.722 0 1.438-.155 2.105-.457a5.496 5.496 0 0 0 1.784-1.3 6.062 6.062 0 0 0 1.192-1.947A6.477 6.477 0 0 0 17.5 7c0-.788-.142-1.568-.419-2.296a6.063 6.063 0 0 0-1.192-1.947 5.481 5.481 0 0 0-1.784-1.3A5.105 5.105 0 0 0 12 1c-1.459 0-2.858.632-3.89 1.757C7.08 3.883 6.5 5.41 6.5 7c0 1.591.58 3.117 1.61 4.243C9.143 12.368 10.542 13 12 13Z"),
     ("plus", "M12 2v20m10-10H2"),
     ("account", "M22.63 14.869 15 22.5l-3.75.75.75-3.75 7.63-7.631a2.116 2.116 0 0 1 2.992 0l.008.009a2.113 2.113 0 0 1 0 2.991ZM7.5 4.875a4.125 4.125 0 1 0-8.25 0 4.125 4.125 0 0 0 8.25 0ZM13.338 13.919A6.729 6.729 0 0 0 .75 17.25"),
     ("gear", "M10.546 2.438a1.957 1.957 0 0 0 2.908 0L14.4 1.4a1.959 1.959 0 0 1 3.41 1.413l-.071 1.4a1.958 1.958 0 0 0 2.051 2.054l1.4-.071a1.959 1.959 0 0 1 1.41 3.41l-1.042.94a1.96 1.96 0 0 0 0 2.909l1.042.94a1.959 1.959 0 0 1-1.413 3.41l-1.4-.071a1.958 1.958 0 0 0-2.056 2.056l.071 1.4A1.959 1.959 0 0 1 14.4 22.6l-.941-1.041a1.959 1.959 0 0 0-2.908 0L9.606 22.6A1.959 1.959 0 0 1 6.2 21.192l.072-1.4a1.958 1.958 0 0 0-2.056-2.056l-1.4.071A1.958 1.958 0 0 1 1.4 14.4l1.041-.94a1.96 1.96 0 0 0 0-2.909L1.4 9.606A1.958 1.958 0 0 1 2.809 6.2l1.4.071a1.958 1.958 0 0 0 2.058-2.06L6.2 2.81A1.959 1.959 0 0 1 9.606 1.4ZM16.5 12a4.5 4.5 0 1 0-9 0 4.5 4.5 0 0 0 9 0Z"),
     ("plug", "M7 2h10a2 2 0 0 1 2 2v8a4 4 0 0 1-4 4h-1v4a1 1 0 0 1-2 0v-4H8a4 4 0 0 1-4-4V4a2 2 0 0 1 2-2Zm2 16v4h2v-4H9Zm4 0v4h2v-4h-2Z"),
  ];

fn get_icon_path(icon_name: &str) -> &'static str {
    ICON_MAP
        .iter()
        .find(|(name, _)| *name == icon_name)
        .map(|(_, path)| *path)
        .unwrap_or("M12 22c5.523 0 10-4.477 10-10S17.523 2 12 2 2 6.477 2 12s4.477 10 10 10z")
}

pub fn admin_navigation_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _r: &'reg handlebars::Handlebars<'reg>,
    ctx: &'rc Context,
    _rc: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let start = std::time::Instant::now();
    let nav_type = h
        .hash_get("type")
        .and_then(|v| v.value().as_str())
        .map(|s| s.trim())
        .unwrap_or("manage");

    let nav_path = h
        .hash_get("path")
        .and_then(|v| v.value().as_str())
        .unwrap_or("./admin/config/navigation.json");

    static DEFAULT_ADMIN_NAV_CACHE: std::sync::OnceLock<Option<serde_json::Value>> =
        std::sync::OnceLock::new();

    let fs_start = std::time::Instant::now();
    let parse_start = std::time::Instant::now();
    let nav_data: serde_json::Value = if nav_path == "./admin/config/navigation.json" && !crate::helpers::is_dev() {
        match DEFAULT_ADMIN_NAV_CACHE.get_or_init(|| {
            let p = Path::new("./admin/config/navigation.json");
            let content = fs::read_to_string(p).ok()?;
            serde_json::from_str(&content).ok()
        }) {
            Some(v) => v.clone(),
            None => return Ok(()),
        }
    } else {
        let path = Path::new(nav_path);
        if !path.exists() {
            return Ok(());
        }
        let content = fs::read_to_string(path)
            .map_err(|e| handlebars::RenderError::from(RenderErrorReason::NestedError(Box::new(e))))?;
        serde_json::from_str(&content)
            .map_err(|e| handlebars::RenderError::from(RenderErrorReason::NestedError(Box::new(e))))?
    };
    let fs_time = fs_start.elapsed();
    let parse_time = parse_start.elapsed();

    let nav_list = nav_data
        .get(nav_type)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_else(Vec::new);

    if nav_list.is_empty() {
        return Ok(());
    }

    if h.template().is_none() {
        out.write("<ul class=\"gh-nav-list gh-nav-")?;
        out.write(nav_type)?;
        out.write("\">\n")?;
    }

    let current_url = ctx
        .data()
        .get("relativeUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    for item in &nav_list {
        if let Some(obj) = item.as_object() {
            let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = obj.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let icon = obj.get("icon").and_then(|v| v.as_str()).unwrap_or("");

            let _count = obj.get("count").and_then(|v| v.as_i64());

            let is_current = is_admin_url_current(url, current_url);

            // Check if any child is active to keep parent expanded
            let has_active_child =
                if let Some(children) = obj.get("children").and_then(|v| v.as_array()) {
                    children.iter().any(|child| {
                        child
                            .get("url")
                            .and_then(|v| v.as_str())
                            .map(|u| is_admin_url_current(u, current_url))
                            .unwrap_or(false)
                    })
                } else {
                    false
                };

            let mut li_classes = Vec::new();
            li_classes.push("relative");
            if obj.contains_key("children") {
                li_classes.push("gh-nav-parent");
            }
            if is_current || has_active_child {
                li_classes.push("active");
            }

            out.write(&format!("    <li class=\"{}\">\n", li_classes.join(" ")))?;

            if let Some(children) = obj.get("children").and_then(|v| v.as_array()) {
                render_parent_item(
                    out,
                    name,
                    icon,
                    url,
                    obj,
                    children,
                    is_current,
                    has_active_child,
                    current_url,
                )?;
            } else if let Some(new_item) = obj.get("new_item").and_then(|v| v.as_object()) {
                render_with_new_button(out, name, icon, url, obj, new_item, _count, is_current)?;
            } else {
                render_simple_item(out, name, icon, url, obj, _count, is_current)?;
            }

            out.write("    </li>\n")?;
        }
    }

    // Dynamic plugin sidebar items
    // if nav_type == "manage" {
    //     if let Some(plugins) = ctx.data().get("sidebar_plugins").and_then(|v| v.as_array()) {
    //         if !plugins.is_empty() {
    //             out.write("    <li class=\"nav-section-title\">Plugins</li>\n")?;
    //             for p in plugins {
    //                 if let Some(obj) = p.as_object() {
    //                     let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("");
    //                     let url = format!("/ghost/plugins/{}/panel", name);
    //                     let is_current = is_admin_url_current(&url, current_url);
    //                     let active_class = if is_current { " active" } else { "" };

    //                     out.write("    <li class=\"relative\">\n")?;
    //                     out.write("        <div class=\"gh-nav-item\">\n")?;
    //                     out.write("            <div style=\"width: 32px;\"></div>\n")?;
    //                     out.write(&format!(
    //                         "            <a href=\"{}\" hx-get=\"{}\" hx-target=\".site-content\" hx-push-url=\"true\" class=\"ember-view{}\">\n",
    //                         url, url, active_class
    //                     ))?;
    //                     out.write("                <svg viewBox=\"0 0 24 24\">\n")?;
    //                     out.write(&format!("                    <title>{}</title>\n", name))?;
    //                     out.write("                    <path fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-width=\"1.5\"\n")?;
    //                     out.write(&format!(
    //                         "                        d=\"{}\"></path>\n",
    //                         get_icon_path("plus") // generic plugin icon
    //                     ))?;
    //                     out.write("                </svg>\n")?;
    //                     out.write(&format!("                <span>{}</span>\n", name))?;
    //                     out.write("            </a>\n")?;
    //                     out.write("        </div>\n")?;
    //                     out.write("    </li>\n")?;
    //                 }
    //             }
    //         }
    //     }
    // }

    if h.template().is_none() {
        out.write("</ul>\n")?;
    }

    let total_time = start.elapsed();
    if total_time.as_millis() > 5 {
        println!(
            "PERF [admin_navigation_helper: {}]: total={:?}, fs={:?}, parse={:?}",
            nav_type, total_time, fs_time, parse_time
        );
    }

    Ok(())
}

fn render_simple_item(
    out: &mut dyn Output,
    name: &str,
    icon: &str,
    url: &str,
    item_obj: &serde_json::Map<String, serde_json::Value>,
    _count: Option<i64>,
    is_current: bool,
) -> HelperResult {
    let active_class = if is_current { " active" } else { "" };
    let hx_get = item_obj
        .get("hx_get")
        .and_then(|v| v.as_str())
        .unwrap_or(url);
    let hx_target = item_obj
        .get("hx_target")
        .and_then(|v| v.as_str())
        .unwrap_or(".site-content");
    let hx_push_url = item_obj
        .get("hx_push_url")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let hx_push = if hx_push_url {
        " hx-push-url=\"true\""
    } else {
        ""
    };

    out.write("        <div class=\"gh-nav-item\">\n")?;
    // Add a placeholder for toggle alignment
    out.write("            <div style=\"width: 32px;\"></div>\n")?;
    out.write(&format!(
        "            <a href=\"{}\" hx-get=\"{}\" hx-target=\"{}\" class=\"ember-view{}\"{}>\n",
        url, hx_get, hx_target, active_class, hx_push
    ))?;
    out.write("                <svg viewBox=\"0 0 24 24\">\n")?;
    out.write(&format!("                    <title>{}</title>\n", icon))?;
    out.write("                    <path fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-width=\"1.5\"\n")?;
    out.write(&format!(
        "                        d=\"{}\"></path>\n",
        get_icon_path(icon)
    ))?;
    out.write("                </svg>\n")?;
    out.write(&format!("                <span>{}</span>\n", name))?;
    out.write("            </a>\n")?;
    out.write("        </div>\n")?;
    Ok(())
}

fn render_parent_item(
    out: &mut dyn Output,
    name: &str,
    icon: &str,
    url: &str,
    item_obj: &serde_json::Map<String, serde_json::Value>,
    children: &Vec<serde_json::Value>,
    is_current: bool,
    has_active_child: bool,
    current_url: &str,
) -> HelperResult {
    let active_class = if is_current { " active" } else { "" };
    let expanded_class = if has_active_child || is_current {
        " open expanded"
    } else {
        ""
    };
    let container_style = if has_active_child || is_current {
        ""
    } else {
        " style=\"display: none;\""
    };

    let hx_get = item_obj
        .get("hx_get")
        .and_then(|v| v.as_str())
        .unwrap_or(url);
    let hx_target = item_obj
        .get("hx_target")
        .and_then(|v| v.as_str())
        .unwrap_or(".site-content");
    let hx_push_url = item_obj
        .get("hx_push_url")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let hx_push = if hx_push_url {
        " hx-push-url=\"true\""
    } else {
        ""
    };

    out.write("        <div class=\"gh-nav-item\">\n")?;
    out.write(&format!(
        "            <button class=\"gh-nav-button-expand{}\" type=\"button\" aria-label=\"Toggle {}\">\n",
        expanded_class, name
    ))?;
    out.write("                <svg viewBox=\"0 0 24 24\">\n")?;
    out.write("                    <path d=\"M23.25 7.311L12.53 18.03a.72.72 0 01-.53.22.72.72 0 01-.53-.22L.75 7.311\" \n")?;
    out.write("                          stroke=\"currentColor\" stroke-width=\"2.5\" fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\"></path>\n")?;
    out.write("                </svg>\n")?;
    out.write("            </button>\n")?;

    // Parent link behavior
    let is_toggle_only = url.starts_with('#');
    if is_toggle_only {
        out.write(&format!(
            "            <a href=\"javascript:void(0)\" class=\"gh-nav-item-parent ember-view{}\">\n",
            active_class
        ))?;
    } else {
        out.write(&format!(
            "            <a href=\"{}\" hx-get=\"{}\" hx-target=\"{}\" class=\"gh-nav-item-parent ember-view{}\"{}>\n",
            url, hx_get, hx_target, active_class, hx_push
        ))?;
    }

    out.write("                <svg viewBox=\"0 0 24 24\">\n")?;
    out.write(&format!("                    <title>{}</title>\n", icon))?;
    out.write("                    <path fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-width=\"1.5\"\n")?;
    out.write(&format!(
        "                        d=\"{}\"></path>\n",
        get_icon_path(icon)
    ))?;
    out.write("                </svg>\n")?;
    out.write(&format!("                <span>{}</span>\n", name))?;
    out.write("            </a>\n")?;
    out.write("        </div>\n")?;

    out.write(&format!(
        "        <div class=\"liquid-container ember-view\" {}>\n",
        container_style
    ))?;
    out.write("            <div class=\"liquid-child ember-view\">\n")?;
    out.write("                <ul class=\"gh-nav-view-list\">\n")?;
    for child in children {
        if let Some(child_obj) = child.as_object() {
            let child_name = child_obj.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let child_url = child_obj.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let is_child_active = is_admin_url_current(child_url, current_url);
            let child_active_class = if is_child_active { " active" } else { "" };

            let child_hx_get = child_obj
                .get("hx_get")
                .and_then(|v| v.as_str())
                .unwrap_or(child_url);
            let child_hx_target = child_obj
                .get("hx_target")
                .and_then(|v| v.as_str())
                .unwrap_or(".site-content");
            let child_hx_push = if child_obj
                .get("hx_push_url")
                .and_then(|v| v.as_bool())
                .unwrap_or(true)
            {
                " hx-push-url=\"true\""
            } else {
                ""
            };

            out.write("                    <li>\n")?;
            out.write(&format!(
                "                        <a title=\"{}\" href=\"{}\" hx-get=\"{}\" hx-target=\"{}\"{} class=\"ember-view{}\">",
                child_name, child_url, child_hx_get, child_hx_target, child_hx_push, child_active_class
            ))?;
            out.write(&format!(
                "<span class=\"gh-nav-viewname\">{}</span>",
                child_name
            ))?;
            out.write("</a>\n")?;
            out.write("                    </li>\n")?;
        }
    }
    out.write("                </ul>\n")?;
    out.write("            </div>\n")?;
    out.write("        </div>\n")?;
    Ok(())
}

fn render_with_new_button(
    out: &mut dyn Output,
    name: &str,
    icon: &str,
    url: &str,
    item_obj: &serde_json::Map<String, serde_json::Value>,
    new_item: &serde_json::Map<String, serde_json::Value>,
    _count: Option<i64>,
    is_current: bool,
) -> HelperResult {
    let active_class = if is_current { " active" } else { "" };
    let hx_get = item_obj
        .get("hx_get")
        .and_then(|v| v.as_str())
        .unwrap_or(url);
    let hx_target = item_obj
        .get("hx_target")
        .and_then(|v| v.as_str())
        .unwrap_or(".site-content");
    let hx_push = if item_obj
        .get("hx_push_url")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
    {
        " hx-push-url=\"true\""
    } else {
        ""
    };

    out.write("        <div class=\"gh-nav-item\">\n")?;
    out.write("            <div style=\"width: 32px;\"></div>\n")?;
    out.write(&format!(
        "            <a href=\"{}\" hx-get=\"{}\" hx-target=\"{}\" class=\"ember-view{}\"{}>\n",
        url, hx_get, hx_target, active_class, hx_push
    ))?;
    out.write("                <svg viewBox=\"0 0 24 24\">\n")?;
    out.write(&format!("                    <title>{}</title>\n", icon))?;
    out.write("                    <path fill=\"none\" stroke=\"currentColor\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-width=\"1.5\"\n")?;
    out.write(&format!(
        "                        d=\"{}\"></path>\n",
        get_icon_path(icon)
    ))?;
    out.write("                </svg>\n")?;
    out.write(&format!("                <span>{}</span>\n", name))?;
    out.write("            </a>\n")?;

    let new_url = new_item.get("url").and_then(|v| v.as_str()).unwrap_or("");
    out.write(&format!(
        "            <a title=\"New {}\" href=\"{}\" class=\"ember-view gh-secondary-action gh-nav-new-{}\">\n",
        name, new_url, name.to_lowercase()
    ))?;
    out.write("                <span><svg viewBox=\"0 0 16 16\" fill=\"none\"><path d=\"M8 1v14M1 8h14\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\"></path></svg></span>\n")?;
    out.write("            </a>\n")?;
    out.write("        </div>\n")?;
    Ok(())
}

fn is_admin_url_current(url: &str, current_url: &str) -> bool {
    if current_url.is_empty() {
        return false;
    }
    let stripped_url = url.split('?').next().unwrap_or(url).trim_end_matches('/');
    let stripped_current = current_url.trim_end_matches('/');
    stripped_url == stripped_current
}
