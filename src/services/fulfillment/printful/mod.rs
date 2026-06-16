use async_trait::async_trait;
use anyhow::Result;
use crate::services::fulfillment::{
    FulfillmentProvider, ProviderKind, PodProduct, PodVariant, PodOption, PodImage, 
    FulfillmentOrderRequest, FulfillmentResult, ShippingRate, FulfillmentLineItem, 
    FulfillmentAddress, PodAccount
};
use crate::services::fulfillment::printful::client::{
    PrintfulClient, PrintfulOrderRequest, PrintfulRecipient, PrintfulOrderItem
};

pub mod client;

use crate::services::settings_cache::SettingsCache;
use std::sync::Arc;

pub struct PrintfulProvider {
    settings: Arc<SettingsCache>,
}

impl PrintfulProvider {
    pub fn new(settings: Arc<SettingsCache>) -> Self {
        Self {
            settings,
        }
    }

    async fn get_client(&self) -> Result<PrintfulClient> {
        let token = self.settings.get_string("printful_api_token").await
            .map_err(|e| anyhow::anyhow!(e))?
            .unwrap_or_else(|| std::env::var("PRINTFUL_API_TOKEN").unwrap_or_default());
        let store_id = self.settings.get_string("printful_shop_id").await
            .map_err(|e| anyhow::anyhow!(e))?
            .unwrap_or_else(|| std::env::var("PRINTFUL_SHOP_ID").unwrap_or_default());

        if token.is_empty() || store_id.is_empty() {
            return Err(anyhow::anyhow!("Printful API token or Store ID not configured"));
        }

        Ok(PrintfulClient::new(token, store_id))
    }
}

