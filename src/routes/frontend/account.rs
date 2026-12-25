//! Account route - Member account management.
//! 
//! Handles member account pages:
//! - View account details
//! - Edit profile
//! - View orders
//! - Manage addresses

use crate::models::*;
use crate::render_template;
use crate::routes::CurrentMember;
use axum::{
    extract::{Form, Path, Query, State},
    response::{Html, IntoResponse, Redirect},
    Extension,
};
use tower_sessions::Session;
use serde::Deserialize;
use crate::routes::frontend::member::fetch_member_subscriptions;
use chrono::NaiveDateTime;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

fn generate_id() -> String {
    let mut rng = rand::thread_rng();
    let bytes: [u8; 12] = rand::Rng::gen(&mut rng);
    data_encoding::HEXLOWER.encode(&bytes)
}

const FIRST_NAME_PATTERN: &str = r"^[a-zA-Z0-9 ]+$";
const FIRST_NAME_MIN_LENGTH: usize = 3;
const FIRST_NAME_MAX_LENGTH: usize = 127;
const FIRST_NAME_REQUIRED: bool = true;

const EMAIL_PATTERN: &str = r"^[\w!#$%&'*+/=?`{|}~^-]+(?:\.[\w!#$%&'*+/=?`{|}~^-]+)*@(?:[a-zA-Z0-9-]+\.)+[a-zA-Z]{2,6}$";
const EMAIL_MIN_LENGTH: usize = 6;
const EMAIL_MAX_LENGTH: usize = 320;
const EMAIL_REQUIRED: bool = true;


fn is_mandatory_and_length_invalid(field: Option<&str>, required: bool, min_length: usize, max_length: usize) -> bool {
    let field = field.map(|s| s.trim());
    if !required && field.map_or(true, |s| s.is_empty()) {
        return false;
    }
    if field.map_or(true, |s| s.is_empty()) {
        return true;
    }
    let len = field.map_or(0, |s| s.len());
    len < min_length || len > max_length
}

fn is_pattern_invalid(field: Option<&str>, pattern: &str) -> bool {
    if pattern.is_empty() {
        return false;
    }
    let field = field.map(|s| s.trim());
    if field.map_or(true, |s| s.is_empty()) {
        return false;
    }
    let field = match field {
        Some(f) => f,
        None => return false,
    };
    match regex::Regex::new(pattern) {
        Ok(re) => !re.is_match(field),
        Err(e) => {
            eprintln!("Regex compilation failed for pattern [{}]: {}", pattern, e);
            true // Treat as invalid if the regex failed
        }
    }
}

