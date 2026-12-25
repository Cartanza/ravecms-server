//! Checkout handlers.
//!
//! Request handlers for checkout flow.

use crate::models::*;
use crate::render_template;
use crate::routes::cart::get_full_cart;
use crate::routes::frontend::checkout::validation::validate_address;
use crate::routes::member::CurrentMember;
use crate::services::checkout_discount_service::validate_and_apply_discount;
use crate::services::checkout_order_service::{get_country, get_order};
use crate::services::checkout_shipping_service::get_shipping_rates;
use crate::services::checkout_stripe_service::{get_or_create_payment_intent, is_stripe_enabled};
use crate::services::checkout_tax_service::get_taxes;
use axum::{
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
    Extension,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize, Debug)]
pub struct CheckoutQuery {
    pub step: Option<String>,
    pub error: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct CheckoutRequest {
    pub step: Option<String>,
    pub checkout: CheckoutData,
}

#[derive(Deserialize, Debug, Serialize)]
pub struct CheckoutData {
    pub email: Option<String>,
    pub accepts_marketing: Option<String>,
    pub shipping_address: Option<CartanzaAddress>,
    pub discount_code: Option<String>,
    pub shipping_rate: Option<String>,
    pub previous_step: Option<String>,
}

pub async fn handle_checkout_view(
    state: &Arc<AppState>,
    cart_guid: &str,
    query: CheckoutQuery,
    preview: Option<Extension<PreviewData>>,
    member: Option<Extension<CurrentMember>>,
    affiliate: Option<Extension<crate::routes::frontend::affiliate_tracking::AffiliateContext>>,
) -> Response {
    let step = query.step.unwrap_or_else(|| "contact_information".into());

    if cart_guid.is_empty() {
        return Redirect::temporary("/cart").into_response();
    }

    if !crate::validation::validate_uuid(cart_guid) {
        return Redirect::temporary("/cart").into_response();
    }

    let checkout_enabled = is_stripe_enabled(state).await;

    let customer_accounts_enabled = state
        .settings
        .get_bool("commerce_customer_accounts_enabled")
        .await
        .unwrap_or(false);
    let member_logged_in = member.is_some();

    if customer_accounts_enabled && !member_logged_in {
        return Redirect::temporary("/#/portal/signin").into_response();
    }

    let us_country = get_country(state, "US").await;
    let ca_country = get_country(state, "CA").await;

    let mut view_name = match step.as_str() {
        "shipping_method" => "cartanza-checkout-shipping",
        "payment_method" => "cartanza-checkout-payment",
        _ => "cartanza-checkout-address",
    };

    let full_cart = get_full_cart(state, cart_guid).await;
    if full_cart.is_none() {
        return Redirect::temporary("/cart").into_response();
    }
    let c = full_cart.unwrap();

    let mut order_data = if c.is_order {
        get_order(state, cart_guid).await
    } else {
        if step != "contact_information" {
            return Redirect::temporary(&format!("/checkout/{}", cart_guid)).into_response();
        }

        let currency = sqlx::query!(
            "SELECT iso_code, symbol, name FROM cartanza_currencies WHERE id = ?",
            c.currencies_id
        )
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .map(|cur| json!({"iso_code": cur.iso_code, "symbol": cur.symbol, "name": cur.name}))
        .unwrap_or(json!({"iso_code": "USD", "symbol": "$", "name": "US Dollar"}));

        Some(FullOrder {
            id: c.id.clone(),
            created_at: chrono::Utc::now().naive_utc(),
            currency,
            total_price: c.total_price,
            subtotal_price: c.total_price,
            shipping_price: 0,
            financial_status: "created".into(),
            fulfillment_status: "unfulfilled".into(),
            requires_shipping: true,
            cancelled: false,
            cancelled_at: None,
            cancel_reason: None,
            items: c.items.clone(),
            tax_lines: Vec::new(),
            shipping_methods: Vec::new(),
            discount_applications: Vec::new(),
            billing_address: None,
            shipping_address: None,
            stripe_client_secret: None,
            stripe_payment_intent: None,
            total_weight: 0,
            total_discount: 0,
            pod_provider: None,
            pod_external_order_id: None,
            pod_status: None,
        })
    };

    let mut available_shipping_rates = Vec::new();

    if step == "shipping_method" {
        view_name = "cartanza-checkout-shipping";
        if order_data.is_none() {
            return Redirect::temporary(&format!("/checkout/{}", cart_guid)).into_response();
        }

        if let Some(order) = &order_data {
            available_shipping_rates = get_shipping_rates(state, order).await;
        }
    } else if step == "payment_method" {
        view_name = "cartanza-checkout-payment";
        if order_data.is_none() {
            return Redirect::temporary(&format!("/checkout/{}", cart_guid)).into_response();
        }

        if checkout_enabled {
            if let Some(order) = &mut order_data {
                if order.subtotal_price > 0 || order.total_price > 0 {
                    let affiliate_code = affiliate.as_ref().map(|a| a.0.code.clone());
                    get_or_create_payment_intent(state, order, affiliate_code).await;
                }
            }
        }
    }

    let mut form_email = String::new();
    let mut form_shipping_address = json!({});
    let form_accepts_marketing = false;

    if let Some(m) = &member {
        form_email = m.0 .0.email.clone();
    }

    if let Some(o) = &order_data {
        if let Some(addr) = &o.shipping_address {
            form_shipping_address = json!({
                "first_name": addr.first_name,
                "last_name": addr.last_name,
                "company": addr.company,
                "address1": addr.address1,
                "address2": addr.address2,
                "city": addr.city,
                "state": addr.state,
                "zip": addr.zip,
                "country": addr.country,
                "phone": addr.phone,
                "default": addr.default
            });
        }
    }

    let previous_link = match step.as_str() {
        "shipping_method" => format!("/checkout/{}?step=contact_information", cart_guid),
        "payment_method" => format!("/checkout/{}?step=shipping_method", cart_guid),
        _ => format!("/checkout/{}", cart_guid),
    };

    let checkout_form = json!({
        "checkout_enabled": checkout_enabled,
        "initialized": true,
        "action": format!("/checkout/{}", cart_guid),
        "email": form_email,
        "accepts_marketing": if form_accepts_marketing { "checked" } else { "" },
        "shipping_address": form_shipping_address,
        "information_link": format!("/checkout/{}", cart_guid),
        "shipping_link": if order_data.is_some() { format!("/checkout/{}?step=shipping_method", cart_guid) } else { "#".to_string() },
        "payment_link": if order_data.is_some() { format!("/checkout/{}?step=payment_method", cart_guid) } else { "#".to_string() },
        "previous_link": previous_link,
        "clear_link": format!("/checkout/clear/{}", cart_guid),
        "discount_code": order_data.as_ref().and_then(|o| o.discount_applications.first().map(|d| d.title.clone())).unwrap_or_default()
    });

    let errors: Vec<serde_json::Value> = if let Some(err_str) = query.error {
        if let Ok(parsed) = serde_json::from_str::<Vec<serde_json::Value>>(&err_str) {
            parsed
        } else {
            vec![json!({"message": err_str})]
        }
    } else {
        Vec::new()
    };

    let data = json!({
        "form": checkout_form,
        "order": order_data,
        "US": us_country,
        "CA": ca_country,
        "step": step,
        "available_shipping_rates": available_shipping_rates,
        "errors": errors
    });

    let rendered = render_template(state, view_name, data, None, member.map(|m| m.0 .0), preview.map(|p| p.0),
    )
    .await;
    Html(rendered).into_response()
}

pub async fn handle_checkout_post(
    state: &Arc<AppState>,
    cart_guid: &str,
    member: Option<Extension<CurrentMember>>,
    payload: CheckoutRequest,
) -> Response {
    let step = payload.step.unwrap_or_else(|| "contact_information".into());

    if step == "shipping_method" {
        let member_logged_in = member.is_some();
        let email = if let Some(m) = &member {
            m.0 .0.email.clone()
        } else {
            payload.checkout.email.clone().unwrap_or_default()
        };

        let mut errors = Vec::new();

        if let Some(addr) = &payload.checkout.shipping_address {
            errors.extend(validate_address(addr));
        } else {
            errors.push(json!({"name": "address", "message": "Shipping address is required."}));
        }

        if email.is_empty() {
            errors.push(json!({"name": "email", "message": "Email is required."}));
        }

        if !errors.is_empty() {
            let err_str = serde_json::to_string(&errors).unwrap_or_default();
            let encoded = urlencoding::encode(&err_str);
            return Redirect::to(&format!(
                "/checkout/{}?step=contact_information&error={}",
                cart_guid, encoded
            ))
            .into_response();
        }

        // Customer resolution (outside transaction — read/upsert of the customer record)
        let mut customer_id = "unset".to_string();
        if !member_logged_in {
            let existing_customer = sqlx::query_as::<_, CartanzaCustomer>(
                "SELECT * FROM cartanza_customers WHERE email = ?",
            )
            .bind(&email)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();

            if let Some(mut cust) = existing_customer {
                if let Some(status) = &cust.status {
                    if status != "guest" {
                        return Redirect::to(&format!(
                            "/checkout/{}?step=contact_information&account_exists=true",
                            cart_guid
                        ))
                        .into_response();
                    }
                }
                customer_id = cust.id.clone();
                if let Some(addr) = &payload.checkout.shipping_address {
                    cust.first_name = addr.first_name.clone();
                    cust.last_name = addr.last_name.clone();
                }
                cust.accepts_marketing =
                    if payload.checkout.accepts_marketing.as_deref() == Some("on") {
                        1
                    } else {
                        0
                    };
                cust.updated_at = chrono::Utc::now().naive_utc();

                let _ = sqlx::query!(
                     "UPDATE cartanza_customers SET first_name = ?, last_name = ?, accepts_marketing = ?, updated_at = ? WHERE id = ?",
                     cust.first_name, cust.last_name, cust.accepts_marketing, cust.updated_at, cust.id
                 ).execute(&state.db).await;
            } else {
                customer_id = crate::routes::cart::generate_id();
                let now = chrono::Utc::now().naive_utc();
                let first_name = payload
                    .checkout
                    .shipping_address
                    .as_ref()
                    .and_then(|a| a.first_name.clone());
                let last_name = payload
                    .checkout
                    .shipping_address
                    .as_ref()
                    .and_then(|a| a.last_name.clone());
                let accepts_marketing =
                    if payload.checkout.accepts_marketing.as_deref() == Some("on") {
                        1
                    } else {
                        0
                    };

                let _ = sqlx::query!(
                     "INSERT INTO cartanza_customers (id, email, status, accepts_marketing, tax_exempt, first_name, last_name, created_at, updated_at) VALUES (?, ?, 'guest', ?, 0, ?, ?, ?, ?)",
                     customer_id, email, accepts_marketing, first_name, last_name, now, now
                 ).execute(&state.db).await;
            }
        } else {
            if let Some(m) = &member {
                let cust = sqlx::query_as::<_, CartanzaCustomer>(
                    "SELECT * FROM cartanza_customers WHERE email = ?",
                )
                .bind(&m.0 .0.email)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten();
                if let Some(c) = cust {
                    customer_id = c.id;
                }
            }
        }

        let full_cart = get_full_cart(state, cart_guid).await;
        if let Some(c) = full_cart {
            // --- Transaction: order creation + items + address ---
            let tx_result: Result<String, Box<dyn std::error::Error + Send + Sync>> = async {
                let mut tx = state.db.begin().await?;

                let order_id = if !c.is_order {
                    let new_id = crate::routes::cart::generate_id();
                    let now = chrono::Utc::now().naive_utc();

                    tracing::info!(cart_guid, order_id = %new_id, customer_id = %customer_id, "Creating order from cart");

                    sqlx::query(
                        "INSERT INTO cartanza_orders (id, token, customers_id, currencies_id, created_at, updated_at, cancelled, requires_shipping, financial_status) VALUES (?, ?, ?, ?, ?, ?, 0, 1, 'created')"
                    )
                    .bind(&new_id)
                    .bind(cart_guid)
                    .bind(&customer_id)
                    .bind(&c.currencies_id)
                    .bind(now)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    let items_count = c.items.len();
                    for item in c.items {
                        let item_id = crate::routes::cart::generate_id();
                        let variants_id = item.get("variants_id").and_then(|v| v.as_str());
                        let products_id = item
                            .get("products_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let quantity =
                            item.get("quantity").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
                        let unit_price =
                            item.get("unit_price").and_then(|v| v.as_i64()).unwrap_or(0) as i32;

                        let variant_obj = item.get("variant");
                        let digital = variant_obj
                            .and_then(|v| v.get("digital"))
                            .and_then(|d| d.as_bool().map(|b| if b { 1 } else { 0 }).or_else(|| d.as_i64()))
                            .unwrap_or(0) as i8;

                        let downloads = variant_obj
                            .and_then(|v| v.get("download_limit"))
                            .and_then(|l| l.as_i64())
                            .map(|l| l as i32)
                            .unwrap_or(-1);

                        sqlx::query(
                            "INSERT INTO cartanza_order_items (id, orders_id, products_id, variants_id, quantity, unit_price, final_price, original_price, product, variant, digital, downloads, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW())"
                        )
                        .bind(&item_id)
                        .bind(&new_id)
                        .bind(products_id)
                        .bind(variants_id)
                        .bind(quantity)
                        .bind(unit_price)
                        .bind(unit_price)
                        .bind(unit_price)
                        .bind(item.get("product").map(|v| v.to_string()))
                        .bind(item.get("variant").map(|v| v.to_string()))
                        .bind(digital)
                        .bind(downloads)
                        .execute(&mut *tx)
                        .await?;
                    }

                    tracing::info!(order_id = %new_id, items_count, "Order items inserted");

                    sqlx::query(
                        "UPDATE cartanza_orders SET
                         subtotal_price = (SELECT SUM(quantity * unit_price) FROM cartanza_order_items WHERE orders_id = ?),
                         total_price = (SELECT SUM(quantity * unit_price) FROM cartanza_order_items WHERE orders_id = ?),
                         total_weight = (SELECT SUM(quantity * weight) FROM cartanza_order_items oi JOIN cartanza_variants v ON oi.variants_id = v.id WHERE orders_id = ?)
                         WHERE id = ?"
                    )
                    .bind(&new_id)
                    .bind(&new_id)
                    .bind(&new_id)
                    .bind(&new_id)
                    .execute(&mut *tx)
                    .await?;

                    new_id
                } else {
                    sqlx::query(
                        "UPDATE cartanza_orders SET customers_id = ?, updated_at = ? WHERE id = ?"
                    )
                    .bind(&customer_id)
                    .bind(chrono::Utc::now().naive_utc())
                    .bind(&c.id)
                    .execute(&mut *tx)
                    .await?;
                    c.id.clone()
                };

                // Save shipping address
                if let Some(addr) = &payload.checkout.shipping_address {
                    sqlx::query("DELETE FROM cartanza_order_addresses WHERE orders_id = ? AND type = 'shipping'")
                        .bind(&order_id)
                        .execute(&mut *tx)
                        .await?;

                    let addr_id = crate::routes::cart::generate_id();
                    let now = chrono::Utc::now().naive_utc();
                    sqlx::query(
                        "INSERT INTO cartanza_order_addresses (id, orders_id, first_name, last_name, company, address1, address2, city, state, country, zip, phone, type, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'shipping', ?)"
                    )
                    .bind(&addr_id)
                    .bind(&order_id)
                    .bind(&addr.first_name)
                    .bind(&addr.last_name)
                    .bind(&addr.company)
                    .bind(&addr.address1)
                    .bind(&addr.address2)
                    .bind(&addr.city)
                    .bind(&addr.state)
                    .bind(&addr.country)
                    .bind(&addr.zip)
                    .bind(&addr.phone)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;

                    tracing::info!(order_id = %order_id, "Shipping address saved");
                }

                tx.commit().await?;
                tracing::info!(cart_guid, order_id = %order_id, "Checkout order transaction committed");

                Ok(order_id)
            }.await;

            if let Err(e) = tx_result {
                tracing::error!(error = %e, cart_guid, "Failed to create order from cart");
                let err_str = serde_json::to_string(&vec![json!({"message": "An error occurred processing your order. Please try again."})]).unwrap_or_default();
                let encoded = urlencoding::encode(&err_str);
                return Redirect::to(&format!(
                    "/checkout/{}?step=contact_information&error={}",
                    cart_guid, encoded
                ))
                .into_response();
            }
            // --- End transaction ---
        }

        Redirect::to(&format!(
            "/checkout/{}?step=shipping_method&previous_step=contact_information",
            cart_guid
        ))
        .into_response()
    } else if step == "payment_method" {
        if let Some(order) = get_order(state, cart_guid).await {
            if let Some(rate_str) = payload.checkout.shipping_rate {
                let valid_rates = get_shipping_rates(state, &order).await;
                let mut selected_rate = None;
                for r in valid_rates {
                    let r_name = r["name"].as_str().unwrap_or("");
                    let r_rate = r["rate"].as_i64().unwrap_or(0);
                    let combined = format!("{}-{}", r_name, r_rate);
                    if combined == rate_str {
                        selected_rate = Some((r_name.to_string(), r_rate));
                        break;
                    }
                }

                if let Some((name, price)) = selected_rate {
                    // Reject checkout mutations on already-paid or finalized orders
                    if order.financial_status != "created" {
                        return Redirect::to(&format!("/order/{}", cart_guid)).into_response();
                    }
                    let price_i32 = price as i32;
                    let total_discount = order.total_discount;
                    let taxes = get_taxes(state, &order).await;
                    let tax_price: i32 = taxes.iter().map(|t| t.price).sum();

                    let new_total = order.subtotal_price + price_i32 + tax_price - total_discount;

                    tracing::info!(order_id = %order.id, shipping_rate = %name, tax_price, new_total, "Applying shipping and taxes");

                    // --- Transaction: order update + tax lines replacement ---
                    let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
                        let mut tx = state.db.begin().await?;

                        sqlx::query(
                            "UPDATE cartanza_orders SET shipping_methods = ?, shipping_price = ?, tax_price = ?, total_price = ? WHERE id = ?"
                        )
                        .bind(json!([{"title": name, "price": price_i32}]).to_string())
                        .bind(price_i32)
                        .bind(tax_price)
                        .bind(new_total)
                        .bind(&order.id)
                        .execute(&mut *tx)
                        .await?;

                        sqlx::query("DELETE FROM cartanza_order_tax_lines WHERE orders_id = ?")
                            .bind(&order.id)
                            .execute(&mut *tx)
                            .await?;

                        for t in &taxes {
                            let now = chrono::Utc::now().naive_utc();
                            sqlx::query(
                                "INSERT INTO cartanza_order_tax_lines (id, orders_id, title, rate, price, created_at) VALUES (?, ?, ?, ?, ?, ?)"
                            )
                            .bind(crate::routes::cart::generate_id())
                            .bind(&order.id)
                            .bind(&t.title)
                            .bind(t.rate)
                            .bind(t.price)
                            .bind(now)
                            .execute(&mut *tx)
                            .await?;
                        }

                        tx.commit().await?;
                        tracing::info!(order_id = %order.id, tax_count = taxes.len(), "Shipping and tax transaction committed");
                        Ok(())
                    }.await;

                    if let Err(e) = tx_result {
                        tracing::error!(error = %e, order_id = %order.id, "Failed to apply shipping and taxes");
                    }
                    // --- End transaction ---
                }
            }
        }
        Redirect::to(&format!(
            "/checkout/{}?step=payment_method&previous_step=shipping_method",
            cart_guid
        ))
        .into_response()
    } else if step == "discount_method" {
        if let Some(order) = get_order(state, cart_guid).await {
            if order.financial_status != "created" {
                return Redirect::to(&format!("/order/{}", cart_guid)).into_response();
            }
        }
        let mut error_param = String::new();
        if let Some(code) = payload.checkout.discount_code {
            if !code.is_empty() {
                match validate_and_apply_discount(state, cart_guid, &code).await {
                    Ok(_) => {}
                    Err(e) => {
                        error_param = format!("&error={}", urlencoding::encode(&e));
                    }
                }
            }
        }
        Redirect::to(&format!(
            "/checkout/{}?step=shipping_method&previous_step=contact_information{}",
            cart_guid, error_param
        ))
        .into_response()
    } else {
        (StatusCode::BAD_REQUEST, "Invalid step").into_response()
    }
}
