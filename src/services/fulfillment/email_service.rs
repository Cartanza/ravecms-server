use crate::models::{AppState, CartanzaOrderAddress};
use serde_json::{json, Value};
use anyhow::{Result, anyhow};

pub async fn send_order_shipped_email(
    state: &AppState,
    order_id_or_external: &str,
    tracking_number: &str,
    tracking_carrier: &str,
) -> Result<()> {
    // 1. Get order data
    let order_data = get_order_email_data(state, order_id_or_external).await?
        .ok_or_else(|| anyhow!("Order not found for email: {}", order_id_or_external))?;
    
    let customer_email = order_data.customer.as_ref()
        .and_then(|c| c.email.clone())
        .ok_or_else(|| anyhow!("Customer email not found for order: {}", order_data.id))?;
    
    // 2. Build email context
    let mut email_data = get_email_site_data(state).await;
    let order_json = build_order_json(&order_data);
    
    if let Some(obj) = email_data.as_object_mut() {
        obj.insert("order".to_string(), order_json);
        obj.insert("tracking_number".to_string(), json!(tracking_number));
        obj.insert("tracking_carrier".to_string(), json!(tracking_carrier));
        obj.insert("now_formatted".to_string(), json!(chrono::Utc::now().format("%B %d, %Y").to_string()));
        
        // Build tracking URL based on carrier if possible
        let tracking_url = match tracking_carrier.to_lowercase().as_str() {
            "usps" => format!("https://tools.usps.com/go/TrackConfirmAction?tLabels={}", tracking_number),
            "fedex" => format!("https://www.fedex.com/fedextrack/?trknbr={}", tracking_number),
            "ups" => format!("https://www.ups.com/track?loc=en_US&tracknum={}", tracking_number),
            "dhl" => format!("https://www.dhl.com/en/express/tracking.html?AWB={}", tracking_number),
            _ => "".to_string(),
        };
        if !tracking_url.is_empty() {
            obj.insert("tracking_url".to_string(), json!(tracking_url));
        }
    }

    // 3. Render and send
    let hbs = state.hbs.read().await;
    let html = hbs.render("emails/order_shipped", &email_data)
        .map_err(|e| anyhow!("Failed to render order_shipped template: {:?}", e))?;
    
    let subject = format!("Good news! Your order #{} has shipped", order_data.id);
    state.mailer.send_email(&customer_email, &subject, &html).await
        .map_err(|e| anyhow!("Failed to send email: {:?}", e))?;

    Ok(())
}