pub async fn get_account_context_data(
    state: &AppState,
    member: &Member,
    form_data: Option<&HashMap<String, String>>,
) -> serde_json::Value {
    // 1. Fetch available newsletters
    let all_newsletters = sqlx::query_as::<_, Newsletter>(
        "SELECT id, name, description, status FROM newsletters WHERE status = 'active'",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    // 2. Fetch member's subscribed newsletters (base state)
    let subscribed_ids_res = sqlx::query!(
        "SELECT newsletter_id FROM members_newsletters WHERE member_id = ?",
        member.id
    )
    .fetch_all(&state.db)
    .await;

    let subscribed_ids = subscribed_ids_res.unwrap_or_default();
    let subscribed_set: std::collections::HashSet<String> = subscribed_ids
        .into_iter()
        .map(|row| row.newsletter_id)
        .collect();

    // 3. Determine checked status for newsletters
    let newsletters_with_checked: Vec<NewsletterWithChecked> = all_newsletters
        .into_iter()
        .map(|n| {
            let checked = if let Some(fd) = form_data {
                let key = format!("member[newsletters][{}]", n.id);
                fd.get(&key).map(|v| v == "on").unwrap_or(false)
            } else {
                subscribed_set.contains(&n.id)
            };
            NewsletterWithChecked {
                id: n.id,
                name: n.name,
                description: n.description,
                status: n.status,
                checked,
            }
        })
        .collect();

    // 4. Determine subscriptions
    let subscriptions = if let Some(ref subs) = member.subscriptions {
        subs.clone()
    } else {
        fetch_member_subscriptions(state, &member.id).await
    };

    let member_with_data = MemberWithData {
        id: member.id.clone(),
        uuid: member.uuid.clone(),
        email: member.email.clone(),
        name: member.name.clone(),
        status: member.status.clone(),
        created_at: member.created_at,
        subscriptions,
    };

    // 5. Ensure Cartanza Customer Data exists (lazy sync for existing members)
    let _ = crate::services::member_service::sync_cartanza_customer(
        &Arc::new(state.clone()),
        &member.id,
        &member.email,
        member.name.as_deref(),
    ).await;

    let customer_row = sqlx::query!(
        r#"
        SELECT 
            c.id, c.member_id, c.email, c.first_name, c.last_name, c.phone, 
            c.accepts_marketing, c.tax_exempt, c.status, c.created_at, c.updated_at,
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', o.id,
                    'customers_id', o.customers_id,
                    'currencies_id', o.currencies_id,
                    'cancelled', o.cancelled,
                    'requires_shipping', o.requires_shipping,
                    'financial_status', o.financial_status,
                    'fulfillment_status', o.fulfillment_status,
                    'total_price', o.total_price,
                    'tax_price', o.tax_price,
                    'subtotal_price', o.subtotal_price,
                    'shipping_price', o.shipping_price,
                    'total_refunded_amount', o.total_refunded_amount,
                    'total_weight', o.total_weight,
                    'order_discount', o.order_discount,
                    'total_discount', o.total_discount,
                    'original_total_price', o.original_total_price,
                    'shipping_methods', o.shipping_methods,
                    'charges', o.charges,
                    'note', o.note,
                    'stripe_client_secret', o.stripe_client_secret,
                    'token', o.token,
                    'stripe_payment_intent', o.stripe_payment_intent,
                    'cancel_reason', o.cancel_reason,
                    'cancelled_at', DATE_FORMAT(o.cancelled_at, '%Y-%m-%dT%H:%i:%s'),
                    'created_at', DATE_FORMAT(o.created_at, '%Y-%m-%dT%H:%i:%s'),
                    'updated_at', DATE_FORMAT(o.updated_at, '%Y-%m-%dT%H:%i:%s'),
                    'rsvp_status', o.rsvp_status,
                    'pod_provider', o.pod_provider,
                    'pod_external_order_id', o.pod_external_order_id,
                    'pod_status', o.pod_status,
                    'currency_iso_code', (SELECT iso_code FROM cartanza_currencies WHERE id = o.currencies_id)
                ))
                FROM cartanza_orders o 
                WHERE o.customers_id = c.id 
                ORDER BY o.created_at DESC),
                JSON_ARRAY()
            ) as orders_json,
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', a.id,
                    'first_name', a.first_name,
                    'last_name', a.last_name,
                    'company', a.company,
                    'address1', a.address1,
                    'address2', a.address2,
                    'city', a.city,
                    'state', a.state,
                    'zip', a.zip,
                    'country', a.country,
                    'phone', a.phone,
                    'default', IF(a.default, CAST(TRUE AS JSON), CAST(FALSE AS JSON))
                ))
                FROM cartanza_customer_addresses a 
                WHERE a.customers_id = c.id),
                JSON_ARRAY()
            ) as addresses_json,
            EXISTS(SELECT 1 FROM cartanza_affiliates ca WHERE ca.member_id = c.member_id) as is_affiliate
        FROM cartanza_customers c 
        WHERE c.member_id = ? OR c.email = ?
        LIMIT 1
        "#,
        member.id,
        member.email
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let customer = if let Some(row) = customer_row {
        let customer_id = row.id.unwrap_or_default();
        let customer_email = row.email.unwrap_or_default();

        let orders_json = row.orders_json.unwrap_or_else(|| json!([]));
        let orders: Vec<CartanzaOrder> = serde_json::from_value(orders_json).unwrap_or_else(|e| {
            eprintln!("Error parsing orders JSON: {}", e);
            vec![]
        });

        let addresses_json = row.addresses_json.unwrap_or_else(|| json!([]));
        let addresses: Vec<CartanzaAddressWithBool> = serde_json::from_value(addresses_json)
            .unwrap_or_else(|e| {
                eprintln!("Error parsing addresses JSON: {}", e);
                vec![]
            });



        Some(CartanzaCustomerWithData {
            id: customer_id,
            member_id: row.member_id,
            email: customer_email,
            first_name: row.first_name,
            last_name: row.last_name,
            phone: row.phone,
            accepts_marketing: row.accepts_marketing.unwrap_or(0) != 0,
            tax_exempt: row.tax_exempt.unwrap_or(0) != 0,
            status: row.status,
            created_at: row.created_at.expect("created_at required"),
            updated_at: row.updated_at.expect("updated_at required"),
            orders,
            addresses,
            affiliate: row.is_affiliate != 0,
        })
    } else {
        None
    };

    json!({
        "member": member_with_data,
        "newsletters": newsletters_with_checked,
        "customer": customer,
        "relativeUrl": "/account",
    })
}

