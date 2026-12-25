use anyhow::{Result, anyhow};
use crate::models::AppState;
use crate::services::fulfillment::{
    FulfillmentOrderRequest, FulfillmentLineItem, FulfillmentAddress, ShippingMethod
};

#[derive(sqlx::FromRow)]
struct OrderToFulfill {
    #[allow(dead_code)]
    pub id: String,
    pub email: String,
    pub shipping_first_name: Option<String>,
    pub shipping_last_name: Option<String>,
    pub shipping_address1: Option<String>,
    pub shipping_address2: Option<String>,
    pub shipping_city: Option<String>,
    pub shipping_region: Option<String>,
    pub shipping_country: Option<String>,
    pub shipping_zip: Option<String>,
    pub shipping_phone: Option<String>,
    pub pod_external_order_id: Option<String>,
}

pub async fn fulfill_order(state: &AppState, order_id: &str) -> Result<()> {
    let pool = &state.db;

    // 1. Fetch Order
    let order = sqlx::query_as::<_, OrderToFulfill>(
        r#"
        SELECT 
            o.id, c.email, a.first_name as shipping_first_name, a.last_name as shipping_last_name, 
            a.address1 as shipping_address1, a.address2 as shipping_address2, a.city as shipping_city, 
            a.state as shipping_region, a.country as shipping_country, a.zip as shipping_zip, a.phone as shipping_phone,
            o.pod_external_order_id
        FROM cartanza_orders o
        JOIN cartanza_customers c ON o.customers_id = c.id
        LEFT JOIN cartanza_order_addresses a ON o.id = a.orders_id AND a.type = 'shipping'
        WHERE o.id = ?
        "#,
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow!("Order not found: {}", order_id))?;

    if order.pod_external_order_id.is_some() {
        tracing::info!("Order {} already has POD fulfillment info, skipping", order_id);
        return Ok(());
    }

    // 2. Fetch Order Items that have POD info
    // We group them by pod_provider
    let items = sqlx::query!(
        r#"
        SELECT 
            oi.id, oi.quantity, 
            p.pod_provider, p.pod_external_product_id,
            v.pod_external_variant_id
        FROM cartanza_order_items oi
        JOIN cartanza_variants v ON oi.variants_id = v.id
        JOIN cartanza_products p ON v.products_id = p.id
        WHERE oi.orders_id = ? AND p.pod_provider IS NOT NULL
        "#,
        order_id
    )
    .fetch_all(pool)
    .await?;

    if items.is_empty() {
        tracing::info!("Order {} has no POD items to fulfill", order_id);
        return Ok(());
    }

    // Atomically claim POD submission to prevent duplicate orders under concurrent webhooks/clicks
    let claim = sqlx::query(
        "UPDATE cartanza_orders SET pod_status = 'submitting', updated_at = NOW() \
         WHERE id = ? AND pod_external_order_id IS NULL AND (pod_status IS NULL OR pod_status = '' OR pod_status = 'failed')"
    )
    .bind(order_id)
    .execute(pool)
    .await?;
    if claim.rows_affected() == 0 {
        tracing::info!("Order {} POD fulfillment already claimed or submitted, skipping", order_id);
        return Ok(());
    }

    // Group items by provider
    let mut provider_items: std::collections::HashMap<String, Vec<FulfillmentLineItem>> = std::collections::HashMap::new();

    for item in items {
        if let (Some(provider), Some(ext_p_id), Some(ext_v_id)) = (item.pod_provider, item.pod_external_product_id, item.pod_external_variant_id) {
            provider_items.entry(provider).or_default().push(FulfillmentLineItem {
                external_product_id: ext_p_id,
                external_variant_id: ext_v_id,
                quantity: item.quantity as i32,
            });
        }
    }

    // Normalize country and region to 2-character codes if necessary
    let country_raw = order.shipping_country.unwrap_or_default();
    let country_code = if country_raw.len() > 2 || country_raw.is_empty() {
        sqlx::query_scalar!(
            "SELECT code FROM cartanza_countries WHERE name = ? OR code = ? LIMIT 1",
            country_raw, country_raw
        )
        .fetch_optional(pool)
        .await?
        .unwrap_or(country_raw)
    } else {
        country_raw
    };

    let region_raw = order.shipping_region.unwrap_or_default();
    let region_code = if region_raw.len() > 2 || region_raw.is_empty() {
        sqlx::query_scalar!(
            "SELECT r.code FROM cartanza_regions r 
             JOIN cartanza_countries c ON r.countries_id = c.id 
             WHERE (r.name = ? OR r.code = ?) AND (c.code = ? OR c.name = ?)
             LIMIT 1",
            region_raw, region_raw, country_code, country_code
        )
        .fetch_optional(pool)
        .await?
        .unwrap_or(region_raw)
    } else {
        region_raw
    };

    let address = FulfillmentAddress {
        first_name: order.shipping_first_name.unwrap_or_default(),
        last_name: order.shipping_last_name.unwrap_or_default(),
        email: order.email,
        phone: order.shipping_phone,
        address1: order.shipping_address1.unwrap_or_default(),
        address2: order.shipping_address2,
        city: order.shipping_city.unwrap_or_default(),
        region: region_code,
        country: country_code,
        zip: order.shipping_zip.unwrap_or_default(),
    };

    // 3. Submit to each provider
    for (provider_name, line_items) in provider_items {
        let provider = match state.fulfillment.get(&provider_name) {
            Some(p) => p,
            None => {
                tracing::error!("Provider {} not found for order {}", provider_name, order_id);
                continue;
            }
        };

        let request = FulfillmentOrderRequest {
            external_id: order_id.to_string(),
            line_items,
            shipping_address: address.clone(),
            shipping_method: ShippingMethod::Standard, // TODO: Map from order shipping option
        };

        match provider.submit_order(&request).await {
            Ok(result) => {
                tracing::info!("Successfully submitted order {} to {}: provider_id={}", order_id, provider_name, result.provider_order_id);
                
                // Update order with provider info
                sqlx::query!(
                    "UPDATE cartanza_orders SET pod_provider = ?, pod_external_order_id = ?, pod_status = ?, pod_sent_at = NOW() WHERE id = ?",
                    provider_name, result.provider_order_id, result.status, order_id
                )
                .execute(pool)
                .await?;

                // If auto-fulfill is enabled, send to production
                let auto_fulfill = std::env::var("PRINTIFY_AUTO_FULFILL").map(|v| v == "true").unwrap_or(false);
                if auto_fulfill && provider_name == "printify" {
                    if let Err(e) = provider.send_to_production(&result.provider_order_id).await {
                        tracing::error!("Failed to send Printify order {} to production: {:?}", result.provider_order_id, e);
                    } else {
                        sqlx::query!(
                            "UPDATE cartanza_orders SET pod_status = 'production' WHERE id = ?",
                            order_id
                        )
                        .execute(pool)
                        .await?;
                    }
                }
            }
            Err(e) => {
                tracing::error!("Failed to submit order {} to {}: {:?}", order_id, provider_name, e);
                // TODO: Store error in order notes or status
            }
        }
    }

    Ok(())
}
