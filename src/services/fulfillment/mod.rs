use std::collections::HashMap;
use std::sync::Arc;
use async_trait::async_trait;
use anyhow::Result;

pub mod types;
pub mod product_sync;
pub mod order_fulfillment;
pub use order_fulfillment::fulfill_order;
pub mod email_service;
pub mod printify;
pub mod printful;

pub use types::*;

#[async_trait]
pub trait FulfillmentProvider: Send + Sync {
    /// Which provider this is (for DB storage)
    fn kind(&self) -> ProviderKind;

    /// Human-readable name
    fn name(&self) -> &str;

    // --- Account Management ---
    async fn list_accounts(&self) -> Result<Vec<PodAccount>>;
    async fn list_accounts_with_token(&self, token: &str) -> Result<Vec<PodAccount>>;

    // --- Product Sync ---
    async fn list_products(&self, page: u32) -> Result<Vec<PodProduct>>;
    async fn get_product(&self, external_id: &str) -> Result<PodProduct>;

    // --- Order Fulfillment ---
    async fn submit_order(&self, order: &FulfillmentOrderRequest) -> Result<FulfillmentResult>;
    async fn send_to_production(&self, provider_order_id: &str) -> Result<()>;
    async fn cancel_order(&self, provider_order_id: &str) -> Result<bool>;
    async fn get_order_status(&self, provider_order_id: &str) -> Result<String>;
    async fn register_webhooks(&self, base_url: &str) -> Result<Vec<String>>;

    // --- Shipping ---
    async fn calculate_shipping(
        &self,
        items: &[FulfillmentLineItem],
        address: &FulfillmentAddress,
    ) -> Result<Vec<ShippingRate>>;

    // --- Stock ---
    async fn check_variant_availability(&self, external_product_id: &str) -> Result<Vec<(String, bool)>>;
}

#[derive(Clone)]
pub struct FulfillmentRegistry {
    providers: HashMap<String, Arc<dyn FulfillmentProvider>>,
}

impl FulfillmentRegistry {
    pub fn new() -> Self {
        Self {
            providers: HashMap::new(),
        }
    }

    pub fn register(&mut self, provider: Arc<dyn FulfillmentProvider>) {
        self.providers.insert(provider.kind().as_str().to_string(), provider);
    }

    /// Get the provider that fulfills a given product
    pub fn get(&self, provider_name: &str) -> Option<&Arc<dyn FulfillmentProvider>> {
        self.providers.get(provider_name)
    }

    /// Get all registered providers (for full sync)
    pub fn all(&self) -> impl Iterator<Item = &Arc<dyn FulfillmentProvider>> {
        self.providers.values()
    }
}

impl Default for FulfillmentRegistry {
    fn default() -> Self {
        Self::new()
    }
}