#[derive(Debug, Deserialize)]
pub struct AccountParams {
    pub session_id: Option<String>,
}

async fn get_stripe_secret_key(state: &AppState) -> String {
    state
        .settings
        .get_string("stripe_secret_key")
        .await
        .unwrap_or(None)
        .or_else(|| std::env::var("stripe_secret_key").ok())
        .or_else(|| std::env::var("STRIPE_SECRET_KEY").ok())
        .unwrap_or_default()
}

pub async fn account(
    State(state): State<Arc<AppState>>,
    session: Session,
    member_ext: Option<Extension<CurrentMember>>,
    Query(params): Query<AccountParams>,
) -> axum::response::Response {
    if member_ext.is_none() {
        if let Some(session_id) = &params.session_id {
            if session_id.starts_with("cs_") {
                // Only allow auto-login if this browser session initiated this exact Stripe checkout session (single-use)
                let expected_session_id: Option<String> = session
                    .remove("pending_stripe_checkout_session_id")
                    .await
                    .unwrap_or(None);

                if expected_session_id.as_deref() == Some(session_id.as_str()) {
                    let stripe_secret_key = get_stripe_secret_key(&state).await;
                    if !stripe_secret_key.is_empty() {
                        match crate::services::stripe_api::get_checkout_session(&stripe_secret_key, session_id).await {
                            Ok(checkout_session) => {
                                let is_complete = checkout_session["status"].as_str() == Some("complete");
                                let is_paid = checkout_session["payment_status"].as_str() == Some("paid");
                                let is_subscription = checkout_session["mode"].as_str() == Some("subscription");

                                if is_complete && is_paid && is_subscription {
                                    let email = checkout_session["customer_details"]["email"].as_str();
                                    if let Some(email) = email {
                                        let mut member = None;
                                        // Retry up to 3 times to account for webhook race condition
                                        for attempt in 1..=3 {
                                            member = sqlx::query_as::<_, Member>(
                                                "SELECT id, uuid, email, name, status, created_at FROM members WHERE email = ?",
                                            )
                                            .bind(email)
                                            .fetch_optional(&state.db)
                                            .await
                                            .ok()
                                            .flatten();

                                            if member.is_some() {
                                                break;
                                            }
                                            
                                            if attempt < 3 {
                                                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                                            }
                                        }

                                        if let Some(m) = member {
                                            let _ = session.cycle_id().await;
                                            let _ = session.insert("member_id", m.id.clone()).await;
                                            let _ = state.member_events_service.log_login_event(&m.id).await;
                                            return Redirect::to("/account").into_response();
                                        }
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::warn!("Failed to retrieve Stripe session: {}", e);
                            }
                        }
                    }
                }
            }
        }
        return Redirect::to("/#/portal/signin").into_response();
    }

    let member = match member_ext {
        Some(Extension(CurrentMember(m))) => m,
        None => unreachable!(),
    };

    let data = get_account_context_data(&state, &member, None).await;

    let rendered = render_template(&state, "cartanza-account", data, None, Some(member), None).await;
    Html(rendered).into_response()
}

pub async fn edit_member(
    State(state): State<Arc<AppState>>,
    member_ext: Option<Extension<CurrentMember>>,
    Form(form_data): Form<HashMap<String, String>>,
) -> axum::response::Response {
    let member = match member_ext {
        Some(Extension(CurrentMember(m))) => m,
        None => return Redirect::to("/#/portal/signin").into_response(),
    };

    let name = form_data.get("member[name]").cloned();
    let email = form_data.get("member[email]").cloned();
    
    let mut errors: Vec<serde_json::Value> = vec![];

    // 1. Validate Member Data
    if is_mandatory_and_length_invalid(name.as_deref(), FIRST_NAME_REQUIRED, FIRST_NAME_MIN_LENGTH, FIRST_NAME_MAX_LENGTH) {
        errors.push(json!({"name": "name", "message": format!("Name cannot be blank and needs to be between {} and {} characters in length", FIRST_NAME_MIN_LENGTH, FIRST_NAME_MAX_LENGTH)}));
    } else if is_pattern_invalid(name.as_deref(), FIRST_NAME_PATTERN) {
        errors.push(json!({"name": "name", "message": "Name needs to be valid"}));
    }

    if is_mandatory_and_length_invalid(email.as_deref(), EMAIL_REQUIRED, EMAIL_MIN_LENGTH, EMAIL_MAX_LENGTH) {
        errors.push(json!({"name": "email", "message": format!("Email cannot be blank and needs to be between {} and {} characters in length", EMAIL_MIN_LENGTH, EMAIL_MAX_LENGTH)}));
    } else if is_pattern_invalid(email.as_deref(), EMAIL_PATTERN) {
        errors.push(json!({"name": "email", "message": "Email needs to be valid"}));
    }

    if !errors.is_empty() {
        let mut data = get_account_context_data(&state, &member, Some(&form_data)).await;
        
        // Add errors and form to the context
        if let Some(obj) = data.as_object_mut() {
            obj.insert("errors".to_string(), json!(errors));
            obj.insert("form".to_string(), json!({
                "member": {
                    "name": name.clone(),
                    "email": email.clone(),
                },
            }));

            // Also overwrite the top-level member object with the form values so they pre-fill
            if let Some(m_obj) = obj.get_mut("member").and_then(|v| v.as_object_mut()) {
                if let Some(n) = name {
                    m_obj.insert("name".to_string(), json!(n));
                }
                if let Some(e) = email {
                    m_obj.insert("email".to_string(), json!(e));
                }
            }
        }

        let rendered = render_template(&state, "cartanza-account", data, None, Some(member), None).await;
        return Html(rendered).into_response();
    }

    // 3. Update member and newsletter preferences in a transaction
    let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
        let mut tx = state.db.begin().await?;

        if let (Some(ref n), Some(ref e)) = (&name, &email) {
            if *e != member.email {
                let _ = state.member_events_service.log_email_change_event(&member.id, &member.email, e).await;
            }

            sqlx::query(
                "UPDATE members SET name = ?, email = ? WHERE id = ?"
            )
            .bind(n)
            .bind(e)
            .bind(&member.id)
            .execute(&mut *tx)
            .await?;
        }

        // 4. Update newsletter preferences
        sqlx::query("DELETE FROM members_newsletters WHERE member_id = ?")
            .bind(&member.id)
            .execute(&mut *tx)
            .await?;

        let mut newsletter_count = 0;
        for (key, value) in form_data.iter() {
            if key.starts_with("member[newsletters][") && value == "on" {
                let newsletter_id = key
                    .strip_prefix("member[newsletters][")
                    .and_then(|s| s.strip_suffix("]"));

                if let Some(id) = newsletter_id {
                    let row_id = generate_id();
                    sqlx::query(
                        "INSERT INTO members_newsletters (id, member_id, newsletter_id) VALUES (?, ?, ?)"
                    )
                    .bind(&row_id)
                    .bind(&member.id)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                    newsletter_count += 1;
                }
            }
        }

        tx.commit().await?;
        tracing::info!(member_id = %member.id, newsletter_count, "Member profile and newsletter preferences updated");
        Ok(())
    }.await;

    if let Err(e) = tx_result {
        tracing::error!(error = %e, member_id = %member.id, "Failed to update member profile");
    }

    Redirect::to("/account").into_response()
}

pub async fn order_detail(
    State(state): State<Arc<AppState>>,
    member_ext: Option<Extension<CurrentMember>>,
    Path(order_id): Path<String>,
) -> axum::response::Response {
    let member = match member_ext {
        Some(Extension(CurrentMember(m))) => m,
        None => return Redirect::to("/#/portal/signin").into_response(),
    };
    // 1. Fetch order with all related data in one shot
    let row = sqlx::query!(
        r#"
        SELECT 
            o.*,
            DATE_FORMAT(o.created_at, '%Y-%m-%dT%H:%i:%s') as created_at_iso,
            DATE_FORMAT(o.cancelled_at, '%Y-%m-%dT%H:%i:%s') as cancelled_at_iso,
            (SELECT JSON_OBJECT('id', cur.id, 'name', cur.name, 'iso_code', cur.iso_code, 'symbol', cur.symbol)
             FROM cartanza_currencies cur WHERE cur.id = o.currencies_id) as currency_json,
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', oi.id,
                    'orders_id', oi.orders_id,
                    'products_id', oi.products_id,
                    'variants_id', oi.variants_id,
                    'quantity', oi.quantity,
                    'final_price', oi.final_price,
                    'unit_price', oi.unit_price,
                    'original_price', oi.original_price,
                    'fullfillment', oi.fullfillment,
                    'product', oi.product,
                    'variant', oi.variant,
                    'digital', IF(oi.digital, CAST(TRUE AS JSON), CAST(FALSE AS JSON)),
                    'downloads', oi.downloads,
                    'pod_line_item_status', oi.pod_line_item_status,
                    'pod_tracking_number', oi.pod_tracking_number,
                    'pod_tracking_carrier', oi.pod_tracking_carrier
                 )) FROM cartanza_order_items oi WHERE oi.orders_id = o.id),
                JSON_ARRAY()
            ) as items_json,
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', tl.id,
                    'title', tl.title,
                    'rate', CAST(tl.rate AS DOUBLE),
                    'price', tl.price
                )) FROM cartanza_order_tax_lines tl WHERE tl.orders_id = o.id),
                JSON_ARRAY()
            ) as tax_lines_json,
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'title', da.title,
                    'total_allocated_amount', da.total_allocated_amount
                )) FROM cartanza_order_discount_applications da WHERE da.orders_id = o.id),
                JSON_ARRAY()
            ) as discounts_json,
            COALESCE(
                (SELECT JSON_ARRAYAGG(JSON_OBJECT(
                    'id', oa.id,
                    'first_name', oa.first_name,
                    'last_name', oa.last_name,
                    'company', oa.company,
                    'address1', oa.address1,
                    'address2', oa.address2,
                    'city', oa.city,
                    'state', oa.state,
                    'zip', oa.zip,
                    'country', oa.country,
                    'phone', oa.phone,
                    'type', oa.type
                )) FROM cartanza_order_addresses oa WHERE oa.orders_id = o.id),
                JSON_ARRAY()
            ) as addresses_json
        FROM cartanza_orders o
        WHERE o.id = ?
        AND o.customers_id IN (SELECT id FROM cartanza_customers WHERE member_id = ?)
        LIMIT 1
        "#,
        order_id,
        member.id
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let row = match row {
        Some(r) => r,
        None => {
            return crate::routes::render_error(
                &state,
                axum::http::StatusCode::NOT_FOUND,
                "Order not found",
                Some(member.clone()),
            )
            .await;
        }
    };

    // 2. Parse aggregated JSON results
    let items: Vec<serde_json::Value> =
        serde_json::from_value(row.items_json.unwrap_or_else(|| json!([]))).unwrap_or_default();
    let tax_lines: Vec<OrderTaxLine> =
        serde_json::from_value(row.tax_lines_json.unwrap_or_else(|| json!([]))).unwrap_or_default();
    let discounts: Vec<OrderDiscount> =
        serde_json::from_value(row.discounts_json.unwrap_or_else(|| json!([]))).unwrap_or_default();
    let addresses_json: Vec<serde_json::Value> =
        serde_json::from_value(row.addresses_json.unwrap_or_else(|| json!([]))).unwrap_or_default();
    let currency: serde_json::Value = row.currency_json.unwrap_or_else(|| json!({}));

    // 3. Process addresses for billing/shipping
    let mut billing_address = None;
    let mut shipping_address = None;

    for addr_val in addresses_json {
        if let Ok(addr) = serde_json::from_value::<CartanzaAddressWithBool>(addr_val.clone()) {
            let addr_type = addr_val.get("type").and_then(|t| t.as_str());
            if addr_type == Some("billing") {
                billing_address = Some(addr);
            } else if addr_type == Some("shipping") {
                shipping_address = Some(addr);
            }
        }
    }

    // 4. Process shipping methods
    let shipping_methods: Vec<OrderShippingMethod> =
        serde_json::from_value(row.shipping_methods.unwrap_or_else(|| json!([])))
            .unwrap_or_default();

    // 5. Wrap items in a more theme-friendly way
    let items_json: Vec<serde_json::Value> = items
        .into_iter()
        .map(|mut item| {
            let mut product = item.get("product").cloned().unwrap_or(json!({}));
            let mut variant = item.get("variant").cloned().unwrap_or(json!({}));

            // If product/variant are strings (sometimes happened in other parts of the app), parse them
            if let Some(s) = product.as_str() {
                if let Ok(p) = serde_json::from_str(s) {
                    product = p;
                }
            }
            if let Some(s) = variant.as_str() {
                if let Ok(v) = serde_json::from_str(s) {
                    variant = v;
                }
            }

            let is_digital = item.get("digital").and_then(|v| v.as_bool()).unwrap_or(false)
                || item.get("digital").and_then(|v| v.as_i64()).map(|v| v != 0).unwrap_or(false);

            if is_digital {
                let order_token = row.token.clone().unwrap_or_default();
                let item_id = item.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let site_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("download_url".to_string(), json!(format!("{}/checkout/download/{}/{}", site_url, order_token, item_id)));
                }
            }

            // Add SKU from variant if present
            let sku = variant
                .get("sku")
                .cloned()
                .unwrap_or(serde_json::Value::Null);

            if let Some(obj) = item.as_object_mut() {
                obj.insert("product".to_string(), product);
                obj.insert("variant".to_string(), variant);
                obj.insert("sku".to_string(), sku);

                let final_price = obj
                    .get("final_price")
                    .and_then(|v| {
                        v.as_i64()
                            .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
                    })
                    .unwrap_or(0);

                let quantity = obj
                    .get("quantity")
                    .and_then(|v| {
                        v.as_i64()
                            .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
                    })
                    .unwrap_or(1);

                obj.insert("total_price".to_string(), json!(final_price * quantity));
                // Ensure quantity is in the object as a number for the template
                obj.insert("quantity".to_string(), json!(quantity));
            }
            item
        })
        .collect();

    let created_at = row
        .created_at_iso
        .and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S").ok())
        .or(row.created_at)
        .expect("created_at required");

    let cancelled_at = row
        .cancelled_at_iso
        .and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S").ok())
        .or(row.cancelled_at);

    let full_order = FullOrder {
        id: row.id.expect("id required"),
        created_at,
        currency,
        total_price: row.total_price.unwrap_or(0),
        subtotal_price: row.subtotal_price.unwrap_or(row.total_price.unwrap_or(0)),
        shipping_price: row.shipping_price.unwrap_or(0),
        financial_status: row.financial_status.unwrap_or_else(|| "paid".to_string()),
        fulfillment_status: row
            .fulfillment_status
            .unwrap_or_else(|| "unfulfilled".to_string()),
        requires_shipping: row.requires_shipping.unwrap_or(0) != 0,
        cancelled: row.cancelled.unwrap_or(0) != 0,
        cancelled_at,
        cancel_reason: row.cancel_reason,
        items: items_json,
        tax_lines,
        shipping_methods,
        discount_applications: discounts,
        billing_address: billing_address,
        shipping_address: shipping_address,
        stripe_client_secret: None,
        stripe_payment_intent: None,
        total_weight: row.total_weight.unwrap_or(0),
        total_discount: row.total_discount.unwrap_or(0),
        pod_provider: row.pod_provider,
        pod_external_order_id: row.pod_external_order_id,
        pod_status: row.pod_status,
    };

    let data = json!({
        "order": full_order,
    });

    let rendered = render_template(&state, "cartanza-account-order", data, None, Some(member), None).await;
    Html(rendered).into_response()
}

