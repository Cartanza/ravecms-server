//! Checkout order service.
//!
//! Handles order-related database operations for the checkout flow.

use crate::models::*;
use serde_json::{json, Value};


pub async fn get_order(state: &AppState, token: &str) -> Option<FullOrder> {
    let order = match sqlx::query_as::<_, CartanzaOrder>(
        "SELECT id, customers_id, currencies_id, cancelled, requires_shipping, financial_status, fulfillment_status, total_price, tax_price, subtotal_price, shipping_price, total_refunded_amount, total_weight, order_discount, total_discount, original_total_price, shipping_methods, charges, note, stripe_client_secret, token, stripe_payment_intent, cancel_reason, cancelled_at, created_at, updated_at, rsvp_status, pod_provider, pod_external_order_id, pod_status FROM cartanza_orders WHERE token = ?"
    )
    .bind(token)
    .fetch_optional(&state.db)
    .await {
        Ok(Some(o)) => o,
        Ok(None) => {
            return None;
        },
        Err(_) => {
            return None;
        }
    };

    // Execute all 5 independent order-relation queries concurrently
    let items_fut = sqlx::query!(
        "SELECT id, variants_id, products_id, quantity, unit_price, final_price, original_price, product, variant FROM cartanza_order_items WHERE orders_id = ?",
        order.id
    )
    .fetch_all(&state.db);

    let addresses_fut = sqlx::query_as::<_, CartanzaOrderAddress>(
        "SELECT * FROM cartanza_order_addresses WHERE orders_id = ?",
    )
    .bind(&order.id)
    .fetch_all(&state.db);

    let currency_fut = sqlx::query_as::<_, CartanzaCurrency>(
        "SELECT * FROM cartanza_currencies WHERE id = ?",
    )
    .bind(&order.currencies_id)
    .fetch_optional(&state.db);

    let discounts_fut = sqlx::query_as::<_, OrderDiscount>(
        "SELECT id, orders_id, variants_id, target_selection, type, target_type, value_type, title, value, total_allocated_amount, combinable, created_at FROM cartanza_order_discount_applications WHERE orders_id = ?"
    )
    .bind(&order.id)
    .fetch_all(&state.db);

    let taxes_fut = sqlx::query_as::<_, OrderTaxLine>(
        "SELECT id, title, CAST(rate AS DOUBLE) as rate, price FROM cartanza_order_tax_lines WHERE orders_id = ?"
    )
    .bind(&order.id)
    .fetch_all(&state.db);

    let (items_res, addresses_res, currency_res, discounts_res, tax_lines_result) =
        tokio::join!(items_fut, addresses_fut, currency_fut, discounts_fut, taxes_fut);

    let items_raw = items_res.ok()?;

    let items: Vec<Value> = items_raw.into_iter().map(|i| {
        let quantity = i.quantity;
        let unit_price = i.unit_price.unwrap_or(0);
        json!({
            "id": i.id,
            "variants_id": i.variants_id,
            "products_id": i.products_id,
            "quantity": quantity,
            "unit_price": unit_price,
            "total_price": quantity * unit_price,
            "final_price": i.final_price,
            "original_price": i.original_price,
            "product": i.product.map(|v| v.as_str().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).unwrap_or(v)).unwrap_or(json!({})),
            "variant": i.variant.map(|v| v.as_str().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()).unwrap_or(v)).unwrap_or(json!({})),
        })
    }).collect();

    let addresses_raw = addresses_res.ok().unwrap_or_default();

    let mut shipping_address = None;
    let mut billing_address = None;

    for a in addresses_raw {
        let addr = CartanzaAddressWithBool {
            id: a.id,
            first_name: a.first_name,
            last_name: a.last_name,
            company: a.company,
            address1: a.address1,
            address2: a.address2,
            city: a.city,
            state: a.state,
            zip: a.zip,
            country: a.country,
            phone: a.phone,
            default: false,
        };
        if a.r#type == "shipping" {
            shipping_address = Some(addr);
        } else if a.r#type == "billing" {
            billing_address = Some(addr);
        }
    }
    let currency = currency_res
        .ok()
        .flatten()
        .map(|c| json!({"iso_code": c.iso_code, "symbol": c.symbol, "name": c.name}))
        .unwrap_or(json!({"iso_code": "USD", "symbol": "$", "name": "US Dollar"}));

    let shipping_methods: Vec<OrderShippingMethod> = order
        .shipping_methods
        .as_ref()
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    let discount_applications = discounts_res.ok().unwrap_or_default();

    let tax_lines = match tax_lines_result {
        Ok(lines) => lines,
        Err(_) => Vec::new()
    };

    Some(FullOrder {
        id: order.id,
        created_at: order.created_at,
        currency,
        total_price: order.total_price.unwrap_or(0),
        subtotal_price: order.subtotal_price.unwrap_or(0),
        shipping_price: order.shipping_price.unwrap_or(0),
        financial_status: order.financial_status.unwrap_or_else(|| "created".into()),
        fulfillment_status: order
            .fulfillment_status
            .unwrap_or_else(|| "unfulfilled".into()),
        requires_shipping: order.requires_shipping != 0,
        cancelled: order.cancelled != 0,
        cancelled_at: order.cancelled_at,
        cancel_reason: order.cancel_reason,
        items,
        tax_lines,
        shipping_methods,
        discount_applications,
        billing_address,
        shipping_address,
        stripe_client_secret: order.stripe_client_secret,
        stripe_payment_intent: order.stripe_payment_intent,
        total_weight: order.total_weight.unwrap_or(0),
        total_discount: order.total_discount.unwrap_or(0),
        pod_provider: order.pod_provider,
        pod_external_order_id: order.pod_external_order_id,
        pod_status: order.pod_status,
    })
}

pub async fn get_country(state: &AppState, code: &str) -> Value {
    let country =
        sqlx::query_as::<_, CartanzaCountry>("SELECT * FROM cartanza_countries WHERE code = ?")
            .bind(code)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();

    if let Some(c) = country {
        let regions =
            sqlx::query_as::<_, Region>("SELECT id, name, code FROM cartanza_regions WHERE countries_id = ?")
                .bind(&c.id)
                .fetch_all(&state.db)
                .await
                .unwrap_or_default();

        json!({
            "code": c.code,
            "name": c.name,
            "regions": regions.into_iter().map(|r| json!({"code": r.code, "name": r.name})).collect::<Vec<_>>()
        })
    } else {
        if code == "US" {
            json!({
                "code": "US",
                "name": "United States",
                "regions": [
                    {"code": "AL", "name": "Alabama"},
                    {"code": "NY", "name": "New York"}
                ]
            })
        } else if code == "CA" {
            json!({
                "code": "CA",
                "name": "Canada",
                "regions": [
                    {"code": "ON", "name": "Ontario"},
                    {"code": "QC", "name": "Quebec"}
                ]
            })
        } else {
            json!(null)
        }
    }
}
