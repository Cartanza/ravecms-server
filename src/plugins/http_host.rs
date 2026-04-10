use anyhow::{Context, Result};
use reqwest::Client;

/// Response struct returned to the WASM plugin.
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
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
    
    // Security: Block metadata service IPs and loopback
    if let Some(host) = parsed_url.host_str() {
        let host_lower = host.to_lowercase();
        if host_lower == "169.254.169.254" 
            || host_lower == "metadata.google.internal" 
            || host_lower == "instance-data"
            || host_lower == "localhost"
            || host_lower == "127.0.0.1"
            || host_lower == "::1"
        {
             anyhow::bail!("Access to metadata service or loopback is blocked");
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

    let resp = req.send().await.with_context(|| format!("http_fetch to {}", url_str))?;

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

    let resp_body = resp.text().await.context("reading http_fetch response body")?;

    Ok(HttpResponse {
        status,
        headers: resp_headers,
        body: resp_body,
    })
}
