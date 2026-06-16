//! Checkout shipping service.
//!
//! Handles shipping rate calculation for orders.

use crate::models::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Debug)]
struct ShippingRate {
    #[serde(alias = "dollar_min", alias = "min")]
    min: serde_json::Value,
    #[serde(alias = "dollar_max", alias = "max")]
    max: serde_json::Value,
    #[serde(alias = "dollar_rate", alias = "rate")]
    rate: serde_json::Value,
    name: String,
}

impl ShippingRate {
    fn get_min(&self) -> f64 {
        match &self.min {
            serde_json::Value::Number(n) => n.as_f64().unwrap_or(0.0),
            serde_json::Value::String(s) => s.parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    
    fn get_max(&self) -> Option<f64> {
        match &self.max {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(s) if !s.is_empty() => s.parse().ok(),
            _ => None,
        }
    }
    
    fn get_rate(&self) -> f64 {
        match &self.rate {
            serde_json::Value::Number(n) => n.as_f64().unwrap_or(0.0),
            serde_json::Value::String(s) => s.parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ZoneCountry {
    pub code: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Debug)]
struct ShippingZone {
    name: String,
    mode: String,
    #[serde(default)]
    countries: Vec<ZoneCountry>,
    rates: Vec<ShippingRate>,
}

use crate::services::fulfillment::{FulfillmentLineItem, FulfillmentAddress};

pub async fn get_shipping_rates(state: &AppState, order: &FullOrder) -> Vec<Value> {
    let zones_json = state.settings.get_string("zones").await.unwrap_or(None);
    
    let mut final_rates = Vec::new();

    // 1. Check for POD items and get their rates
    let mut pod_items_by_provider: std::collections::HashMap<String, Vec<FulfillmentLineItem>> = std::collections::HashMap::new();
    let mut pod_address = None;

    if let Some(shipping_addr) = &order.shipping_address {
        pod_address = Some(FulfillmentAddress {
            first_name: shipping_addr.first_name.clone().unwrap_or_default(),
            last_name: shipping_addr.last_name.clone().unwrap_or_default(),
            email: "".to_string(), // Will be filled if we have it
            phone: shipping_addr.phone.clone(),
            address1: shipping_addr.address1.clone().unwrap_or_default(),
            address2: shipping_addr.address2.clone(),
            city: shipping_addr.city.clone().unwrap_or_default(),
            region: shipping_addr.state.clone().unwrap_or_default(),
            country: shipping_addr.country.clone().unwrap_or_default(),
            zip: shipping_addr.zip.clone().unwrap_or_default(),
        });
    }

    for item in &order.items {
        if let Some(variant) = item.get("variant") {
            let provider_name = variant.get("fullfillment_service").and_then(|v| v.as_str());
            let ext_product_id = variant.get("pod_external_product_id").and_then(|v| v.as_str());
            let ext_variant_id = variant.get("pod_external_variant_id").and_then(|v| v.as_str());

            if let (Some(p), Some(prod), Some(v)) = (provider_name, ext_product_id, ext_variant_id) {
                let quantity = item.get("quantity").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
                pod_items_by_provider.entry(p.to_string()).or_default().push(FulfillmentLineItem {
                    external_product_id: prod.to_string(),
                    external_variant_id: v.to_string(),
                    quantity,
                });
            }
        }
    }

    if !pod_items_by_provider.is_empty() && pod_address.is_some() {
        let addr = pod_address.unwrap();
        for (provider_name, items) in pod_items_by_provider {
            if let Some(provider) = state.fulfillment.get(&provider_name) {
                match provider.calculate_shipping(&items, &addr).await {
                    Ok(rates) => {
                        for r in rates {
                            final_rates.push(json!({
                                "name": format!("{} ({})", r.name, provider.name()),
                                "rate": r.price,
                                "checked": ""
                            }));
                        }
                    }
                    Err(e) => tracing::error!("Failed to calculate POD shipping for {}: {:?}", provider_name, e),
                }
            }
        }
    }

    // 2. Add standard zone-based rates
    if let Some(zones_json) = zones_json {
        let zones: Vec<ShippingZone> = serde_json::from_str(&zones_json).unwrap_or_default();

        if let Some(shipping_addr) = &order.shipping_address {
            if let Some(country) = &shipping_addr.country {
                if let Some(zone) = zones.into_iter().find(|z| {
                    &z.name == country
                        || z.countries
                            .iter()
                            .any(|c| &c.name == country || &c.code == country)
                }) {
                    for rate in &zone.rates {
                        let val = if zone.mode == "price" || zone.mode == "Ship" {
                            order.subtotal_price as f64
                        } else {
                            order.total_weight as f64
                        };

                        let min = rate.get_min();
                        let max = rate.get_max();
                        let r = rate.get_rate();

                        if min <= val && (max.is_none() || (max.unwrap() >= min && max.unwrap() > val)) {
                            final_rates.push(json!({
                                "name": rate.name,
                                "rate": (r * 100.0) as i32,
                                "checked": ""
                            }));
                        }
                    }
                }
            }
        }
    }

    if !final_rates.is_empty() {
        final_rates[0]["checked"] = "checked".into();
    }
    final_rates
}
