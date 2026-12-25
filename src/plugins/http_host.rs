use anyhow::{Context, Result};
use reqwest::Client;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const MAX_RESPONSE_BYTES: usize = 5 * 1024 * 1024; // 5 MB

/// Response struct returned to the WASM plugin.
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

fn is_blocked_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Shared Address Space (CGNAT) 100.64.0.0/10
        || (ip.octets()[0] == 100 && (ip.octets()[1] & 0b1100_0000) == 64)
}

fn is_blocked_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(v4);
    }
    let segs = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique Local Addresses (fc00::/7)
        || (segs[0] & 0xfe00) == 0xfc00
        // Link-Local (fe80::/10)
        || (segs[0] & 0xffc0) == 0xfe80
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4),
        IpAddr::V6(v6) => is_blocked_ipv6(v6),
    }
}

/// Perform an outbound HTTP request on behalf of a plugin.
///
/// `method`  — HTTP verb (GET, POST, PUT, DELETE, …)
/// `url`     — fully-qualified URL
/// `headers` — request headers as (name, value) pairs
/// `body`    — optional request body string
pub async fn http_fetch(
    client: &Client,
    method: &str,
    url_str: &str,
    headers: Vec<(String, String)>,
    body: Option<String>,
) -> Result<HttpResponse> {
    let parsed_url = url::Url::parse(url_str).context("invalid URL")?;

    // Restrict to HTTP(S) schemes
    if !matches!(parsed_url.scheme(), "http" | "https") {
        anyhow::bail!("Only http and https schemes are permitted");
    }

    let host = parsed_url
        .host_str()
        .context("URL must contain a host")?;
    let host_clean = host.trim_matches(|c| c == '[' || c == ']').to_lowercase();

    if host_clean == "localhost"
        || host_clean == "metadata.google.internal"
        || host_clean == "instance-data"
        || host_clean.ends_with(".local")
        || host_clean.ends_with(".internal")
    {
        anyhow::bail!("Access to internal or metadata host '{}' is blocked", host_clean);
    }

    // If host is an IP literal, validate immediately
    if let Ok(ip) = host_clean.parse::<IpAddr>() {
        if is_blocked_ip(ip) {
            anyhow::bail!("Access to private, loopback, or link-local IP '{}' is blocked", ip);
        }
    } else {
        // Resolve DNS and validate all returned IP addresses before connecting
        let port = parsed_url.port_or_known_default().unwrap_or(80);
        let addrs = tokio::net::lookup_host((host_clean.as_str(), port))
            .await
            .with_context(|| format!("DNS lookup failed for '{}'", host_clean))?;
        let mut resolved_any = false;
        for addr in addrs {
            resolved_any = true;
            if is_blocked_ip(addr.ip()) {
                anyhow::bail!(
                    "Host '{}' resolved to blocked IP '{}'",
                    host_clean,
                    addr.ip()
                );
            }
        }
        if !resolved_any {
            anyhow::bail!("Host '{}' did not resolve to any IP address", host_clean);
        }
    }

    let method = reqwest::Method::from_bytes(method.as_bytes())
        .with_context(|| format!("invalid HTTP method: {}", method))?;

    let mut req = client.request(method, parsed_url.clone());

    for (name, value) in &headers {
        req = req.header(name.as_str(), value.as_str());
    }

    if let Some(b) = body {
        req = req.body(b);
    }

    let mut resp = req.send().await.with_context(|| format!("http_fetch to {}", url_str))?;

    let status = resp.status().as_u16();

    let resp_headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                v.to_str().unwrap_or("").to_string(),
            )
        })
        .collect();

    // Stream response body with an explicit byte cap to prevent OOM
    let mut buf = Vec::new();
    while let Some(chunk) = resp.chunk().await.context("reading http_fetch response chunk")? {
        if buf.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            anyhow::bail!("http_fetch response exceeded {} byte limit", MAX_RESPONSE_BYTES);
        }
        buf.extend_from_slice(&chunk);
    }
    let resp_body = String::from_utf8_lossy(&buf).into_owned();

    Ok(HttpResponse {
        status,
        headers: resp_headers,
        body: resp_body,
    })
}
