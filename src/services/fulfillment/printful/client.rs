use serde::{Deserialize, Serialize};
use anyhow::{Result, anyhow};
use reqwest::{Client, header};

#[derive(Debug, Clone)]
pub struct PrintfulClient {
    #[allow(dead_code)]
    api_token: String,
    store_id: String,
    client: Client,
}

impl PrintfulClient {
    pub fn new(api_token: String, store_id: String) -> Self {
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
            store_id,
            client,
        }
    }

    pub async fn list_products(&self, page: u32) -> Result<PrintfulListResponse<PrintfulSyncProduct>> {
        let offset = (page.saturating_sub(1)) * 20;
        let url = format!("https://api.printful.com/store/products?offset={}&limit=20&status=synced", offset);
        let resp = self.client.get(&url).header("X-PF-Store-Id", &self.store_id).send().await?;
        
        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printful API error: {}", err_text));
        }

        let data: PrintfulListResponse<PrintfulSyncProduct> = resp.json().await?;
        tracing::info!("Printful list_products returned {} products", data.result.len());
        Ok(data)
    }

    pub async fn get_product(&self, product_id: &str) -> Result<PrintfulProductDetail> {
        let url = format!("https://api.printful.com/store/products/{}", product_id);
        let resp = self.client.get(&url).header("X-PF-Store-Id", &self.store_id).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printful API error: {}", err_text));
        }

        let resp_data: PrintfulResponse<PrintfulProductDetail> = resp.json().await?;
        tracing::info!("Printful get_product {} returned product: {}", product_id, resp_data.result.sync_product.name);
        Ok(resp_data.result)
    }
    
    pub async fn get_catalog_product(&self, product_id: i64) -> Result<PrintfulCatalogProduct> {
        let url = format!("https://api.printful.com/products/{}", product_id);
        let resp = self.client.get(&url).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printful API error: {}", err_text));
        }

        let resp_data: PrintfulResponse<PrintfulCatalogProduct> = resp.json().await?;
        Ok(resp_data.result)
    }

    pub async fn submit_order(&self, order: &PrintfulOrderRequest) -> Result<PrintfulOrderResponse> {
        let url = "https://api.printful.com/orders";
        let resp = self.client.post(url).header("X-PF-Store-Id", &self.store_id).json(order).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printful API error: {}", err_text));
        }

        let resp_data: PrintfulResponse<PrintfulOrderResponse> = resp.json().await?;
        Ok(resp_data.result)
    }

    pub async fn calculate_shipping(&self, req: &PrintfulShippingRequest) -> Result<Vec<PrintfulShippingRate>> {
        let url = "https://api.printful.com/shipping/rates";
        let resp = self.client.post(url).header("X-PF-Store-Id", &self.store_id).json(req).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printful API error: {}", err_text));
        }

        let resp_data: PrintfulResponse<Vec<PrintfulShippingRate>> = resp.json().await?;
        Ok(resp_data.result)
    }

    pub async fn register_webhook(&self, url: &str, types: Vec<&str>) -> Result<PrintfulWebhookResponse> {
        let url_endpoint = "https://api.printful.com/webhooks";
        let payload = serde_json::json!({
            "url": url,
            "types": types
        });
        let resp = self.client.post(url_endpoint).header("X-PF-Store-Id", &self.store_id).json(&payload).send().await?;

        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printful API error: {}", err_text));
        }

        let resp_data: PrintfulResponse<PrintfulWebhookResponse> = resp.json().await?;
        Ok(resp_data.result)
    }

    pub async fn list_stores_static(api_token: &str) -> Result<Vec<PrintfulStore>> {
        let mut headers = header::HeaderMap::new();
        let mut auth_val = header::HeaderValue::from_str(&format!("Bearer {}", api_token)).unwrap();
        auth_val.set_sensitive(true);
        headers.insert(header::AUTHORIZATION, auth_val);
        headers.insert(header::USER_AGENT, header::HeaderValue::from_static("RaveCMS/1.0"));

        let client = Client::builder()
            .default_headers(headers)
            .build()?;

        let resp = client.get("https://api.printful.com/stores").send().await?;
        
        if !resp.status().is_success() {
            let err_text = resp.text().await?;
            return Err(anyhow!("Printful API error: {}", err_text));
        }

        let resp_data: PrintfulResponse<Vec<PrintfulStore>> = resp.json().await?;
        Ok(resp_data.result)
    }
}

// --- Printful API Types ---

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulResponse<T> {
    pub code: u32,
    pub result: T,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulListResponse<T> {
    pub code: u32,
    pub result: Vec<T>,
    pub paging: PrintfulPaging,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulPaging {
    pub total: u32,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulStore {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulSyncProduct {
    pub id: i64,
    pub external_id: String,
    pub name: String,
    pub variants: u32,
    pub synced: u32,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulProductDetail {
    pub sync_product: PrintfulSyncProductInfo,
    pub sync_variants: Vec<PrintfulSyncVariant>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulSyncProductInfo {
    pub id: i64,
    pub external_id: String,
    pub name: String,
    pub thumbnail_url: Option<String>,
    pub product_id: Option<i64>, // The catalog product ID
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulSyncVariant {
    pub id: i64,
    pub external_id: String,
    pub sync_product_id: i64,
    pub name: String,
    pub synced: bool,
    pub thumbnail_url: Option<String>,
    pub retail_price: String,
    pub currency: String,
    pub variant_id: i64, // The Printful catalog variant ID
    pub sku: Option<String>,
    pub files: Vec<PrintfulFile>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulFile {
    pub r#type: String, // e.g. "preview", "thumbnail"
    pub preview_url: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PrintfulCatalogProduct {
    pub id: i64,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct PrintfulOrderRequest {
    pub external_id: String,
    pub recipient: PrintfulRecipient,
    pub items: Vec<PrintfulOrderItem>,
}

#[derive(Debug, Serialize)]
pub struct PrintfulRecipient {
    pub name: String,
    pub address1: String,
    pub address2: Option<String>,
    pub city: String,
    pub state_code: String,
    pub country_code: String,
    pub zip: String,
    pub email: String,
    pub phone: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PrintfulOrderItem {
    pub sync_variant_id: Option<i64>,
    pub variant_id: Option<i64>,
    pub quantity: i32,
}

#[derive(Debug, Deserialize)]
pub struct PrintfulOrderResponse {
    pub id: i64,
    pub status: String,
    #[serde(rename = "external_id")]
    #[allow(dead_code)]
    pub external_id: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct PrintfulWebhookResponse {
    #[allow(dead_code)]
    pub url: String,
    pub types: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct PrintfulShippingRequest {
    pub recipient: PrintfulRecipient,
    pub items: Vec<PrintfulOrderItem>,
}

#[derive(Debug, Deserialize)]
pub struct PrintfulShippingRate {
    pub id: String,
    pub name: String,
    pub rate: String,
    #[allow(dead_code)]
    pub currency: String,
    pub min_delivery_days: Option<u32>,
    pub max_delivery_days: Option<u32>,
}
