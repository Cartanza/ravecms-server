//! Checkout discount service.
//!
//! Handles discount code validation and application.

use crate::models::*;
use crate::services::checkout_order_service::get_order;

fn generate_id() -> String {
    uuid::Uuid::new_v4().to_string().replace("-", "")
}

pub async fn get_discount(state: &AppState, code: &str) -> Option<CartanzaDiscount> {
    sqlx::query_as::<_, CartanzaDiscount>("SELECT id, code, type, amount, starts_at, ends_at, limit_value, uses, min_type, min_value, applies_to FROM cartanza_discounts WHERE code = ?")
        .bind(code)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
}

pub async fn validate_and_apply_discount(
    state: &AppState,
    cart_guid: &str,
    code: &str,
) -> Result<(), String> {
    let code = code.trim();
    if let Some(discount) = get_discount(state, code).await {
        let now = chrono::Utc::now().naive_utc();

        if now < discount.starts_at {
            return Err("Discount not active yet".into());
        }

        if let Some(end) = discount.ends_at {
            if now > end {
                return Err("Discount expired".into());
            }
        }
        if let Some(limit) = discount.limit_value {
            if limit > 0 && discount.uses >= limit {
                return Err("Usage limit reached".into());
            }
        }

        if let Some(order) = get_order(state, cart_guid).await {
            if let Some(min_type) = &discount.min_type {
                let min_val = discount.min_value.unwrap_or(0);
                if min_type == "minimum_price" {
                    if order.subtotal_price < min_val {
                        return Err(format!("Minimum order amount of {} required", min_val));
                    }
                } else if min_type == "minimum_quantity" {
                    let total_qty: i32 = order
                        .items
                        .iter()
                        .map(|i| i.get("quantity").and_then(|q| q.as_i64()).unwrap_or(0) as i32)
                        .sum();
                    if total_qty < min_val {
                        return Err(format!("Minimum quantity of {} items required", min_val));
                    }
                }
            }

            let discount_amount = if discount.r#type == "PercentageDiscount" {
                (order.subtotal_price as f64 * (discount.amount as f64 / 100.0)) as i32
            } else {
                discount.amount
            };

            let discount_amount = discount_amount.min(order.subtotal_price);

            if let Err(e) = sqlx::query!(
                "DELETE FROM cartanza_order_discount_applications WHERE orders_id = ?",
                order.id
            )
            .execute(&state.db)
            .await
            {
                eprintln!("Error clearing old discounts: {}", e);
            }

            let da_id = generate_id();
            let _ = sqlx::query!(
                 "INSERT INTO cartanza_order_discount_applications (id, orders_id, target_selection, type, value_type, title, value, total_allocated_amount, combinable, created_at) VALUES (?, ?, 'all', 'discount_code', ?, ?, ?, ?, 0, NOW())",
                 da_id, order.id, if discount.r#type == "PercentageDiscount" { "percentage" } else { "fixed_amount" }, discount.code, discount.amount, discount_amount
              ).execute(&state.db).await;

            let shipping_price = order.shipping_methods.first().map(|s| s.price).unwrap_or(0);
            let tax_price: i32 = order.tax_lines.iter().map(|t| t.price).sum();
            let new_total = order.subtotal_price + shipping_price + tax_price - discount_amount;

            let _ = sqlx::query!("UPDATE cartanza_orders SET total_discount = ?, order_discount = ?, total_price = ? WHERE id = ?", 
                 discount_amount, discount_amount, new_total, order.id)
                 .execute(&state.db).await;

            Ok(())
        } else {
            Err("Order not found".into())
        }
    } else {
        Err("Invalid discount code".into())
    }
}