pub async fn address_detail(
    State(state): State<Arc<AppState>>,
    member_ext: Option<Extension<CurrentMember>>,
    Path(address_id): Path<String>,
) -> axum::response::Response {
    let member = match member_ext {
        Some(Extension(CurrentMember(m))) => m,
        None => return Redirect::to("/#/portal/signin").into_response(),
    };
    let address = sqlx::query_as::<_, CartanzaAddress>(
        "SELECT id, first_name, last_name, company, address1, address2, city, state, zip, country, phone, `default` FROM cartanza_customer_addresses WHERE id = ? AND customers_id IN (SELECT id FROM cartanza_customers WHERE member_id = ? OR email = ?)",
    )
    .bind(&address_id)
    .bind(&member.id)
    .bind(&member.email)
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let address = match address {
        Some(a) => {
            tracing::info!(address_id = %address_id, member_id = %member.id, "Address found for detail view");
            a
        },
        None => {
            tracing::warn!(address_id = %address_id, member_id = %member.id, "Address not found or unauthorized");
            return crate::routes::render_error(
                &state,
                axum::http::StatusCode::NOT_FOUND,
                "Address not found",
                Some(member.clone()),
            )
            .await
        }
    };

    let address_bool = CartanzaAddressWithBool {
        id: address.id,
        first_name: address.first_name,
        last_name: address.last_name,
        company: address.company,
        address1: address.address1,
        address2: address.address2,
        city: address.city,
        state: address.state,
        zip: address.zip,
        country: address.country,
        phone: address.phone,
        default: address.r#default != 0,
    };

    render_address_form(&state, member, Some(address_bool)).await
}

