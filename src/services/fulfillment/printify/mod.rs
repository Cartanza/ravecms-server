use async_trait::async_trait;
use anyhow::Result;
use crate::services::fulfillment::{FulfillmentProvider, ProviderKind, PodProduct, PodVariant, PodOption, PodImage, FulfillmentOrderRequest, FulfillmentResult, ShippingRate, FulfillmentLineItem, FulfillmentAddress, ShippingMethod};
use crate::services::fulfillment::printify::client::{PrintifyClient, PrintifyProduct, PrintifyOrderRequest, PrintifyLineItem, PrintifyAddress};

pub mod client;

use crate::services::settings_cache::SettingsCache;
use std::sync::Arc;

pub struct PrintifyProvider {
    settings: Arc<SettingsCache>,
}

impl PrintifyProvider {
    pub fn new(settings: Arc<SettingsCache>) -> Self {
        Self {
            settings,
        }
    }

    async fn get_client(&self) -> Result<PrintifyClient> {
        let token = self.settings.get_string("printify_api_token").await
            .map_err(|e| anyhow::anyhow!(e))?
            .unwrap_or_else(|| std::env::var("PRINTIFY_API_TOKEN").unwrap_or_default());
        let shop_id = self.settings.get_string("printify_shop_id").await
            .map_err(|e| anyhow::anyhow!(e))?
            .unwrap_or_else(|| std::env::var("PRINTIFY_SHOP_ID").unwrap_or_default());

        if token.is_empty() || shop_id.is_empty() {
            return Err(anyhow::anyhow!("Printify API token or Shop ID not configured"));
        }

        Ok(PrintifyClient::new(token, shop_id))
    }
}

