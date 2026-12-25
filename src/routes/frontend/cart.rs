//! Cart route - Shopping cart management.
//! 
//! Handles shopping cart operations:
//! - Add items to cart
//! - Update quantities
//! - View cart contents
//! - Cart cookie management

use crate::models::*;
use crate::render_template;
use crate::routes::member::CurrentMember;
use axum::{
    extract::{Form, FromRequest, Json, Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Extension,
};
use serde::Deserialize;
use serde_json::{json};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct AddToCartRequest {
    pub id: String, // variant_id
    pub quantity: Option<i32>,
}

pub enum JsonOrForm<T> {
    Json(T),
    Form(T),
}

impl<S, T> FromRequest<S> for JsonOrForm<T>
where
    S: Send + Sync,
    T: serde::de::DeserializeOwned + Send,
{
    type Rejection = axum::response::Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let content_type = req
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");

        if content_type.contains("application/json") {
            let axum::Json(data) = axum::Json::<T>::from_request(req, state)
                .await
                .map_err(|rejection| rejection.into_response())?;
            Ok(Self::Json(data))
        } else {
            let axum::Form(data) = axum::Form::<T>::from_request(req, state)
                .await
                .map_err(|rejection| rejection.into_response())?;
            Ok(Self::Form(data))
        }
    }
}

impl<T> JsonOrForm<T> {
    pub fn into_inner(self) -> T {
        match self {
            Self::Json(t) => t,
            Self::Form(t) => t,
        }
    }
}

pub fn generate_id() -> String {
    let mut rng = rand::thread_rng();
    let bytes: [u8; 12] = rand::Rng::gen(&mut rng);
    data_encoding::HEXLOWER.encode(&bytes)
}

pub fn get_cart_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.split(';')
                .find(|s| s.trim().starts_with("cartanza_cart="))
                .map(|s| s.trim()["cartanza_cart=".len()..].to_string())
        })
}

fn set_cart_cookie(token: &str) -> String {
    let secure = if std::env::var("GHOST_URL")
        .map(|u| u.starts_with("https://"))
        .unwrap_or(false)
    {
        "; Secure"
    } else {
        ""
    };
    format!(
        "cartanza_cart={}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{}",
        token,
        30 * 24 * 60 * 60,
        secure
    )
}

pub fn clear_cart_cookie() -> String {
    "cartanza_cart=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax".to_string()
}

fn set_no_cache(res: &mut Response) {
    let headers = res.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        "no-store, no-cache, must-revalidate, proxy-revalidate, max-age=0"
            .parse()
            .unwrap(),
    );
    headers.insert(header::PRAGMA, "no-cache".parse().unwrap());
    headers.insert(header::EXPIRES, "0".parse().unwrap());
}