async fn get_order_email_data(state: &AppState, id_or_external: &str) -> Result<Option<OrderEmailData>> {
    let order = sqlx::query_as::<_, crate::models::CartanzaOrder>(
        "SELECT * FROM cartanza_orders WHERE id = ? OR pod_external_order_id = ?"
    )
    .bind(id_or_external)
    .bind(id_or_external)
    .fetch_optional(&state.db)
    .await?;

    let order = match order {
        Some(o) => o,
        None => return Ok(None),
    };

    let order_id = &order.id;

    let customer = sqlx::query_as::<_, CustomerEmailData>(
        "SELECT id as _id, name, email FROM cartanza_customers WHERE id = ?"
    )
    .bind(&order.customers_id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let customer_first_name = customer.as_ref().and_then(|c| c.name.clone()).unwrap_or_default();
    let customer_last_name = "".to_string(); // We don't split names here for simplicity now

    let format_price = |cents: Option<i32>| -> String {
        let cents = cents.unwrap_or(0);
        format!("${:.2}", cents as f64 / 100.0)
    };

    let items_raw = sqlx::query!(
        "SELECT * FROM cartanza_order_items WHERE orders_id = ?",
        order_id
    )
    .fetch_all(&state.db)
    .await?;

    let mut items = Vec::new();
    for item in items_raw {
        let final_price = item.final_price.unwrap_or(0);
        let original_price = item.original_price.unwrap_or(final_price);
        
        items.push(ItemEmailData {
            title: item.product.and_then(|p| p.get("title").and_then(|t| t.as_str()).map(|s| s.to_string())).unwrap_or_else(|| "Product".to_string()),
            quantity: item.quantity,
            unit_price: (item.unit_price.unwrap_or(0) as f64) / 100.0,
            final_price: (final_price as f64) / 100.0,
            original_price: (original_price as f64) / 100.0,
            total_price: (final_price as f64 * item.quantity as f64) / 100.0,
            final_price_formatted: format_price(Some(final_price)),
            original_price_formatted: format_price(Some(original_price)),
            has_discount: original_price > final_price,
            image_src: item.variant.and_then(|v| v.get("image_src").and_then(|i| i.as_str()).map(|s| s.to_string())),
            digital: item.digital != 0,
            download_url: if item.digital != 0 {
                let site_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
                let order_token = order.token.clone();
                Some(format!("{}/checkout/download/{}/{}", site_url, order_token, item.id))
            } else {
                None
            },
        });
    }

    let tax_rows = sqlx::query!(
        "SELECT title, price FROM cartanza_order_tax_lines WHERE orders_id = ?",
        order_id
    )
    .fetch_all(&state.db)
    .await?;

    let tax_lines: Vec<TaxLineEmailData> = tax_rows.into_iter().map(|tax| TaxLineEmailData {
        title: tax.title,
        price_formatted: format_price(Some(tax.price)),
    }).collect();

    let discount_rows = sqlx::query!(
        "SELECT title, total_allocated_amount FROM cartanza_order_discount_applications WHERE orders_id = ?",
        order_id
    )
    .fetch_all(&state.db)
    .await?;

    let discount_applications: Vec<DiscountEmailData> = discount_rows.into_iter().map(|discount| DiscountEmailData {
        title: discount.title,
        amount_formatted: format_price(Some(discount.total_allocated_amount)),
    }).collect();

    let addresses: Vec<CartanzaOrderAddress> = sqlx::query_as::<_, CartanzaOrderAddress>(
        "SELECT * FROM cartanza_order_addresses WHERE orders_id = ?"
    )
    .bind(order_id)
    .fetch_all(&state.db)
    .await
    .ok()
    .unwrap_or_default();

    let mut shipping_address = None;
    let mut billing_address = None;
    
    for addr in addresses {
        if addr.r#type == "shipping" {
            shipping_address = Some(addr);
        } else if addr.r#type == "billing" {
            billing_address = Some(addr);
        }
    }

    Ok(Some(OrderEmailData {
        id: order.id,
        created_at: order.created_at.format("%Y-%m-%d").to_string(),
        created_at_formatted: order.created_at.format("%B %d, %Y").to_string(),
        total_price: (order.total_price.unwrap_or(0) as f64) / 100.0,
        subtotal_price: (order.subtotal_price.unwrap_or(0) as f64) / 100.0,
        shipping_price: (order.shipping_price.unwrap_or(0) as f64) / 100.0,
        tax_price: (order.tax_price.unwrap_or(0) as f64) / 100.0,
        refund_amount: (order.total_refunded_amount.unwrap_or(0) as f64) / 100.0,
        total_price_formatted: format_price(order.total_price),
        subtotal_price_formatted: format_price(order.subtotal_price),
        shipping_price_formatted: format_price(order.shipping_price),
        tax_price_formatted: format_price(order.tax_price),
        refund_amount_formatted: format_price(order.total_refunded_amount),
        total_discount_formatted: format_price(order.total_discount),
        customer_first_name,
        customer_last_name,
        financial_status: order.financial_status,
        fulfillment_status: order.fulfillment_status,
        requires_shipping: order.requires_shipping != 0,
        shipping_methods: order.shipping_methods,
        customer,
        items,
        tax_lines,
        discount_applications,
        shipping_address,
        billing_address,
    }))
}

