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

pub async fn get_shipping_rates(state: &AppState, order: &FullOrder) -> Vec<Value> {
    let zones_json = state.settings.get_string("zones").await.unwrap_or(None);
    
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
                    let mut valid_rates = Vec::new();
                    for rate in &zone.rates {
                        let val = if zone.mode == "price" || zone.mode == "Ship" {
                            order.subtotal_price as f64
                        } else {
                            order.total_weight as f64
                        };

                        let min = rate.get_min();
                        let max = rate.get_max();
                        let r = rate.get_rate();

                        let min_pass = min <= val;

                        let max_pass = max.is_none()
                            || (max.unwrap() >= min && max.unwrap() > val);

                        if min_pass && max_pass {
                            valid_rates.push(json!({
                                "name": rate.name,
                                "rate": (r * 100.0) as i32,
                                "checked": ""
                            }));
                        }
                    }

                    if !valid_rates.is_empty() {
                        valid_rates[0]["checked"] = "checked".into();
                    }
                    return valid_rates;
                }
            }
        }
    }
    Vec::new()
}
