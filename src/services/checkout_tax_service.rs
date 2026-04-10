//! Checkout tax service.
//!
//! Handles tax calculation for orders.

use crate::models::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn generate_id() -> String {
    uuid::Uuid::new_v4().to_string().replace("-", "")
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TaxSettings {
    #[serde(default)]
    pub taxes_enabled: bool,
    #[serde(default)]
    pub rules: Vec<TaxRule>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TaxRule {
    pub name: String,
    pub rate: Value,
    pub applies_to: String,
    pub defined_by: String,
    pub regions: Vec<TaxRegion>,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TaxRegion {
    pub code: String,
    pub name: String,
}

pub async fn get_taxes(state: &AppState, order: &FullOrder) -> Vec<OrderTaxLine> {
    let mut tax_lines = Vec::new();

    let mut taxable_subtotal = 0;
    for item in &order.items {
        let taxable = item
            .get("variant")
            .and_then(|v| v.get("taxable"))
            .and_then(|t| t.as_bool())
            .unwrap_or(false);
        if taxable {
            let quantity = item.get("quantity").and_then(|q| q.as_i64()).unwrap_or(0) as i32;
            let unit_price = item.get("unit_price").and_then(|u| u.as_i64()).unwrap_or(0) as i32;
            taxable_subtotal += quantity * unit_price;
        }
    }

    let mut taxes_group = state.settings.get_group("taxes").await;

    if let Some(obj) = taxes_group.as_object_mut() {
        if let Some(rules_val) = obj.get_mut("rules") {
            if let Some(inner_obj) = rules_val.as_object() {
                let inner_enabled = inner_obj.get("taxes_enabled").cloned();
                let inner_rules = inner_obj.get("rules").and_then(|v| {
                    if v.is_array() {
                        Some(v.clone())
                    } else {
                        None
                    }
                });

                if let Some(rules_arr) = inner_rules {
                    *rules_val = rules_arr;
                    if let Some(enabled) = inner_enabled {
                        obj.insert("taxes_enabled".to_string(), enabled);
                    }
                }
            }
        }
    }

    if let Some(obj) = taxes_group.as_object() {
        if !obj.is_empty() {
            let mut tax_settings: TaxSettings = serde_json::from_value(taxes_group.clone())
                .unwrap_or_else(|_| {
                    TaxSettings {
                        taxes_enabled: false,
                        rules: vec![],
                    }
                });

            if !tax_settings.taxes_enabled {
                if let Some(val) = obj.get("taxes_enabled") {
                    if let Some(b) = val.as_bool() {
                        tax_settings.taxes_enabled = b;
                    }
                }
            }

            if tax_settings.taxes_enabled {
                for rule in tax_settings.rules {
                    if !rule.enabled {
                        continue;
                    }

                    let address_to_check = if rule.defined_by == "billing_address" {
                        if order.billing_address.is_some() {
                            order.billing_address.as_ref()
                        } else {
                            order.shipping_address.as_ref()
                        }
                    } else {
                        order.shipping_address.as_ref()
                    };

                    if let Some(addr) = address_to_check {
                        if let Some(_country) = &addr.country {
                            if !rule.regions.is_empty() {
                                let region_match = if let Some(state_code) = &addr.state {
                                    rule.regions
                                        .iter()
                                        .any(|r| &r.name == state_code || &r.code == state_code)
                                } else {
                                    false
                                };
                                if !region_match {
                                    continue;
                                }
                            }

                            let base_amount = if rule.applies_to == "sub_total_shipping" {
                                taxable_subtotal
                                    + order.shipping_methods.iter().map(|s| s.price).sum::<i32>()
                            } else {
                                taxable_subtotal
                            };

                            let rate_f64 = match &rule.rate {
                                Value::Number(n) => n.as_f64().unwrap_or(0.0),
                                Value::String(s) => s.parse::<f64>().unwrap_or(0.0),
                                _ => 0.0,
                            };

                            let tax_amount = (base_amount as f64 * rate_f64) as i32;

                            if tax_amount > 0 {
                                tax_lines.push(OrderTaxLine {
                                    id: generate_id(),
                                    title: rule.name,
                                    price: tax_amount,
                                    rate: rate_f64,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    tax_lines
}