pub async fn get_full_cart(state: &AppState, token: &str) -> Option<CartWrapper> {
    // 1. Try to find an order with this token (scratch order)
    let order = match sqlx::query_as::<_, CartanzaOrder>(
        "SELECT id, customers_id, currencies_id, cancelled, requires_shipping, financial_status, fulfillment_status, total_price, tax_price, subtotal_price, shipping_price, total_refunded_amount, total_weight, order_discount, total_discount, original_total_price, shipping_methods, charges, note, stripe_client_secret, token, stripe_payment_intent, cancel_reason, cancelled_at, created_at, updated_at, rsvp_status, pod_provider, pod_external_order_id, pod_status FROM cartanza_orders WHERE token = ? AND (financial_status IS NULL OR financial_status = 'created' OR financial_status = '')",
    )
    .bind(token)
    .fetch_optional(&state.db)
    .await {
        Ok(o) => o,
        Err(e) => {
            eprintln!("SQL Error in get_full_cart (order search): {}", e);
            None
        }
    };

    if let Some(o) = order {
        // Fetch items for order
        let items = sqlx::query!(
            "SELECT id, variants_id, products_id, quantity, unit_price, final_price, original_price, product, variant FROM cartanza_order_items WHERE orders_id = ?",
            o.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        let mut total_price = 0;
        let mut cart_items = Vec::new();
        for item in items {
            let item_total = item.quantity * item.unit_price.unwrap_or(0);
            total_price += item_total;

            let p = item
                .product
                .map(|v| {
                    v.as_str()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                        .unwrap_or(v)
                })
                .unwrap_or(json!({}));
            let var = item
                .variant
                .map(|v| {
                    v.as_str()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                        .unwrap_or(v)
                })
                .unwrap_or(json!({}));
            // println!("DEBUG: Cart Item Product Title: {:?}", p.get("title"));
            // println!("DEBUG: Cart Item Variant Image: {:?}", var.get("image_src"));
            let item_json = json!({
                "id": item.id,
                "variants_id": item.variants_id,
                "products_id": item.products_id,
                "quantity": item.quantity,
                "unit_price": item.unit_price,
                "final_price": item.final_price,
                "original_price": item.original_price,
                "total_price": item_total,
                "product": p,
                "variant": var,
            });
            cart_items.push(item_json);
        }

        let currency = sqlx::query!(
            "SELECT iso_code, symbol, name FROM cartanza_currencies WHERE id = ?",
            o.currencies_id
        )
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .map(|cur| json!({"iso_code": cur.iso_code, "symbol": cur.symbol, "name": cur.name}));

        return Some(CartWrapper {
            id: o.id,
            token: o.token,
            currencies_id: o.currencies_id,
            currency,
            items: cart_items,
            total_price,
            note: o.note,
            is_order: true,
        });
    }

    // 2. Try to find a cart with this token
    let cart = sqlx::query_as::<_, CartanzaCart>(
        "SELECT id, token, currencies_id, note, created_at FROM cartanza_carts WHERE token = ?",
    )
    .bind(token)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    if let Some(c) = cart {
        let items = sqlx::query!(
            "SELECT id, variants_id, products_id, quantity, unit_price, final_price, original_price, product, variant FROM cartanza_cart_items WHERE carts_id = ?",
            c.id
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        let mut total_price = 0;
        let mut cart_items = Vec::new();
        for item in items {
            let item_total = item.quantity * item.unit_price.unwrap_or(0);
            total_price += item_total;

            let p = item
                .product
                .map(|v| {
                    v.as_str()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                        .unwrap_or(v)
                })
                .unwrap_or(json!({}));
            let var = item
                .variant
                .map(|v| {
                    v.as_str()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                        .unwrap_or(v)
                })
                .unwrap_or(json!({}));
            // println!("DEBUG: Cart Item Product Title: {:?}", p.get("title"));
            // println!("DEBUG: Cart Item Variant Image: {:?}", var.get("image_src"));
            let item_json = json!({
                "id": item.id,
                "variants_id": item.variants_id,
                "products_id": item.products_id,
                "quantity": item.quantity,
                "unit_price": item.unit_price,
                "final_price": item.final_price,
                "original_price": item.original_price,
                "total_price": item_total,
                "product": p,
                "variant": var,
            });
            cart_items.push(item_json);
        }

        let currency = sqlx::query!(
            "SELECT iso_code, symbol, name FROM cartanza_currencies WHERE id = ?",
            c.currencies_id
        )
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .map(|cur| json!({"iso_code": cur.iso_code, "symbol": cur.symbol, "name": cur.name}));

        return Some(CartWrapper {
            id: c.id,
            token: c.token,
            currencies_id: c.currencies_id,
            currency,
            items: cart_items,
            total_price,
            note: c.note,
            is_order: false,
        });
    }

    None
}

pub async fn view_cart(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    preview: Option<Extension<PreviewData>>,
    member: Option<Extension<CurrentMember>>,
) -> Response {
    let token = get_cart_token(&headers);
    let cart = if let Some(t) = token {
        get_full_cart(&state, &t).await
    } else {
        None
    };

    let currency_code = state
        .settings
        .get_string("commerce_currency")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "USD".into());

    let default_cart = json!({
        "items": [],
        "token": Uuid::new_v4().to_string().replace("-", ""),
        "total_price": 0,
        "currency": { "iso_code": currency_code }
    });

    let data = json!({
        "cartanza_cart": cart.map(|c| json!(c)).unwrap_or(default_cart),
        "relativeUrl": "/cart"
    });

    let rendered = render_template(&state, "cartanza-cart", data, None, member.map(|m| m.0 .0), preview.map(|p| p.0),
    )
    .await;
    Html(rendered).into_response()
}

pub async fn get_cart_json(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let token = get_cart_token(&headers);
    let cart = if let Some(t) = token {
        get_full_cart(&state, &t).await
    } else {
        None
    };

    let cart_json = if let Some(c) = cart {
        json!(c)
    } else {
        let currency_code = state
            .settings
            .get_string("commerce_currency")
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| "USD".into());
        json!({
            "items": [],
            "token": Uuid::new_v4().to_string().replace("-", ""),
            "total_price": 0,
            "currency": { "iso_code": currency_code }
        })
    };

    let mut res = Json(cart_json).into_response();
    set_no_cache(&mut res);
    res
}