fn build_order_json(order: &OrderEmailData) -> Value {
    json!({
        "id": order.id,
        "created_at": order.created_at,
        "created_at_formatted": order.created_at_formatted,
        "total_price": order.total_price,
        "subtotal_price": order.subtotal_price,
        "shipping_price": order.shipping_price,
        "tax_price": order.tax_price,
        "refund_amount": order.refund_amount,
        "total_price_formatted": order.total_price_formatted,
        "subtotal_price_formatted": order.subtotal_price_formatted,
        "shipping_price_formatted": order.shipping_price_formatted,
        "tax_price_formatted": order.tax_price_formatted,
        "refund_amount_formatted": order.refund_amount_formatted,
        "total_discount_formatted": order.total_discount_formatted,
        "customer_first_name": order.customer_first_name,
        "customer_last_name": order.customer_last_name,
        "financial_status": order.financial_status,
        "fulfillment_status": order.fulfillment_status,
        "requires_shipping": order.requires_shipping,
        "shipping_methods": order.shipping_methods,
        "tax_lines": order.tax_lines,
        "discount_applications": order.discount_applications,
        "items": order.items.iter().map(|item| json!({
            "title": item.title,
            "quantity": item.quantity,
            "unit_price": item.unit_price,
            "final_price": item.final_price,
            "original_price": item.original_price,
            "total_price": item.total_price,
            "final_price_formatted": item.final_price_formatted,
            "original_price_formatted": item.original_price_formatted,
            "has_discount": item.has_discount,
            "image_src": item.image_src,
            "digital": item.digital,
            "download_url": item.download_url,
        })).collect::<Vec<_>>(),
        "shipping_address": order.shipping_address.as_ref().map(|addr| json!({
            "first_name": addr.first_name,
            "last_name": addr.last_name,
            "address1": addr.address1,
            "address2": addr.address2,
            "city": addr.city,
            "state": addr.state,
            "country": addr.country,
            "zip": addr.zip,
        })),
        "billing_address": order.billing_address.as_ref().map(|addr| json!({
            "first_name": addr.first_name,
            "last_name": addr.last_name,
            "address1": addr.address1,
            "address2": addr.address2,
            "city": addr.city,
            "state": addr.state,
            "country": addr.country,
            "zip": addr.zip,
        })),
    })
}

async fn get_email_site_data(state: &AppState) -> serde_json::Value {
    let site_title = state.settings.get_string("title").await.ok().flatten().unwrap_or_else(|| "Cartanza".to_string());
    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
    let site_logo = state.settings.get_string("logo").await.ok().flatten();
    let accent_color = state.settings.get_string("accent_color").await.ok().flatten().unwrap_or_else(|| "#15171A".to_string());
    let support_address = state.settings.get_string("members_support_address").await.ok().flatten().unwrap_or_else(|| "".to_string());

    json!({
        "siteTitle": site_title,
        "siteUrl": ghost_url,
        "siteLogo": site_logo,
        "accentColor": accent_color,
        "supportAddress": support_address,
    })
}

#[derive(Debug, Clone)]
struct OrderEmailData {
    id: String,
    created_at: String,
    created_at_formatted: String,
    total_price: f64,
    subtotal_price: f64,
    shipping_price: f64,
    tax_price: f64,
    refund_amount: f64,
    total_price_formatted: String,
    subtotal_price_formatted: String,
    shipping_price_formatted: String,
    tax_price_formatted: String,
    refund_amount_formatted: String,
    total_discount_formatted: String,
    customer_first_name: String,
    customer_last_name: String,
    financial_status: Option<String>,
    fulfillment_status: Option<String>,
    requires_shipping: bool,
    shipping_methods: Option<serde_json::Value>,
    customer: Option<CustomerEmailData>,
    items: Vec<ItemEmailData>,
    tax_lines: Vec<TaxLineEmailData>,
    discount_applications: Vec<DiscountEmailData>,
    shipping_address: Option<CartanzaOrderAddress>,
    billing_address: Option<CartanzaOrderAddress>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct CustomerEmailData {
    _id: String,
    name: Option<String>,
    email: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
struct ItemEmailData {
    title: String,
    quantity: i32,
    unit_price: f64,
    final_price: f64,
    original_price: f64,
    total_price: f64,
    final_price_formatted: String,
    original_price_formatted: String,
    has_discount: bool,
    image_src: Option<String>,
    digital: bool,
    download_url: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
struct TaxLineEmailData {
    title: String,
    #[sqlx(rename = "price_formatted")]
    price_formatted: String,
}

#[derive(Debug, Clone, serde::Serialize)]
struct DiscountEmailData {
    title: String,
    amount_formatted: String,
}
