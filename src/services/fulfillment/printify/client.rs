use serde::{Deserialize, Serialize};
use anyhow::{Result, anyhow};
use reqwest::{Client, header};

#[derive(Debug, Clone)]
pub struct PrintifyClient {
    #[allow(dead_code)]
    api_token: String,
    shop_id: String,
    client: Client,
}

impl PrintifyClient {
    pub fn new(api_token: String, shop_id: String) -> Self {
        let mut headers = header::HeaderMap::new();
        let mut auth_val = header::HeaderValue::from_str(&format!("Bearer {}", api_token)).unwrap();
        auth_val.set_sensitive(true);
        headers.insert(header::AUTHORIZATION, auth_val);
        headers.insert(header::USER_AGENT, header::HeaderValue::from_static("RaveCMS/1.0"));

        let client = Client::builder()
            .default_headers(headers)
            .build()
            .unwrap();

        Self {
            api_token,
            shop_id,
            client,
        }
    }

    pub async fn list_products(&self, page: u32) -> Result<PrintifyListResponse<PrintifyProduct>> {
        let url = format!("https://api.printify.com/v1/shops/{}/products.json?page={}", self.shop_id, page);
        let resp = self.client.get(&url).send().await?;
        
        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }

    pub async fn get_product(&self, product_id: &str) -> Result<PrintifyProduct> {
        let url = format!("https://api.printify.com/v1/shops/{}/products/{}.json", self.shop_id, product_id);
        let resp = self.client.get(&url).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }

    // --- Order Fulfillment ---
    pub async fn submit_order(&self, order: &PrintifyOrderRequest) -> Result<PrintifyOrderResponse> {
        let url = format!("https://api.printify.com/v1/shops/{}/orders.json", self.shop_id);
        let resp = self.client.post(&url).json(order).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }

    pub async fn send_to_production(&self, order_id: &str) -> Result<PrintifyOrderResponse> {
        let url = format!("https://api.printify.com/v1/shops/{}/orders/{}/send_to_production.json", self.shop_id, order_id);
        let resp = self.client.post(&url).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }

    pub async fn cancel_order(&self, order_id: &str) -> Result<PrintifyOrderResponse> {
        let url = format!("https://api.printify.com/v1/shops/{}/orders/{}/cancel.json", self.shop_id, order_id);
        let resp = self.client.post(&url).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }

    pub async fn calculate_shipping(&self, req: &PrintifyShippingRequest) -> Result<PrintifyShippingResponse> {
        let url = format!("https://api.printify.com/v1/shops/{}/shipping/calculate.json", self.shop_id);
        let resp = self.client.post(&url).json(req).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }

    pub async fn register_webhook(&self, topic: &str, url: &str) -> Result<PrintifyWebhookResponse> {
        let url_endpoint = format!("https://api.printify.com/v1/shops/{}/webhooks.json", self.shop_id);
        let payload = serde_json::json!({
            "topic": topic,
            "url": url
        });
        let resp = self.client.post(&url_endpoint).json(&payload).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        let text = resp.text().await?;
        tracing::debug!("Printify register_webhook response: {}", text);
        Ok(serde_json::from_str(&text)?)
    }

    pub async fn list_webhooks(&self) -> Result<Vec<PrintifyWebhookResponse>> {
        let url_endpoint = format!("https://api.printify.com/v1/shops/{}/webhooks.json", self.shop_id);
        let resp = self.client.get(&url_endpoint).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }

    pub async fn delete_webhook(&self, webhook_id: &str, host: &str) -> Result<()> {
        let url_endpoint = format!("https://api.printify.com/v1/shops/{}/webhooks/{}.json?host={}", self.shop_id, webhook_id, host);
        let resp = self.client.delete(&url_endpoint).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(())
    }

    pub async fn list_shops_static(api_token: &str) -> Result<Vec<PrintifyShop>> {
        let mut headers = header::HeaderMap::new();
        let mut auth_val = header::HeaderValue::from_str(&format!("Bearer {}", api_token)).unwrap();
        auth_val.set_sensitive(true);
        headers.insert(header::AUTHORIZATION, auth_val);
        headers.insert(header::USER_AGENT, header::HeaderValue::from_static("RaveCMS/1.0"));

        let client = Client::builder()
            .default_headers(headers)
            .build()?;

        let resp = client.get("https://api.printify.com/v1/shops.json").send().await?;
        
        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printify API error: {}", err_text));
        }

        Ok(resp.json().await?)
    }
}

// --- Printify API Types ---

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintifyShop {
    pub id: i64,
    pub title: String,
    pub sales_channel: String,
}

#[derive(Debug, Deserialize, Clone)]
#[allow(dead_code)]
pub struct PrintifyListResponse<T> {
    pub current_page: u32,
    pub data: Vec<T>,
    pub last_page: u32,
    pub total: u32,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintifyExternal {
    pub id: Option<String>,
    pub handle: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintifyProduct {
    pub id: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub options: Vec<PrintifyOption>,
    pub variants: Vec<PrintifyVariant>,
    pub images: Vec<PrintifyImage>,
    pub blueprint_id: i64,
    pub print_provider_id: i64,
    pub visible: bool,
    #[serde(default)]
    pub is_locked: bool,
    #[serde(default)]
    pub external: Option<PrintifyExternal>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintifyOption {
    pub name: String,
    pub r#type: String,
    pub values: Vec<PrintifyOptionValue>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintifyOptionValue {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintifyVariant {
    pub id: i64,
    pub sku: Option<String>,
    pub cost: i32,
    pub price: i32,
    pub title: String,
    pub grams: i32,
    pub is_enabled: bool,
    pub is_available: bool,
    pub options: Vec<i64>, // indices into the options/values structure
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintifyImage {
    pub src: String,
    pub variant_ids: Vec<i64>,
    pub position: String,
    pub is_default: bool,
}

#[derive(Debug, Serialize)]
pub struct PrintifyOrderRequest {
    pub external_id: String,
    pub label: Option<String>,
    pub line_items: Vec<PrintifyLineItem>,
    pub shipping_method: u32, // 1 = Standard, 2 = Express
    pub address_to: PrintifyAddress,
}

#[derive(Debug, Serialize)]
pub struct PrintifyLineItem {
    pub product_id: String,
    pub variant_id: i64,
    pub quantity: i32,
}

#[derive(Debug, Serialize)]
pub struct PrintifyAddress {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub address1: String,
    pub address2: String,
    pub city: String,
    pub region: String,
    pub country: String,
    pub zip: String,
}

#[derive(Debug, Deserialize)]
pub struct PrintifyOrderResponse {
    pub id: String,
    pub status: Option<String>,
    // ... many more fields possible ...
}

#[derive(Debug, Deserialize, Clone)]
pub struct PrintifyWebhookResponse {
    pub id: String,
    pub topic: String,
    pub url: String,
    #[allow(dead_code)]
    pub shop_id: i64,
    #[serde(default)]
    pub secret: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct PrintifyShippingRequest {
    pub address_to: PrintifyAddress,
    pub line_items: Vec<PrintifyLineItem>,
}

#[derive(Debug, Deserialize)]
pub struct PrintifyShippingResponse {
    pub standard: i32,
    pub express: Option<i32>,
}