pub async fn new_address(
    State(state): State<Arc<AppState>>,
    member_ext: Option<Extension<CurrentMember>>,
) -> axum::response::Response {
    let member = match member_ext {
        Some(Extension(CurrentMember(m))) => m,
        None => return Redirect::to("/#/portal/signin").into_response(),
    };
    render_address_form(&state, member, None).await
}

async fn render_address_form(
    state: &AppState,
    member: Member,
    address: Option<CartanzaAddressWithBool>,
) -> axum::response::Response {
    // 1. Fetch countries and regions for US and CA
    let us_regions = sqlx::query_as::<_, Region>(
        "SELECT id, name, code FROM cartanza_regions WHERE countries_id IN (SELECT id FROM cartanza_countries WHERE name = 'United States') ORDER BY name ASC"
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let ca_regions = sqlx::query_as::<_, Region>(
        "SELECT id, name, code FROM cartanza_regions WHERE countries_id IN (SELECT id FROM cartanza_countries WHERE name = 'Canada') ORDER BY name ASC"
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let data = json!({
        "address": address,
        "US": { "name": "United States", "regions": us_regions },
        "CA": { "name": "Canada", "regions": ca_regions },
    });

    let rendered = render_template(state, "cartanza-account-address", data, None, Some(member), None).await;
    Html(rendered).into_response()
}

pub async fn save_address(
    State(state): State<Arc<AppState>>,
    member_ext: Option<Extension<CurrentMember>>,
    Path(id): Path<String>,
    Form(form_data): Form<HashMap<String, String>>,
) -> axum::response::Response {
    save_address_internal(state, member_ext, Some(id), form_data).await
}

pub async fn create_address(
    State(state): State<Arc<AppState>>,
    member_ext: Option<Extension<CurrentMember>>,
    Form(form_data): Form<HashMap<String, String>>,
) -> axum::response::Response {
    save_address_internal(state, member_ext, None, form_data).await
}

async fn save_address_internal(
    state: Arc<AppState>,
    member_ext: Option<Extension<CurrentMember>>,
    address_id: Option<String>,
    form_data: HashMap<String, String>,
) -> axum::response::Response {
    let member = match member_ext {
        Some(Extension(CurrentMember(m))) => m,
        None => return Redirect::to("/#/portal/signin").into_response(),
    };
    let first_name = form_data.get("address[first_name]").cloned();
    let last_name = form_data.get("address[last_name]").cloned();
    let company = form_data.get("address[company]").cloned();
    let address1 = form_data.get("address[address1]").cloned();
    let address2 = form_data.get("address[address2]").cloned();
    let city = form_data.get("address[city]").cloned();
    let state_name = form_data.get("address[state]").cloned();
    let zip = form_data.get("address[zip]").cloned();
    let country = form_data.get("address[country]").cloned();
    let phone = form_data.get("address[phone]").cloned();
    let is_default = form_data
        .get("address[default]")
        .map(|v| v == "on")
        .unwrap_or(false);

    // Validation
    if let Some(val) = &first_name {
        if !crate::validation::validate_name_city(val) || val.len() > 100 {
            return (axum::http::StatusCode::BAD_REQUEST, "First Name invalid").into_response();
        }
    }
    if let Some(val) = &last_name {
        if !crate::validation::validate_name_city(val) || val.len() > 100 {
            return (axum::http::StatusCode::BAD_REQUEST, "Last Name invalid").into_response();
        }
    }
    if let Some(val) = &company {
        if !val.is_empty() && (!crate::validation::validate_name_city(val) || val.len() > 100) {
            return (axum::http::StatusCode::BAD_REQUEST, "Company invalid").into_response();
        }
    }
    if let Some(val) = &address1 {
        if !crate::validation::validate_address(val) || val.len() > 200 {
            return (axum::http::StatusCode::BAD_REQUEST, "Address1 invalid").into_response();
        }
    }
    if let Some(val) = &address2 {
        if !val.is_empty() && (!crate::validation::validate_address(val) || val.len() > 200) {
            return (axum::http::StatusCode::BAD_REQUEST, "Address2 invalid").into_response();
        }
    }
    if let Some(val) = &city {
        if !crate::validation::validate_name_city(val) || val.len() > 100 {
            return (axum::http::StatusCode::BAD_REQUEST, "City invalid").into_response();
        }
    }
    if let Some(val) = &zip {
        if !crate::validation::validate_zip(val) || val.len() > 20 {
            return (axum::http::StatusCode::BAD_REQUEST, "Zip invalid").into_response();
        }
    }
    if let Some(val) = &phone {
        if !val.is_empty() && !crate::validation::validate_phone(val) {
            return (axum::http::StatusCode::BAD_REQUEST, "Phone invalid").into_response();
        }
    }

    // Simple safe string check for State/Country
    if let Some(val) = &state_name {
        if !crate::validation::validate_alphanumeric_space(val) {
            return (axum::http::StatusCode::BAD_REQUEST, "State invalid").into_response();
        }
    }
    if let Some(val) = &country {
        if !crate::validation::validate_alphanumeric_space(val) {
            return (axum::http::StatusCode::BAD_REQUEST, "Country invalid").into_response();
        }
    }

    // Get customer_id for this member (read-only lookup outside tx)
    let customer_id_lookup = sqlx::query!("SELECT id FROM cartanza_customers WHERE member_id = ?", member.id)
        .fetch_optional(&state.db)
        .await
        .unwrap_or(None)
        .map(|r| r.id);

    // --- Transaction: customer creation + address upsert + default flag ---
    let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
        let mut tx = state.db.begin().await?;

        let customer_id = match customer_id_lookup {
            Some(id) => id,
            None => {
                // Create customer if not exists
                let id = generate_id();
                sqlx::query("INSERT INTO cartanza_customers (id, member_id) VALUES (?, ?)")
                    .bind(&id)
                    .bind(&member.id)
                    .execute(&mut *tx)
                    .await?;
                tracing::info!(member_id = %member.id, customer_id = %id, "Created new customer for member");
                id
            }
        };

        if let Some(ref id) = address_id {
            // Update
            sqlx::query(
                "UPDATE cartanza_customer_addresses SET first_name = ?, last_name = ?, company = ?, address1 = ?, address2 = ?, city = ?, state = ?, zip = ?, country = ?, phone = ?, `default` = ?, updated_at = NOW() WHERE id = ? AND customers_id = ?"
            )
            .bind(&first_name)
            .bind(&last_name)
            .bind(&company)
            .bind(&address1)
            .bind(&address2)
            .bind(&city)
            .bind(&state_name)
            .bind(&zip)
            .bind(&country)
            .bind(&phone)
            .bind(is_default)
            .bind(id)
            .bind(&customer_id)
            .execute(&mut *tx)
            .await?;
        } else {
            // Create
            let id = generate_id();
            sqlx::query(
                "INSERT INTO cartanza_customer_addresses (id, customers_id, first_name, last_name, company, address1, address2, city, state, zip, country, phone, `default`, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW(), NOW())"
            )
            .bind(&id)
            .bind(&customer_id)
            .bind(&first_name)
            .bind(&last_name)
            .bind(&company)
            .bind(&address1)
            .bind(&address2)
            .bind(&city)
            .bind(&state_name)
            .bind(&zip)
            .bind(&country)
            .bind(&phone)
            .bind(is_default)
            .execute(&mut *tx)
            .await?;
        }

        // If this is set to default, unset others for this customer
        if is_default {
            let current_addr_id = address_id.as_deref().unwrap_or_default();
            sqlx::query("UPDATE cartanza_customer_addresses SET `default` = 0 WHERE customers_id = ? AND id != ?")
                .bind(&customer_id)
                .bind(current_addr_id)
                .execute(&mut *tx)
                .await?;
        }

        tx.commit().await?;
        tracing::info!(member_id = %member.id, is_default, "Address saved");
        Ok(())
    }.await;

    if let Err(e) = tx_result {
        tracing::error!(error = %e, member_id = %member.id, "Failed to save address");
    }
    // --- End transaction ---

    Redirect::to("/account").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_id() {
        let id = generate_id();
        assert_eq!(id.len(), 24);
        let id2 = generate_id();
        assert_ne!(id, id2);
    }
}