#[async_trait]
impl FulfillmentProvider for PrintifyProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Printify
    }

    fn name(&self) -> &str {
        "Printify"
    }

    async fn list_accounts(&self) -> Result<Vec<crate::services::fulfillment::PodAccount>> {
        let token = self.settings.get_string("printify_api_token").await
            .map_err(|e| anyhow::anyhow!(e))?
            .unwrap_or_else(|| std::env::var("PRINTIFY_API_TOKEN").unwrap_or_default());
        
        self.list_accounts_with_token(&token).await
    }

    async fn list_accounts_with_token(&self, token: &str) -> Result<Vec<crate::services::fulfillment::PodAccount>> {
        let shops = PrintifyClient::list_shops_static(token).await?;
        Ok(shops.into_iter().map(|s| crate::services::fulfillment::PodAccount {
            id: s.id.to_string(),
            title: s.title,
        }).collect())
    }

    async fn list_products(&self, page: u32) -> Result<Vec<PodProduct>> {
        if page > 1 {
            return Ok(Vec::new());
        }

        let client = self.get_client().await?;
        let mut all_products = Vec::new();
        let mut api_page = 1;

        loop {
            let resp = client.list_products(api_page).await?;
            if resp.data.is_empty() {
                break;
            }
            let has_more = resp.current_page < resp.last_page;

            for p in resp.data {
                if p.is_published_or_publishing() {
                    all_products.push(p.into_pod_product());
                }
            }

            if !has_more {
                break;
            }
            api_page += 1;
        }

        Ok(all_products)
    }

    async fn get_product(&self, external_id: &str) -> Result<PodProduct> {
        let client = self.get_client().await?;
        let p = client.get_product(external_id).await?;
        Ok(p.into_pod_product())
    }

    async fn submit_order(&self, order: &FulfillmentOrderRequest) -> Result<FulfillmentResult> {
        let printify_req = PrintifyOrderRequest {
            external_id: order.external_id.clone(),
            label: Some(format!("Order #{}", order.external_id)),
            line_items: order.line_items.iter().map(|item| PrintifyLineItem {
                product_id: item.external_product_id.clone(),
                variant_id: item.external_variant_id.parse().unwrap_or(0),
                quantity: item.quantity,
            }).collect(),
            shipping_method: match order.shipping_method {
                ShippingMethod::Standard => 1,
                ShippingMethod::Express => 2,
            },
            address_to: PrintifyAddress {
                first_name: order.shipping_address.first_name.clone(),
                last_name: order.shipping_address.last_name.clone(),
                email: order.shipping_address.email.clone(),
                phone: order.shipping_address.phone.clone().unwrap_or_default(),
                address1: order.shipping_address.address1.clone(),
                address2: order.shipping_address.address2.clone().unwrap_or_default(),
                city: order.shipping_address.city.clone(),
                region: order.shipping_address.region.clone(),
                country: order.shipping_address.country.clone(),
                zip: order.shipping_address.zip.clone(),
            },
        };

        let client = self.get_client().await?;
        let result = client.submit_order(&printify_req).await?;
        
        // Auto-fulfill if needed (handled by the caller or provider-specific flag)
        // For now, we just submit the order. The implementation plan suggests auto-production is optional.
        
        Ok(FulfillmentResult {
            provider_order_id: result.id,
            status: result.status.unwrap_or_else(|| "pending".to_string()),
        })
    }

    async fn send_to_production(&self, provider_order_id: &str) -> Result<()> {
        let client = self.get_client().await?;
        client.send_to_production(provider_order_id).await?;
        Ok(())
    }

    async fn cancel_order(&self, provider_order_id: &str) -> Result<bool> {
        let client = self.get_client().await?;
        match client.cancel_order(provider_order_id).await {
            Ok(_) => Ok(true),
            Err(_) => Ok(false), // Printify might error if it's already in production
        }
    }

    async fn get_order_status(&self, _provider_order_id: &str) -> Result<String> {
        // We'd need a GET /orders/{id} endpoint in PrintifyClient
        // For now, let's keep it simple
        Ok("pending".into())
    }

    async fn register_webhooks(&self, base_url: &str) -> Result<Vec<String>> {
        let topics = vec!["order:created", "order:updated", "order:shipment:created", "order:shipment:delivered"];
        let mut secrets = Vec::new();
        let webhook_url = format!("{}/fulfillment/printify/webhook", base_url);

        let client = self.get_client().await?;
        
        // 1. Clean up ALL existing webhooks for the same URL to avoid 9002
        match client.list_webhooks().await {
            Ok(existing) => {
                tracing::info!("Found {} existing webhooks", existing.len());
                for wh in existing {
                    tracing::info!("Existing webhook: id={}, topic={}, url={}", wh.id, wh.topic, wh.url);
                    if wh.url == webhook_url {
                        // Extract host from the URL for the required query parameter
                        let host = url::Url::parse(&wh.url)
                            .ok()
                            .and_then(|u| u.host_str().map(|h| h.to_string()))
                            .unwrap_or_default();
                        match client.delete_webhook(&wh.id, &host).await {
                            Ok(_) => tracing::info!("Deleted webhook {} ({})", wh.id, wh.topic),
                            Err(e) => tracing::error!("Failed to delete webhook {}: {:?}", wh.id, e),
                        }
                    }
                }
            }
            Err(e) => {
                tracing::error!("Failed to list existing webhooks: {:?}", e);
            }
        }

        // 2. Register new webhooks
        let mut registered_count = 0;
        for topic in topics {
            match client.register_webhook(topic, &webhook_url).await {
                Ok(resp) => {
                    registered_count += 1;
                    tracing::info!("Successfully registered Printify webhook for {}: secret={:?}", topic, resp.secret.as_deref().map(|s| &s[..4.min(s.len())]));
                    if let Some(secret) = resp.secret {
                        secrets.push(format!("{}: {}", topic, secret));
                    }
                }
                Err(e) => {
                    tracing::error!("Failed to register Printify webhook for {}: {:?}", topic, e);
                    // If it still fails (e.g. 9004), we return the error to the user
                    if e.to_string().contains("9004") {
                        return Err(anyhow::anyhow!("Webhook validation failed (9004). Ensure your site is publicly accessible via HTTPS."));
                    }
                }
            }
        }

        tracing::info!("Webhook registration complete: {} registered, {} secrets collected", registered_count, secrets.len());

        if registered_count == 0 {
            return Err(anyhow::anyhow!("Failed to register any webhooks."));
        }

        // If registrations succeeded but no secrets returned, still consider it a success
        if secrets.is_empty() {
            secrets.push("Webhooks registered successfully (secrets managed by Printify)".to_string());
        }

        Ok(secrets)
    }

    async fn calculate_shipping(
        &self,
        items: &[FulfillmentLineItem],
        address: &FulfillmentAddress,
    ) -> Result<Vec<ShippingRate>> {
        let client = self.get_client().await?;
        let req = client::PrintifyShippingRequest {
            address_to: client::PrintifyAddress {
                first_name: address.first_name.clone(),
                last_name: address.last_name.clone(),
                email: address.email.clone(),
                phone: address.phone.clone().unwrap_or_default(),
                address1: address.address1.clone(),
                address2: address.address2.clone().unwrap_or_default(),
                city: address.city.clone(),
                region: address.region.clone(),
                country: address.country.clone(),
                zip: address.zip.clone(),
            },
            line_items: items.iter().map(|item| client::PrintifyLineItem {
                product_id: item.external_product_id.clone(),
                variant_id: item.external_variant_id.parse().unwrap_or(0),
                quantity: item.quantity,
            }).collect(),
        };

        let resp = client.calculate_shipping(&req).await?;
        let mut rates = Vec::new();
        
        rates.push(ShippingRate {
            id: "standard".to_string(),
            name: "Standard Shipping".to_string(),
            price: resp.standard,
            provider: "printify".to_string(),
            estimated_days: None,
        });

        if let Some(express) = resp.express {
            rates.push(ShippingRate {
                id: "express".to_string(),
                name: "Express Shipping".to_string(),
                price: express,
                provider: "printify".to_string(),
                estimated_days: None,
            });
        }

        Ok(rates)
    }

    async fn check_variant_availability(&self, external_product_id: &str) -> Result<Vec<(String, bool)>> {
        let client = self.get_client().await?;
        let p = client.get_product(external_product_id).await?;
        Ok(p.variants.into_iter().map(|v| (v.id.to_string(), v.is_available)).collect())
    }
}