pub async fn add_to_cart(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    payload: JsonOrForm<AddToCartRequest>,
) -> Response {
    let payload = payload.into_inner();
    let token =
        get_cart_token(&headers).unwrap_or_else(|| Uuid::new_v4().to_string().replace("-", ""));
    let cart_option = get_full_cart(&state, &token).await;

    // If cart doesn't exist, create it
    let cart_id = if let Some(ref c) = cart_option {
        c.id.clone()
    } else {
        let new_id = generate_id();
        let currency_code = state
            .settings
            .get_string("commerce_currency")
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| "USD".to_string());
        
        let currency_id = sqlx::query!("SELECT id FROM cartanza_currencies WHERE iso_code = ?", currency_code)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
            .map(|r| r.id)
            .unwrap_or_else(|| "6782bd000a888f498b73779e".to_string()); // Fallback to USD ID

        let result = sqlx::query!(
            "INSERT INTO cartanza_carts (id, token, currencies_id, created_at) VALUES (?, ?, ?, NOW())",
            new_id, token, currency_id
        )
        .execute(&state.db)
        .await;
        
        if let Err(e) = result {
            tracing::error!(error = %e, "Failed to create cart");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to create cart").into_response();
        }
        new_id
    };

    let variant_id = payload.id;
    let quantity = payload.quantity.unwrap_or(1);
    if quantity <= 0 || quantity > 10_000 {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "Quantity must be between 1 and 10000"}))).into_response();
    }

    // Fetch detailed variant and product data for the response and for cart logic (read-only lookup)
    let entry = sqlx::query!(
        r#"SELECT v.*, 
                  p.id as p_id, p.slug as p_slug, p.title as p_title, p.product_types_id as p_type_id, 
                  p.description as p_desc, p.gift_card as p_gift_card, p.seotitle as p_seo_title, 
                  p.seodescription as p_seo_desc, p.template as p_template, p.option_1_id as p_opt1,
                  p.option_2_id as p_opt2, p.option_3_id as p_opt3, p.created_at as p_created,
                  p.published_at as p_published, p.product_vendors_id as p_vendor, p.event as p_event, p.tokens as p_tokens,
                  ov1.id as ov1_id, ov1.options_id as ov1_opt_id, ov1.value as ov1_val, ov1.created_at as ov1_created,
                  ov2.id as ov2_id, ov2.options_id as ov2_opt_id, ov2.value as ov2_val, ov2.created_at as ov2_created,
                  ov3.id as ov3_id, ov3.options_id as ov3_opt_id, ov3.value as ov3_val, ov3.created_at as ov3_created
           FROM cartanza_variants v
           JOIN cartanza_products p ON v.products_id = p.id
           LEFT JOIN cartanza_option_values ov1 ON v.option_1_values_id = ov1.id
           LEFT JOIN cartanza_option_values ov2 ON v.option_2_values_id = ov2.id
           LEFT JOIN cartanza_option_values ov3 ON v.option_3_values_id = ov3.id
           WHERE v.id = ?"#,
        &variant_id
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    if let Some(v) = entry {
        // Construct the detailed product and variant JSON that will be saved and returned
        let product_save_json = json!({
            "id": v.p_id,
            "slug": v.p_slug,
            "title": v.p_title,
            "product_types_id": v.p_type_id,
            "description": v.p_desc,
            "gift_card": v.p_gift_card != 0,
            "seotitle": v.p_seo_title,
            "seodescription": v.p_seo_desc,
            "template": v.p_template,
            "option_1_id": v.p_opt1,
            "option_2_id": v.p_opt2,
            "option_3_id": v.p_opt3,
            "created_at": v.p_created,
            "published_at": v.p_published,
            "product_vendors_id": v.p_vendor,
            "tokens": v.p_tokens,
            "event": v.p_event != 0
        });

        let variant_save_json = json!({
            "id": v.id,
            "products_id": v.p_id,
            "option_1_values_id": v.option_1_values_id,
            "option_2_values_id": v.option_2_values_id,
            "option_3_values_id": v.option_3_values_id,
            "inventory_quantity": v.inventory_quantity,
            "price": v.price,
            "compare_at_price": v.compare_at_price,
            "cost_per_item": v.cost_per_item,
            "weight": v.weight,
            "sales": v.sales,
            "taxable": v.taxable != 0,
            "incoming": v.incoming != 0,
            "requires_shipping": v.requires_shipping != 0,
            "next_incoming_date": v.next_incoming_date,
            "inventory_management": v.inventory_management,
            "inventory_policy": v.inventory_policy,
            "fullfillment_service": v.fullfillment_service,
            "barcode": v.barcode,
            "weight_unit": v.weight_unit,
            "tax_code": v.tax_code,
            "harmonized_system_code": v.harmonized_system_code,
            "sku": v.sku,
            "image_alt": v.image_alt,
            "image_height": v.image_height,
            "image_src": v.image_src,
            "image_width": v.image_width,
            "created_at": v.created_at,
            "starts_at": v.starts_at,
            "ends_at": v.ends_at,
            "location": v.location,
            "event_url": v.event_url,
            "reminder_1_days": v.reminder_1_days,
            "reminder_2_days": v.reminder_2_days,
            "reminder_3_days": v.reminder_3_days,
            "reminder_4_days": v.reminder_4_days,
            "digital": v.digital != 0,
            "download_limit": v.download_limit,
            "download_url": v.download_url,
            "optiononevalue": v.ov1_id.as_ref().map(|id| json!({
                "id": id,
                "options_id": v.ov1_opt_id,
                "value": v.ov1_val,
                "created_at": v.ov1_created
            })),
            "optiontwovalue": v.ov2_id.as_ref().map(|id| json!({
                "id": id,
                "options_id": v.ov2_opt_id,
                "value": v.ov2_val,
                "created_at": v.ov2_created
            })),
            "optionthreevalue": v.ov3_id.as_ref().map(|id| json!({
                "id": id,
                "options_id": v.ov3_opt_id,
                "value": v.ov3_val,
                "created_at": v.ov3_created
            }))
        });

        // --- Transaction: item upsert + totals recalculation ---
        let is_order = cart_option.as_ref().map(|c| c.is_order).unwrap_or(false);
        let product_json_str = product_save_json.to_string();
        let variant_json_str = variant_save_json.to_string();

        let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
            let mut tx = state.db.begin().await?;

            // Check if item already in cart
            let existing: Option<(String, i32)> = if is_order {
                sqlx::query_as(
                    "SELECT id, quantity FROM cartanza_order_items WHERE orders_id = ? AND variants_id = ?"
                )
                .bind(&cart_id)
                .bind(&variant_id)
                .fetch_optional(&mut *tx)
                .await?
            } else {
                sqlx::query_as(
                    "SELECT id, quantity FROM cartanza_cart_items WHERE carts_id = ? AND variants_id = ?"
                )
                .bind(&cart_id)
                .bind(&variant_id)
                .fetch_optional(&mut *tx)
                .await?
            };

            if let Some((item_id, item_qty)) = existing {
                let new_qty = item_qty + quantity;
                if is_order {
                    let digital = v.digital;
                    let download_limit = v.download_limit.unwrap_or(-1);
                    sqlx::query(
                        "UPDATE cartanza_order_items SET quantity = ?, product = ?, variant = ?, digital = ?, downloads = ? WHERE id = ?"
                    )
                    .bind(new_qty)
                    .bind(&product_json_str)
                    .bind(&variant_json_str)
                    .bind(digital)
                    .bind(download_limit)
                    .bind(&item_id)
                    .execute(&mut *tx)
                    .await?;
                } else {
                    sqlx::query(
                        "UPDATE cartanza_cart_items SET quantity = ?, product = ?, variant = ? WHERE id = ?"
                    )
                    .bind(new_qty)
                    .bind(&product_json_str)
                    .bind(&variant_json_str)
                    .bind(&item_id)
                    .execute(&mut *tx)
                    .await?;
                }
            } else {
                let item_id = generate_id();
                if is_order {
                    let digital = v.digital;
                    let download_limit = v.download_limit.unwrap_or(-1);
                    sqlx::query(
                        "INSERT INTO cartanza_order_items (id, orders_id, products_id, variants_id, quantity, unit_price, final_price, original_price, product, variant, digital, downloads, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW())"
                    )
                    .bind(&item_id)
                    .bind(&cart_id)
                    .bind(&v.p_id)
                    .bind(&variant_id)
                    .bind(quantity)
                    .bind(v.price)
                    .bind(v.price)
                    .bind(v.price)
                    .bind(&product_json_str)
                    .bind(&variant_json_str)
                    .bind(digital)
                    .bind(download_limit)
                    .execute(&mut *tx)
                    .await?;
                } else {
                    sqlx::query(
                        "INSERT INTO cartanza_cart_items (id, carts_id, products_id, variants_id, quantity, unit_price, final_price, original_price, product, variant, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW())"
                    )
                    .bind(&item_id)
                    .bind(&cart_id)
                    .bind(&v.p_id)
                    .bind(&variant_id)
                    .bind(quantity)
                    .bind(v.price)
                    .bind(v.price)
                    .bind(v.price)
                    .bind(&product_json_str)
                    .bind(&variant_json_str)
                    .execute(&mut *tx)
                    .await?;
                }
            }

            // Recalculate order totals if this is an order
            if is_order {
                sqlx::query(
                    "UPDATE cartanza_orders SET
                     subtotal_price = IFNULL((SELECT SUM(quantity * unit_price) FROM cartanza_order_items WHERE orders_id = ?), 0),
                     total_price = GREATEST(0, IFNULL((SELECT SUM(quantity * unit_price) FROM cartanza_order_items WHERE orders_id = ?), 0) + IFNULL(shipping_price, 0) + IFNULL(tax_price, 0) - IFNULL(total_discount, 0)),
                     total_weight = IFNULL((SELECT SUM(quantity * weight) FROM cartanza_order_items oi JOIN cartanza_variants v ON oi.variants_id = v.id WHERE orders_id = ?), 0)
                     WHERE id = ?"
                )
                .bind(&cart_id)
                .bind(&cart_id)
                .bind(&cart_id)
                .bind(&cart_id)
                .execute(&mut *tx)
                .await?;
            }

            tx.commit().await?;
            tracing::info!(cart_id = %cart_id, variant_id = %variant_id, quantity, "Add to cart transaction committed");
            Ok(())
        }.await;

        if let Err(e) = &tx_result {
            tracing::error!(error = %e, cart_id = %cart_id, variant_id = %variant_id, "Failed to add item to cart");
        }
        // --- End transaction ---

        // Construct the detailed response object (same as saved JSON for consistency)
        let response_obj = json!({
            "image": v.image_src,
            "title": v.p_title,
            "sku": v.sku,
            "variants_id": v.id,
            "variant": variant_save_json,
            "products_id": v.p_id,
            "product": product_save_json,
            "gift_card": v.p_gift_card != 0,
            "quantity": quantity,
            "requires_shipping": v.requires_shipping != 0,
            "taxable": v.taxable != 0,
            "original_price": v.price,
            "unit_price": v.price,
            "original_line_price": v.price, // As per example
            "grams": v.weight,
            "message": "",
            "key": 0,
            "readOnly": true
        });

        let mut response = Json(response_obj).into_response();
        response
            .headers_mut()
            .insert(header::SET_COOKIE, set_cart_cookie(&token).parse().unwrap());
        set_no_cache(&mut response);
        return response;
    }

    (StatusCode::NOT_FOUND, "Variant not found").into_response()
}

