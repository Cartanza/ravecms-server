use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ProviderKind {
    Printify,
    Printful,
    Gelato,
}

impl ProviderKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::Printify => "printify",
            ProviderKind::Printful => "printful",
            ProviderKind::Gelato => "gelato",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodProduct {
    pub external_id: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub images: Vec<PodImage>,
    pub variants: Vec<PodVariant>,
    pub options: Vec<PodOption>,
    pub blueprint_id: Option<i64>,
    pub print_provider_id: Option<i64>,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodImage {
    pub src: String,
    pub variant_ids: Vec<String>,
    pub position: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodVariant {
    pub external_id: String,
    pub sku: Option<String>,
    pub price: i32,              // Retail price in cents
    pub cost: i32,               // Your cost in cents
    pub weight_grams: i32,
    pub weight_unit: Option<String>,
    pub image_src: Option<String>,
    pub is_available: bool,
    pub option_values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodOption {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FulfillmentOrderRequest {
    pub external_id: String,
    pub line_items: Vec<FulfillmentLineItem>,
    pub shipping_address: FulfillmentAddress,
    pub shipping_method: ShippingMethod,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FulfillmentLineItem {
    pub external_product_id: String,
    pub external_variant_id: String,
    pub quantity: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FulfillmentAddress {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: Option<String>,
    pub address1: String,
    pub address2: Option<String>,
    pub city: String,
    pub region: String,
    pub country: String,
    pub zip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ShippingMethod {
    Standard,
    Express,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FulfillmentResult {
    pub provider_order_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShippingRate {
    pub id: String,
    pub name: String,
    pub price: i32,
    pub provider: String,
    pub estimated_days: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct TrackingInfo {
    pub carrier: String,
    pub tracking_number: String,
    pub tracking_url: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PodAccount {
    pub id: String,
    pub title: String,
}