impl PrintifyProduct {
    pub fn is_published_or_publishing(&self) -> bool {
        if self.is_locked {
            return true;
        }
        if let Some(ref ext) = self.external {
            let has_id = ext.id.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
            let has_handle = ext.handle.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
            return has_id || has_handle;
        }
        false
    }

    pub fn into_pod_product(self) -> PodProduct {
        // Build image map: variant_id -> first image src
        let mut variant_image_map: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
        // Use a stable sort for images to pick the primary one for each variant
        let mut sorted_images = self.images.clone();
        sorted_images.sort_by_key(|img| img.position.parse::<i32>().unwrap_or(999));
        for img in &sorted_images {
            for vid in &img.variant_ids {
                variant_image_map.entry(*vid).or_insert(img.src.clone());
            }
        }

        // Build a lookup map: Printify option value ID -> (option_index, title)
        // This lets us correctly resolve variant.options (list of numeric IDs) to text values.
        let mut opt_val_lookup: std::collections::HashMap<i64, (usize, String)> = std::collections::HashMap::new();
        for (opt_idx, opt) in self.options.iter().enumerate() {
            for val in &opt.values {
                opt_val_lookup.insert(val.id, (opt_idx, val.title.clone()));
            }
        }

        PodProduct {
            external_id: self.id,
            title: self.title,
            description: self.description,
            tags: self.tags,
            images: self.images.into_iter().map(|img| PodImage {
                src: img.src,
                variant_ids: img.variant_ids.into_iter().map(|id| id.to_string()).collect(),
                position: img.position,
                is_default: img.is_default,
            }).collect(),
            variants: self.variants.into_iter().map(|v| {
                // Map the Printify numeric option value IDs to their canonical text titles,
                // sorted by option index so they align with our options array.
                let mut resolved: Vec<(usize, String)> = v.options.iter()
                    .filter_map(|id| opt_val_lookup.get(id).cloned())
                    .collect();
                resolved.sort_by_key(|(idx, _)| *idx);
                let option_values: Vec<String> = resolved.into_iter().map(|(_, title)| title).collect();

                let vid = v.id;
                PodVariant {
                    external_id: vid.to_string(),
                    sku: v.sku,
                    price: v.price,
                    cost: v.cost,
                    weight_grams: v.grams,
                    weight_unit: Some("g".to_string()),
                    image_src: variant_image_map.get(&vid).cloned(),
                    is_available: v.is_available && v.is_enabled,
                    option_values,
                }
            }).collect(),
            options: self.options.into_iter().map(|opt| PodOption {
                name: opt.name,
                values: opt.values.into_iter().map(|v| v.title).collect(),
            }).collect(),
            blueprint_id: Some(self.blueprint_id),
            print_provider_id: Some(self.print_provider_id),
            visible: self.visible,
        }
    }
}