pub async fn update_cart(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    req: Request,
) -> Response {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let mut updates = HashMap::new();

    if content_type.contains("application/json") {
        #[derive(Deserialize)]
        struct JsonPayload {
            updates: HashMap<String, String>,
        }
        if let Ok(Json(payload)) = Json::<JsonPayload>::from_request(req, &state).await {
            updates = payload.updates;
        }
    } else {
        if let Ok(Form(payload)) = Form::<HashMap<String, String>>::from_request(req, &state).await
        {
            for (k, v) in payload {
                if k.starts_with("updates[") && k.ends_with(']') {
                    let id = &k[8..k.len() - 1];
                    updates.insert(id.to_string(), v);
                } else if k == "updates" {
                    // Handle case where updates might be a flat string if somehow passed
                }
            }
        }
    }

    let token = match get_cart_token(&headers) {
        Some(t) => t,
        None => return (StatusCode::BAD_REQUEST, "No cart found").into_response(),
    };

    let cart = get_full_cart(&state, &token).await;
    if let Some(c) = cart {
        // --- Transaction: item updates + totals recalculation ---
        let tx_result: Result<(), Box<dyn std::error::Error + Send + Sync>> = async {
            let mut tx = state.db.begin().await?;

            let update_count = updates.len();
            tracing::info!(cart_id = %c.id, update_count, "Updating cart items");

            for (v_id, qty_str) in &updates {
                let qty: i32 = qty_str.parse().unwrap_or(0);
                if qty <= 0 {
                    if c.is_order {
                        sqlx::query(
                            "DELETE FROM cartanza_order_items WHERE orders_id = ? AND variants_id = ?"
                        )
                        .bind(&c.id)
                        .bind(v_id)
                        .execute(&mut *tx)
                        .await?;
                    } else {
                        sqlx::query(
                            "DELETE FROM cartanza_cart_items WHERE carts_id = ? AND variants_id = ?"
                        )
                        .bind(&c.id)
                        .bind(v_id)
                        .execute(&mut *tx)
                        .await?;
                    }
                } else {
                    if c.is_order {
                        sqlx::query("UPDATE cartanza_order_items SET quantity = ? WHERE orders_id = ? AND variants_id = ?")
                            .bind(qty)
                            .bind(&c.id)
                            .bind(v_id)
                            .execute(&mut *tx)
                            .await?;
                    } else {
                        sqlx::query("UPDATE cartanza_cart_items SET quantity = ? WHERE carts_id = ? AND variants_id = ?")
                            .bind(qty)
                            .bind(&c.id)
                            .bind(v_id)
                            .execute(&mut *tx)
                            .await?;
                    }
                }
            }

            if c.is_order {
                sqlx::query(
                    "UPDATE cartanza_orders SET
                     subtotal_price = IFNULL((SELECT SUM(quantity * unit_price) FROM cartanza_order_items WHERE orders_id = ?), 0),
                     total_price = GREATEST(0, IFNULL((SELECT SUM(quantity * unit_price) FROM cartanza_order_items WHERE orders_id = ?), 0) + IFNULL(shipping_price, 0) + IFNULL(tax_price, 0) - IFNULL(total_discount, 0)),
                     total_weight = IFNULL((SELECT SUM(quantity * weight) FROM cartanza_order_items oi JOIN cartanza_variants v ON oi.variants_id = v.id WHERE orders_id = ?), 0)
                     WHERE id = ?"
                )
                .bind(&c.id)
                .bind(&c.id)
                .bind(&c.id)
                .bind(&c.id)
                .execute(&mut *tx)
                .await?;
            }

            tx.commit().await?;
            tracing::info!(cart_id = %c.id, "Cart update transaction committed");
            Ok(())
        }.await;

        if let Err(e) = tx_result {
            tracing::error!(error = %e, cart_id = %c.id, "Failed to update cart");
        }
        // --- End transaction ---
    }

    let updated_cart = get_full_cart(&state, &token).await;
    let mut res = Json(json!(updated_cart)).into_response();
    set_no_cache(&mut res);
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header::{HeaderMap, HeaderValue, COOKIE};

    #[test]
    fn test_generate_id() {
        let id = generate_id();
        assert_eq!(id.len(), 24); // 12 bytes = 24 hex chars
    }

    #[test]
    fn test_get_cart_token() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("cartanza_cart=test-token; other=val"),
        );
        assert_eq!(get_cart_token(&headers), Some("test-token".to_string()));

        let mut headers2 = HeaderMap::new();
        headers2.insert(COOKIE, HeaderValue::from_static("other=val"));
        assert_eq!(get_cart_token(&headers2), None);
    }

    #[test]
    fn test_set_cart_cookie() {
        let cookie = set_cart_cookie("my-token");
        assert!(cookie.contains("cartanza_cart=my-token"));
        assert!(cookie.contains("HttpOnly"));
    }

    #[test]
    fn test_clear_cart_cookie() {
        let cookie = clear_cart_cookie();
        assert!(cookie.contains("cartanza_cart=;"));
        assert!(cookie.contains("Max-Age=0"));
    }
}