#[async_trait]
impl FulfillmentProvider for PrintfulProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Printful
    }

    fn name(&self) -> &str {
        "Printful"
    }

    async fn list_accounts(&self) -> Result<Vec<PodAccount>> {
        let token = self.settings.get_string("printful_api_token").await
            .map_err(|e| anyhow::anyhow!(e))?
            .unwrap_or_else(|| std::env::var("PRINTFUL_API_TOKEN").unwrap_or_default());
        
        self.list_accounts_with_token(&token).await
    }

    async fn list_accounts_with_token(&self, token: &str) -> Result<Vec<PodAccount>> {
        let stores = PrintfulClient::list_stores_static(token).await?;
        Ok(stores.into_iter().map(|s| PodAccount {
            id: s.id.to_string(),
            title: s.name,
        }).collect())
    }

    async fn list_products(&self, page: u32) -> Result<Vec<PodProduct>> {
        tracing::info!("Starting Printful product sync for page {}", page);
        let client = self.get_client().await?;
        let resp = client.list_products(page).await?;
        
        let mut products = Vec::new();
        tracing::info!("Processing {} Printful products", resp.result.len());
        for p in resp.result {
            // Printful list_products doesn't return full details, we need to fetch them
            match client.get_product(&p.id.to_string()).await {
                Ok(detail) => {
                    let mut description = String::new();
                    if let Some(catalog_id) = detail.sync_product.product_id {
                        if let Ok(catalog) = client.get_catalog_product(catalog_id).await {
                            description = catalog.description;
                        }
                    }
                    products.push(map_printful_product(detail, description));
                },
                Err(e) => {
                    tracing::error!("Failed to fetch details for Printful product {}: {:?}", p.id, e);
                }
            }
        }
        tracing::info!("Collected {} Printful products for synchronization", products.len());
        Ok(products)
    }

    async fn get_product(&self, external_id: &str) -> Result<PodProduct> {
        let client = self.get_client().await?;
        let p = client.get_product(external_id).await?;
        let mut description = String::new();
        if let Some(catalog_id) = p.sync_product.product_id {
            if let Ok(catalog) = client.get_catalog_product(catalog_id).await {
                description = catalog.description;
            }
        }
        Ok(map_printful_product(p, description))
    }

    async fn submit_order(&self, order: &FulfillmentOrderRequest) -> Result<FulfillmentResult> {
        let printful_req = PrintfulOrderRequest {
            external_id: order.external_id.clone(),
            recipient: PrintfulRecipient {
                name: format!("{} {}", order.shipping_address.first_name, order.shipping_address.last_name),
                address1: order.shipping_address.address1.clone(),
                address2: order.shipping_address.address2.clone(),
                city: order.shipping_address.city.clone(),
                state_code: order.shipping_address.region.clone(),
                country_code: order.shipping_address.country.clone(),
                zip: order.shipping_address.zip.clone(),
                email: order.shipping_address.email.clone(),
                phone: order.shipping_address.phone.clone(),
            },
            items: order.line_items.iter().map(|item| PrintfulOrderItem {
                sync_variant_id: item.external_variant_id.parse().ok(),
                variant_id: None,
                quantity: item.quantity,
            }).collect(),
        };

        let client = self.get_client().await?;
        let result = client.submit_order(&printful_req).await?;
        
        Ok(FulfillmentResult {
            provider_order_id: result.id.to_string(),
            status: result.status,
        })
    }

    async fn send_to_production(&self, _provider_order_id: &str) -> Result<()> {
        // Printful orders can be sent to production by default or manually in dashboard.
        // There is a confirm endpoint but it depends on store settings.
        Ok(())
    }

    async fn cancel_order(&self, _provider_order_id: &str) -> Result<bool> {
        // Implement cancel via client if needed
        Ok(false)
    }

    async fn get_order_status(&self, _provider_order_id: &str) -> Result<String> {
        Ok("pending".into())
    }

    async fn register_webhooks(&self, base_url: &str) -> Result<Vec<String>> {
        let webhook_url = format!("{}/fulfillment/printful/webhook", base_url);
        let topics = vec!["package_shipped", "package_returned", "order_failed", "order_canceled"];
        
        let client = self.get_client().await?;
        let resp = client.register_webhook(&webhook_url, topics).await?;
        
        Ok(resp.types.into_iter().map(|t| format!("{}: registered", t)).collect())
    }

    async fn calculate_shipping(
        &self,
        items: &[FulfillmentLineItem],
        address: &FulfillmentAddress,
    ) -> Result<Vec<ShippingRate>> {
        let client = self.get_client().await?;
        let req = crate::services::fulfillment::printful::client::PrintfulShippingRequest {
            recipient: PrintfulRecipient {
                name: format!("{} {}", address.first_name, address.last_name),
                address1: address.address1.clone(),
                address2: address.address2.clone(),
                city: address.city.clone(),
                state_code: address.region.clone(),
                country_code: address.country.clone(),
                zip: address.zip.clone(),
                email: address.email.clone(),
                phone: address.phone.clone(),
            },
            items: items.iter().map(|item| PrintfulOrderItem {
                sync_variant_id: item.external_variant_id.parse().ok(),
                variant_id: None,
                quantity: item.quantity,
            }).collect(),
        };

        let rates = client.calculate_shipping(&req).await?;
        Ok(rates.into_iter().map(|r| ShippingRate {
            id: r.id,
            name: r.name,
            price: (r.rate.parse::<f64>().unwrap_or(0.0) * 100.0) as i32,
            provider: "printful".to_string(),
            estimated_days: Some((r.min_delivery_days.unwrap_or(1), r.max_delivery_days.unwrap_or(14))),
        }).collect())
    }

    async fn check_variant_availability(&self, _external_product_id: &str) -> Result<Vec<(String, bool)>> {
        // Printful returns availability in the product detail
        Ok(vec![])
    }
}

fn map_printful_product(p: crate::services::fulfillment::printful::client::PrintfulProductDetail, description: String) -> PodProduct {
    let mut pod_images = Vec::new();
    
    // Add main product image
    let mut main_image = p.sync_product.thumbnail_url.clone().unwrap_or_default();
    if main_image.is_empty() {
        if let Some(first_var) = p.sync_variants.first() {
            main_image = first_var.thumbnail_url.clone()
                .or_else(|| first_var.files.iter()
                    .find(|f| f.r#type == "preview" || f.r#type == "thumbnail")
                    .and_then(|f| f.preview_url.clone())
                ).unwrap_or_default();
        }
    }

    pod_images.push(PodImage {
        src: main_image.clone(),
        variant_ids: vec![],
        position: "1".to_string(),
        is_default: true,
    });

    // Collect all preview images from variants
    for variant in &p.sync_variants {
        for file in &variant.files {
            if (file.r#type == "preview" || file.r#type == "thumbnail") && file.preview_url.is_some() {
                let url = file.preview_url.as_ref().unwrap().clone();
                if !pod_images.iter().any(|img| img.src == url) {
                    pod_images.push(PodImage {
                        src: url,
                        variant_ids: vec![variant.id.to_string()],
                        position: (pod_images.len() + 1).to_string(),
                        is_default: false,
                    });
                }
            }
        }
    }

    let product_name = &p.sync_product.name;
    
    // Try to parse options from variant names
    // Typically "Product Name - Option1 / Option2"
    let mut variants = Vec::new();
    let mut all_option_names = Vec::new();

    for v in p.sync_variants {
        let name = v.name.clone();
        let option_part = if name.starts_with(product_name) {
            let part = name.replacen(product_name, "", 1);
            let part = part.trim_start_matches(" - ").trim_start_matches(" (").trim_end_matches(')');
            part.to_string()
        } else {
            name
        };

        let option_values: Vec<String> = option_part.split(" / ").map(|s| s.trim().to_string()).collect();
        
        // Keep track of how many options we find to build the options structure
        if option_values.len() > all_option_names.len() {
            for i in all_option_names.len()..option_values.len() {
                all_option_names.push(format!("Option {}", i + 1));
            }
        }

        let mut image_src = v.thumbnail_url.clone();
        if image_src.is_none() {
            // Fallback to the first preview file
            image_src = v.files.iter()
                .find(|f| f.r#type == "preview" || f.r#type == "thumbnail")
                .and_then(|f| f.preview_url.clone());
        }
        if image_src.is_none() {
            image_src = Some(main_image.clone());
        }

        variants.push(PodVariant {
            external_id: v.id.to_string(),
            sku: v.sku,
            price: (v.retail_price.parse::<f64>().unwrap_or(0.0) * 100.0) as i32,
            cost: (v.retail_price.parse::<f64>().unwrap_or(0.0) * 100.0) as i32, // Simplified
            weight_grams: 0,
            weight_unit: None,
            image_src,
            is_available: v.synced,
            option_values,
        });
    }

    let options = all_option_names.into_iter().enumerate().map(|(i, mut name)| {
        let values: std::collections::HashSet<String> = variants.iter().filter_map(|v| v.option_values.get(i).cloned()).collect();
        let values_vec: Vec<String> = values.into_iter().collect();
        
        // Try to guess option name if it's still "Option X"
        if name.starts_with("Option") {
            if values_vec.iter().any(|v| ["Small", "Medium", "Large", "S", "M", "L", "XL", "2XL"].contains(&v.as_str())) {
                name = "Size".to_string();
            } else if values_vec.iter().any(|v| ["Black", "White", "Red", "Blue", "Green"].contains(&v.as_str())) {
                name = "Color".to_string();
            }
        }

        PodOption {
            name,
            values: values_vec,
        }
    }).collect();

    PodProduct {
        external_id: p.sync_product.id.to_string(),
        title: product_name.clone(),
        description,
        tags: vec![],
        images: pod_images,
        variants,
        options,
        blueprint_id: p.sync_product.product_id,
        print_provider_id: None,
        visible: true,
    }
}
