//! Database service - Export/import utilities.
//! 
//! Provides database backup and restore functionality.
//! Includes an allowlist of tables for safe export/import operations.

use sqlx::MySqlPool;
use serde_json::{json, Value};
use chrono::Utc;



pub const TABLES_ALLOWLIST: &[&str] = &[
    "posts",
    "posts_authors",
    "posts_meta",
    "posts_tags",
    "roles",
    "roles_users",
    "settings",
    "custom_theme_settings",
    "tags",
    "users",
    "products",
    "stripe_products",
    "stripe_prices",
    "posts_products",
    "newsletters",
    "benefits",
    "products_benefits",
    "offers",
    "offer_redemptions",
    "snippets",
    "cartanza_settings",
    "cartanza_countries",
    "cartanza_regions",
    "cartanza_currencies",
    "cartanza_product_vendors",
    "cartanza_product_types",
    "cartanza_options",
    "cartanza_option_values",
    "cartanza_product_tags",
    "cartanza_products",
    "cartanza_variants",
    "cartanza_product_images",
    "cartanza_product_product_tags",
    "cartanza_collections",
    "cartanza_collection_products",
    "cartanza_discounts",
    "cartanza_discount_collections",
    "cartanza_discount_countries",
    "cartanza_discount_variants",
    "cartanza_customers",
    "cartanza_customer_addresses",
    "cartanza_affiliates",
    "cartanza_affiliate_clicks",
    "cartanza_affiliate_conversions",
    "cartanza_affiliate_payouts",
    "cartanza_forms",
    "cartanza_form_entries",
];

pub const SETTING_KEYS_BLOCKLIST: &[&str] = &[
    "stripe_secret_key",
    "stripe_publishable_key",
    "members_stripe_webhook_id",
    "members_stripe_webhook_secret",
    "email_verification_required",
];

pub async fn export_db(pool: &MySqlPool) -> Result<Value, sqlx::Error> {
    let mut data = serde_json::Map::new();

    for &table_name in TABLES_ALLOWLIST {
        // sqlx doesn't support dynamic table names in macros, so we use query
        let query = format!("SELECT * FROM {}", table_name);
        let rows = sqlx::query(&query).fetch_all(pool).await;
        
        match rows {
            Ok(rows) => {
                let mut table_rows = Vec::new();
                for row in rows {
                    let mut row_map = serde_json::Map::new();
                    use sqlx::{Column, Row};
                    for column in row.columns() {
                        let name = column.name();
                        let value: Value = match row.try_get::<String, _>(name) {
                            Ok(s) => json!(s),
                            Err(_) => match row.try_get::<i64, _>(name) {
                                Ok(i) => json!(i),
                                Err(_) => match row.try_get::<f64, _>(name) {
                                    Ok(f) => json!(f),
                                    Err(_) => match row.try_get::<bool, _>(name) {
                                        Ok(b) => json!(b),
                                        Err(_) => Value::Null,
                                    },
                                },
                            },
                        };

                        if table_name == "settings" && name == "key" {
                            if let Some(key_str) = value.as_str() {
                                if SETTING_KEYS_BLOCKLIST.contains(&key_str) {
                                    // Handle blocklist - maybe skip entire row?
                                    // For simplicity in this loop, we just don't add sensitive keys
                                }
                            }
                        }
                        
                        row_map.insert(name.to_string(), value);
                    }
                    
                    // After building row_map, check if it's a blocked setting
                    if table_name == "settings" {
                        if let Some(key) = row_map.get("key").and_then(|v| v.as_str()) {
                            if SETTING_KEYS_BLOCKLIST.contains(&key) {
                                continue;
                            }
                        }
                    }

                    table_rows.push(Value::Object(row_map));
                }
                data.insert(table_name.to_string(), Value::Array(table_rows));
            }
            Err(e) => {
                // If table doesn't exist, we might want to skip it
                tracing::warn!("Failed to export table {}: {}", table_name, e);
            }
        }
    }

    Ok(json!({
        "meta": {
            "exported_on": Utc::now().timestamp_millis(),
            "version": "5.0.0" // Mocking Ghost version
        },
        "db": [
            {
                "meta": {
                    "exported_on": Utc::now().timestamp_millis(),
                    "version": "5.0.0"
                },
                "data": data
            }
        ]
    }))
}

pub async fn delete_all_content(pool: &MySqlPool) -> Result<(), sqlx::Error> {
    // Legacy logic: delete posts and tags
    // We should probably delete more in a cartanza context
    let tables_to_clear = [
        "posts_authors",
        "posts_tags",
        "posts_meta",
        "posts_products",
        "posts",
        "tags",
        "cartanza_form_entries",
        "cartanza_collection_products",
        "cartanza_collections",
        "cartanza_variants",
        "cartanza_product_product_tags",
        "cartanza_product_images",
        "cartanza_products",
    ];

    let mut tx = pool.begin().await?;

    // Disable foreign key checks temporarily if needed, but better to delete in order
    sqlx::query("SET FOREIGN_KEY_CHECKS = 0").execute(&mut *tx).await?;

    for table in tables_to_clear {
        let query = format!("DELETE FROM {}", table);
        sqlx::query(&query).execute(&mut *tx).await?;
    }

    sqlx::query("SET FOREIGN_KEY_CHECKS = 1").execute(&mut *tx).await?;

    tx.commit().await?;

    Ok(())
}

pub async fn import_db(pool: &MySqlPool, import_data: Value) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // This is a complex task. For now, let's implement a basic version that 
    // handles the structure: { db: [{ data: { table_name: [rows] } }] }
    
    let db_array = import_data.get("db").and_then(|v| v.as_array());
    if let Some(dbs) = db_array {
        for db_obj in dbs {
            if let Some(data) = db_obj.get("data").and_then(|v| v.as_object()) {
                let mut tx = pool.begin().await?;
                sqlx::query("SET FOREIGN_KEY_CHECKS = 0").execute(&mut *tx).await?;

                let is_valid_ident = |s: &str| -> bool {
                    !s.is_empty()
                        && s.len() <= 64
                        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                };

                for (table_name, rows) in data {
                    if !is_valid_ident(table_name) {
                        return Err(format!("Invalid table identifier in import: {}", table_name).into());
                    }
                    if let Some(rows_array) = rows.as_array() {
                        for row_val in rows_array {
                            if let Some(row_obj) = row_val.as_object() {
                                if row_obj.is_empty() {
                                    continue;
                                }
                                // Generate INSERT query
                                let mut columns = Vec::new();
                                let mut placeholders = Vec::new();
                                let mut values = Vec::new();

                                for (col, val) in row_obj {
                                    if !is_valid_ident(col) {
                                        return Err(format!("Invalid column identifier in import: {}", col).into());
                                    }
                                    columns.push(format!("`{}`", col));
                                    placeholders.push("?".to_string());
                                    values.push(val.clone());
                                }

                                let query = format!(
                                    "INSERT INTO `{}` ({}) VALUES ({}) ON DUPLICATE KEY UPDATE {}",
                                    table_name,
                                    columns.join(", "),
                                    placeholders.join(", "),
                                    columns.iter().map(|c| format!("{} = VALUES({})", c, c)).collect::<Vec<_>>().join(", ")
                                );

                                let mut q = sqlx::query(&query);
                                for val in values {
                                    if let Some(s) = val.as_str() {
                                        q = q.bind(s.to_string());
                                    } else if let Some(i) = val.as_i64() {
                                        q = q.bind(i);
                                    } else if let Some(f) = val.as_f64() {
                                        q = q.bind(f);
                                    } else if let Some(b) = val.as_bool() {
                                        q = q.bind(b);
                                    } else {
                                        q = q.bind(Option::<String>::None);
                                    }
                                }

                                q.execute(&mut *tx).await?;
                            }
                        }
                    }
                }

                sqlx::query("SET FOREIGN_KEY_CHECKS = 1").execute(&mut *tx).await?;
                tx.commit().await?;
            }
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Shopify CSV Import
// ---------------------------------------------------------------------------

/// Import Shopify products CSV into Cartanza.
/// Mirrors CSVLoadService.importProductMaps() from the Java service.
/// Uses the non-macro sqlx::query API to avoid compile-time schema validation.
pub async fn shopify_import_products(
    pool: &MySqlPool,
    csv_bytes: &[u8],
) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
    let mut rdr = csv::Reader::from_reader(csv_bytes);
    let headers = rdr.headers()?.clone();

    let col = |record: &csv::StringRecord, name: &str| -> Option<String> {
        headers.iter().position(|h| h == name)
            .and_then(|i| record.get(i))
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
    };

    let mut raw_records: Vec<csv::StringRecord> = Vec::new();
    for result in rdr.records() {
        raw_records.push(result?);
    }

    // Group rows by product: the first row per product has a non-empty Title
    let mut all_groups: Vec<(String, Vec<csv::StringRecord>)> = Vec::new();
    let mut current_product: Option<(String, Vec<csv::StringRecord>)> = None;

    for record in &raw_records {
        if col(record, "Title").is_some() {
            if let Some(prev) = current_product.take() {
                all_groups.push(prev);
            }
            let handle = col(record, "Handle").unwrap_or_default();
            current_product = Some((handle, vec![record.clone()]));
        } else if let Some((_, ref mut rows)) = current_product {
            rows.push(record.clone());
        }
    }
    if let Some(last) = current_product {
        all_groups.push(last);
    }

    let mut imported = 0usize;

    for (_handle, rows) in &all_groups {
        let first = &rows[0];

        let handle  = col(first, "Handle").unwrap_or_default();
        let title   = col(first, "Title").unwrap_or_else(|| handle.clone());
        let body    = col(first, "Body (HTML)").unwrap_or_default();
        let tags_raw = col(first, "Tags").unwrap_or_default();
        let published: bool = col(first, "Published")
            .map(|v| v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes"))
            .unwrap_or(true);
        let slug = handle.clone();
        let product_id = crate::models::generate_object_id();

        // Upsert product (using only known columns from the existing codebase)
        sqlx::query(
            r#"INSERT INTO cartanza_products
               (id, slug, title, description, published, created_at, updated_at)
               VALUES (?, ?, ?, ?, ?, NOW(), NOW())
               ON DUPLICATE KEY UPDATE
                title = VALUES(title), description = VALUES(description),
                published = VALUES(published), updated_at = NOW()"#
        )
        .bind(&product_id)
        .bind(&slug)
        .bind(&title)
        .bind(&body)
        .bind(published)
        .execute(pool)
        .await
        .ok();

        // Fetch the real product id (may differ after ON DUPLICATE KEY)
        let real_id_row = sqlx::query("SELECT id FROM cartanza_products WHERE slug = ? LIMIT 1")
            .bind(&slug)
            .fetch_optional(pool)
            .await?;
        let real_id: String = match real_id_row {
            Some(row) => {
                use sqlx::Row;
                row.try_get("id")?
            }
            None => continue, // shouldn't happen
        };

        // Tags
        for tag_val in tags_raw.split(',').map(|t| t.trim()).filter(|t| !t.is_empty()) {
            let existing = sqlx::query("SELECT id FROM cartanza_product_tags WHERE value = ? LIMIT 1")
                .bind(tag_val)
                .fetch_optional(pool)
                .await?;
            let tag_id: String = match existing {
                Some(row) => {
                    use sqlx::Row;
                    row.try_get("id")?
                }
                None => {
                    let tid = crate::models::generate_object_id();
                    sqlx::query("INSERT INTO cartanza_product_tags (id, value, created_at) VALUES (?, ?, NOW())")
                        .bind(&tid).bind(tag_val).execute(pool).await.ok();
                    tid
                }
            };
            sqlx::query("INSERT IGNORE INTO cartanza_product_product_tags (products_id, product_tags_id) VALUES (?, ?)")
                .bind(&real_id).bind(&tag_id).execute(pool).await.ok();
        }

        // Primary image
        if let Some(src) = col(first, "Image Src") {
            let pos: i32 = col(first, "Image Position").and_then(|v| v.parse().ok()).unwrap_or(1);
            let alt = col(first, "Image Alt Text").unwrap_or_default();
            let iid = crate::models::generate_object_id();
            sqlx::query("INSERT IGNORE INTO cartanza_product_images (id, products_id, src, alt, position, created_at) VALUES (?, ?, ?, ?, ?, NOW())")
                .bind(&iid).bind(&real_id).bind(&src).bind(&alt).bind(pos)
                .execute(pool).await.ok();
        }

        // Variants (all rows in the group)
        for vrow in rows {
            let price_raw: i32 = col(vrow, "Variant Price")
                .and_then(|v| v.parse::<f64>().ok())
                .map(|f| (f * 100.0) as i32).unwrap_or(0);
            let inv_qty: i32 = col(vrow, "Variant Inventory Qty").and_then(|v| v.parse().ok()).unwrap_or(0);
            let inv_policy = col(vrow, "Variant Inventory Policy").unwrap_or_else(|| "deny".to_string());
            let weight: i32 = col(vrow, "Variant Grams").and_then(|v| v.parse().ok()).unwrap_or(0);
            let weight_unit = col(vrow, "Variant Weight Unit").unwrap_or_else(|| "g".to_string());
            let requires_shipping: bool = col(vrow, "Variant Requires Shipping")
                .map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false);
            let taxable: bool = col(vrow, "Variant Taxable")
                .map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(true);
            let sku = col(vrow, "Variant SKU").unwrap_or_default();
            let barcode = col(vrow, "Variant Barcode").unwrap_or_default();

            // Resolve option_1_values_id
            let option1_val = col(vrow, "Option1 Value");
            let opt1_value_id: Option<String> = if let Some(ref oval) = option1_val {
                let opt_name = col(vrow, "Option1 Name").unwrap_or_else(|| "Option 1".to_string());
                let existing_opt = sqlx::query("SELECT id FROM cartanza_options WHERE products_id = ? AND name = ? LIMIT 1")
                    .bind(&real_id).bind(&opt_name)
                    .fetch_optional(pool).await?;
                let oid: String = match existing_opt {
                    Some(row) => { use sqlx::Row; row.try_get("id")? }
                    None => {
                        let oid = crate::models::generate_object_id();
                        sqlx::query("INSERT IGNORE INTO cartanza_options (id, products_id, name, position, created_at, updated_at) VALUES (?, ?, ?, 1, NOW(), NOW())")
                            .bind(&oid).bind(&real_id).bind(&opt_name).execute(pool).await.ok();
                        oid
                    }
                };
                let existing_val = sqlx::query("SELECT id FROM cartanza_option_values WHERE options_id = ? AND value = ? LIMIT 1")
                    .bind(&oid).bind(oval)
                    .fetch_optional(pool).await?;
                match existing_val {
                    Some(row) => { use sqlx::Row; Some(row.try_get("id")?) }
                    None => {
                        let ovid = crate::models::generate_object_id();
                        sqlx::query("INSERT IGNORE INTO cartanza_option_values (id, options_id, value, position, created_at, updated_at) VALUES (?, ?, ?, 1, NOW(), NOW())")
                            .bind(&ovid).bind(&oid).bind(oval).execute(pool).await.ok();
                        Some(ovid)
                    }
                }
            } else { None };

            let vid = crate::models::generate_object_id();
            sqlx::query(
                r#"INSERT INTO cartanza_variants
                   (id, products_id, sku, price, inventory_quantity, inventory_policy,
                    weight, weight_unit, requires_shipping, taxable, barcode,
                    option_1_values_id, option_2_values_id, option_3_values_id, created_at, updated_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW(), NOW())
                   ON DUPLICATE KEY UPDATE price = VALUES(price), inventory_quantity = VALUES(inventory_quantity), updated_at = NOW()"#
            )
            .bind(&vid).bind(&real_id).bind(&sku).bind(price_raw).bind(inv_qty)
            .bind(&inv_policy).bind(weight).bind(&weight_unit)
            .bind(requires_shipping).bind(taxable).bind(&barcode)
            .bind(&opt1_value_id)
            .bind(None::<String>)
            .bind(None::<String>)
            .execute(pool).await.ok();
        }

        imported += 1;
    }

    Ok(imported)
}

// ---------------------------------------------------------------------------
// Shopify CSV Export
// ---------------------------------------------------------------------------

/// Export all Cartanza products as a Shopify-compatible CSV.
/// Column layout mirrors CSVLoadService.exportProductMaps() from the Java service.
/// Uses the non-macro sqlx::query API to avoid compile-time schema validation.
pub async fn shopify_export_products(
    pool: &MySqlPool,
) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    use sqlx::Row;

    // Fetch products with basic fields we know exist
    let product_rows = sqlx::query(
        "SELECT id, slug, title, description FROM cartanza_products ORDER BY created_at ASC"
    )
    .fetch_all(pool)
    .await?;

    let headers = [
        "Handle","Title","Body (HTML)","Vendor","Type","Tags","Published",
        "Option1 Name","Option1 Value","Option2 Name","Option2 Value","Option3 Name","Option3 Value",
        "Variant SKU","Variant Grams","Variant Inventory Tracker","Variant Inventory Qty",
        "Variant Inventory Policy","Variant Fulfillment Service",
        "Variant Price","Variant Compare At Price","Variant Requires Shipping","Variant Taxable","Variant Barcode",
        "Image Src","Image Position","Image Alt Text",
        "Gift Card","SEO Title","SEO Description","Variant Image","Variant Weight Unit","Variant Tax Code","Cost per item",
    ];

    let mut wtr = csv::Writer::from_writer(vec![]);
    wtr.write_record(&headers)?;

    for prow in &product_rows {
        let p_id: String = prow.try_get("id")?;
        let handle: String = prow.try_get::<Option<String>, _>("slug")?.unwrap_or_default();
        let title: String  = prow.try_get::<Option<String>, _>("title")?.unwrap_or_default();
        let body: String   = prow.try_get::<Option<String>, _>("description")?.unwrap_or_default();

        // Tags
        let tag_rows = sqlx::query(
            "SELECT pt.value FROM cartanza_product_tags pt \
             JOIN cartanza_product_product_tags ppt ON ppt.product_tags_id = pt.id \
             WHERE ppt.products_id = ?"
        )
        .bind(&p_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();
        let tags_str: String = tag_rows.iter()
            .filter_map(|r| r.try_get::<Option<String>, _>("value").ok().flatten())
            .collect::<Vec<_>>().join(",");

        // Primary image
        let img_row = sqlx::query(
            "SELECT src, position, alt FROM cartanza_product_images WHERE products_id = ? ORDER BY position ASC LIMIT 1"
        )
        .bind(&p_id)
        .fetch_optional(pool)
        .await
        .unwrap_or(None);
        let img_src = img_row.as_ref()
            .and_then(|r| r.try_get::<Option<String>, _>("src").ok().flatten())
            .unwrap_or_default();
        let img_pos = img_row.as_ref()
            .and_then(|r| r.try_get::<Option<i32>, _>("position").ok().flatten())
            .map(|v| v.to_string())
            .unwrap_or_default();
        let img_alt = img_row.as_ref()
            .and_then(|r| r.try_get::<Option<String>, _>("alt").ok().flatten())
            .unwrap_or_default();

        // Options
        let opt_rows = sqlx::query(
            "SELECT id, name FROM cartanza_options WHERE products_id = ? ORDER BY position ASC LIMIT 3"
        )
        .bind(&p_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();
        let get_opt_name = |idx: usize| -> String {
            opt_rows.get(idx)
                .and_then(|r| r.try_get::<Option<String>, _>("name").ok().flatten())
                .unwrap_or_default()
        };
        let get_opt_id = |idx: usize| -> String {
            opt_rows.get(idx)
                .and_then(|r| r.try_get::<String, _>("id").ok())
                .unwrap_or_default()
        };
        let opt1_name = get_opt_name(0);
        let opt2_name = get_opt_name(1);
        let opt3_name = get_opt_name(2);
        let opt1_oid  = get_opt_id(0);
        let opt2_oid  = get_opt_id(1);
        let opt3_oid  = get_opt_id(2);

        // Variants
        let variant_rows = sqlx::query(
            r#"SELECT sku, price, inventory_quantity, inventory_policy,
                      weight, weight_unit, requires_shipping, taxable, barcode,
                      option_1_values_id, option_2_values_id, option_3_values_id
               FROM cartanza_variants WHERE products_id = ? ORDER BY created_at ASC"#
        )
        .bind(&p_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        // Helper to look up option value label by id
        async fn resolve_ov_value(pool: &MySqlPool, ovid: &str) -> String {
            sqlx::query("SELECT value FROM cartanza_option_values WHERE id = ? LIMIT 1")
                .bind(ovid)
                .fetch_optional(pool)
                .await
                .ok()
                .flatten()
                .and_then(|r: sqlx::mysql::MySqlRow| {
                    use sqlx::Row;
                    r.try_get::<Option<String>, _>("value").ok().flatten()
                })
                .unwrap_or_default()
        }

        if variant_rows.is_empty() {
            wtr.write_record(&[
                &handle, &title, &body, "", "", &tags_str, "true",
                &opt1_name, "", &opt2_name, "", &opt3_name, "",
                "", "", "", "", "deny", "manual",
                "0.00", "", "false", "true", "",
                &img_src, &img_pos, &img_alt,
                "false", "", "", "", "", "", "",
            ])?;
        } else {
            for (vi, vrow) in variant_rows.iter().enumerate() {
                let ov1: String = if !opt1_oid.is_empty() {
                    match vrow.try_get::<Option<String>, _>("option_1_values_id").ok().flatten() {
                        Some(id) => resolve_ov_value(pool, &id).await,
                        None => String::new(),
                    }
                } else { String::new() };

                let ov2: String = if !opt2_oid.is_empty() {
                    match vrow.try_get::<Option<String>, _>("option_2_values_id").ok().flatten() {
                        Some(id) => resolve_ov_value(pool, &id).await,
                        None => String::new(),
                    }
                } else { String::new() };

                let ov3: String = if !opt3_oid.is_empty() {
                    match vrow.try_get::<Option<String>, _>("option_3_values_id").ok().flatten() {
                        Some(id) => resolve_ov_value(pool, &id).await,
                        None => String::new(),
                    }
                } else { String::new() };

                let price: i32  = vrow.try_get::<Option<i32>, _>("price").ok().flatten().unwrap_or(0);
                let price_str   = format!("{:.2}", price as f64 / 100.0);
                let inv_qty_str = vrow.try_get::<Option<i32>, _>("inventory_quantity").ok().flatten()
                    .map(|v| v.to_string()).unwrap_or_default();
                let weight_str  = vrow.try_get::<Option<i32>, _>("weight").ok().flatten()
                    .map(|v| v.to_string()).unwrap_or_default();
                let req_ship: i8 = vrow.try_get::<Option<i8>, _>("requires_shipping").ok().flatten().unwrap_or(0);
                let req_ship_str = if req_ship != 0 { "true" } else { "false" };
                let taxable: i8 = vrow.try_get::<Option<i8>, _>("taxable").ok().flatten().unwrap_or(1);
                let taxable_str = if taxable != 0 { "true" } else { "false" };
                let sku         = vrow.try_get::<Option<String>, _>("sku").ok().flatten().unwrap_or_default();
                let barcode     = vrow.try_get::<Option<String>, _>("barcode").ok().flatten().unwrap_or_default();
                let inv_policy  = vrow.try_get::<Option<String>, _>("inventory_policy").ok().flatten().unwrap_or_else(|| "deny".to_string());
                let weight_unit = vrow.try_get::<Option<String>, _>("weight_unit").ok().flatten().unwrap_or_else(|| "g".to_string());

                // Product-level fields only on first variant row
                let (row_title, row_body, row_tags, row_pub,
                     row_img_src, row_img_pos, row_img_alt) = if vi == 0 {
                    (title.as_str(), body.as_str(), tags_str.as_str(), "true",
                     img_src.as_str(), img_pos.as_str(), img_alt.as_str())
                } else {
                    ("", "", "", "", "", "", "")
                };

                wtr.write_record(&[
                    &handle, row_title, row_body, "", "", row_tags, row_pub,
                    &opt1_name, &ov1, &opt2_name, &ov2, &opt3_name, &ov3,
                    &sku, &weight_str, "shopify", &inv_qty_str, &inv_policy, "manual",
                    &price_str, "", req_ship_str, taxable_str, &barcode,
                    row_img_src, row_img_pos, row_img_alt,
                    "false", "", "", "", &weight_unit, "", "",
                ])?;
            }
        }
    }

    let data = wtr.into_inner()?;
    Ok(String::from_utf8(data)?)
}

/// Programmatically initialize essential database records for a fresh installation.
/// Ensures standard integrations and their API keys exist.
pub async fn bootstrap_instance_data(pool: &sqlx::MySqlPool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Quick check: if the settings table already has a significant number of rows,
    // assume the database has already been bootstrapped and skip re-processing.
    let settings_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM settings")
        .fetch_one(pool)
        .await
        .unwrap_or(0);
    if settings_count > 100 {
        tracing::info!(
            "Settings table already contains {} rows — skipping bootstrap",
            settings_count
        );
        return Ok(());
    }

    // 1. Populate default settings if missing
    bootstrap_settings(pool).await?;

    // 2. Populate fixtures (roles, permissions, collections, etc.) if missing
    bootstrap_fixtures(pool).await?;

    let now = chrono::Utc::now().naive_utc();

    struct KeyDef {
        r#type: &'static str,
        role_name: Option<&'static str>,
    }

    struct IntegrationDef {
        name: &'static str,
        slug: &'static str,
        description: &'static str,
        r#type: &'static str,
        keys: Vec<KeyDef>,
    }

    let integrations = vec![
        IntegrationDef {
            name: "Ghost Internal Frontend",
            slug: "ghost-internal-frontend",
            description: "Internal integration for the Ghost frontend",
            r#type: "internal",
            keys: vec![
                KeyDef { r#type: "content", role_name: None },
                KeyDef { r#type: "admin", role_name: Some("Admin Integration") },
            ],
        },
        IntegrationDef {
            name: "Zapier",
            slug: "zapier",
            description: "Built-in integration for Zapier automation.",
            r#type: "builtin",
            keys: vec![
                KeyDef { r#type: "admin", role_name: Some("Admin Integration") },
            ],
        },
        IntegrationDef {
            name: "Ghost Explore",
            slug: "ghost-explore",
            description: "Used for the Ghost Explore directory services.",
            r#type: "internal",
            keys: vec![
                KeyDef { r#type: "admin", role_name: Some("Ghost Explore Integration") },
            ],
        },
        IntegrationDef {
            name: "Self-Serve Migration",
            slug: "self-serve-migration",
            description: "Used for internal migration tools.",
            r#type: "internal",
            keys: vec![
                KeyDef { r#type: "admin", role_name: Some("Self-Serve Migration Integration") },
            ],
        },
        IntegrationDef {
            name: "Ghost Backup",
            slug: "ghost-backup",
            description: "Internal key for database backup operations.",
            r#type: "internal",
            keys: vec![
                KeyDef { r#type: "admin", role_name: Some("DB Backup Integration") },
            ],
        },
        IntegrationDef {
            name: "Ghost Scheduler",
            slug: "ghost-scheduler",
            description: "Internal key used by the job scheduler to manage scheduled posts.",
            r#type: "internal",
            keys: vec![
                KeyDef { r#type: "admin", role_name: Some("Scheduler Integration") },
            ],
        },
        IntegrationDef {
            name: "Ghost Core Content API",
            slug: "ghost-core-content",
            description: "Internal content API access for administrative or core services.",
            r#type: "internal",
            keys: vec![
                KeyDef { r#type: "content", role_name: None },
            ],
        },
    ];

    for int_def in integrations {
        // 1. Ensure the integration exists
        let existing = sqlx::query("SELECT id FROM integrations WHERE slug = ?")
            .bind(int_def.slug)
            .fetch_optional(pool)
            .await?;

        let integration_id = if let Some(row) = existing {
            use sqlx::Row;
            row.try_get::<String, _>("id")?
        } else {
            let id = crate::models::generate_object_id();
            sqlx::query(
                "INSERT INTO integrations (id, name, slug, description, type, created_at, created_by) VALUES (?, ?, ?, ?, ?, ?, ?)"
            )
            .bind(&id)
            .bind(int_def.name)
            .bind(int_def.slug)
            .bind(int_def.description)
            .bind(int_def.r#type)
            .bind(now)
            .bind("1")
            .execute(pool)
            .await?;
            tracing::info!("Created integration: {}", int_def.name);
            id
        };

        // 2. Ensure API Keys exist for this integration
        for key_def in int_def.keys {
            let existing_key = sqlx::query("SELECT id FROM api_keys WHERE integration_id = ? AND type = ?")
                .bind(&integration_id)
                .bind(key_def.r#type)
                .fetch_optional(pool)
                .await?;

            if existing_key.is_none() {
                let role_id = if let Some(role_name) = key_def.role_name {
                    let role_row = sqlx::query("SELECT id FROM roles WHERE name = ?")
                        .bind(role_name)
                        .fetch_optional(pool)
                        .await?;
                    match role_row {
                        Some(row) => { use sqlx::Row; Some(row.get::<String, _>("id")) },
                        None => {
                            tracing::warn!("Role '{}' not found for integration '{}'", role_name, int_def.name);
                            None
                        }
                    }
                } else {
                    None
                };

                use rand::{thread_rng, RngCore};
                let secret_len = if key_def.r#type == "admin" { 32 } else { 13 };
                let mut secret = vec![0u8; secret_len];
                thread_rng().fill_bytes(&mut secret);
                let secret_hex = data_encoding::HEXLOWER.encode(&secret);
                let key_id = crate::models::generate_object_id();

                sqlx::query(
                    "INSERT INTO api_keys (id, type, secret, role_id, integration_id, created_at, created_by) VALUES (?, ?, ?, ?, ?, ?, ?)"
                )
                .bind(key_id)
                .bind(key_def.r#type)
                .bind(secret_hex)
                .bind(role_id)
                .bind(&integration_id)
                .bind(now)
                .bind("1")
                .execute(pool)
                .await?;
                tracing::info!("Generated default {} API key for {}", key_def.r#type, int_def.name);
            }
        }
    }

    Ok(())
}

/// Populates the settings table with default values from default-settings.json if empty.
pub async fn bootstrap_settings(pool: &sqlx::MySqlPool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let paths = [
        "src/shared/config/default-settings.json",
        "/app/config/default-settings.json",
        "config/default-settings.json",
    ];

    let mut default_settings_json = None;
    for path in paths {
        if let Ok(content) = std::fs::read_to_string(path) {
            default_settings_json = Some(content);
            break;
        }
    }

    let default_settings_json = default_settings_json.ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "default-settings.json not found in search paths")
    })?;
    let settings_data: Value = serde_json::from_str(&default_settings_json)?;

    let mut tx = pool.begin().await?;
    let now = Utc::now().naive_utc();

    if let Some(settings) = settings_data.as_object() {
        for (group_name, group_data) in settings {
            if let Some(items) = group_data.as_object() {
                for (key, item_data) in items {
                    if let Some(obj) = item_data.as_object() {
                        let value_json = obj.get("defaultValue").unwrap_or(&Value::Null);
                        
                        let value_str = if value_json.is_string() {
                            value_json.as_str().unwrap().to_string()
                        } else if value_json.is_null() {
                            "".to_string()
                        } else {
                            value_json.to_string()
                        };

                        let r_type = obj.get("type").and_then(|v| v.as_str()).unwrap_or("string");
                        let flags = obj.get("flags").and_then(|v| v.as_str()).unwrap_or("");
                        
                        sqlx::query(
                            "INSERT IGNORE INTO settings (id, `group`, `key`, `value`, `type`, `flags`, `created_at`, `created_by`) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
                        )
                        .bind(crate::models::generate_object_id())
                        .bind(group_name)
                        .bind(key)
                        .bind(value_str)
                        .bind(r_type)
                        .bind(flags)
                        .bind(now)
                        .bind("1")
                        .execute(&mut *tx).await?;
                    }
                }
            }
        }
    }

    tx.commit().await?;
    tracing::info!("Bootstrap processed default settings (inserted missing keys).");

    Ok(())
}

/// Populates various tables from fixtures.json if they are empty.
pub async fn bootstrap_fixtures(pool: &sqlx::MySqlPool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let paths = [
        "src/shared/config/fixtures.json",
        "/app/config/fixtures.json",
        "config/fixtures.json",
    ];

    let mut content = None;
    for path in paths {
        if let Ok(c) = std::fs::read_to_string(path) {
            content = Some(c);
            break;
        }
    }

    let content = match content {
        Some(c) => c,
        None => {
            tracing::error!("Failed to read fixtures.json from any search path");
            return Ok(());
        }
    };
    
    let fixtures: Value = match serde_json::from_str(&content) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!("Failedtoparsefixtures.json:{}",e);
            return Ok(());
        }
    };

    let mut tx = pool.begin().await?;
    sqlx::query("SET FOREIGN_KEY_CHECKS = 0").execute(&mut *tx).await?;

    // 1. Load Models entries if empty
    if let Some(models) = fixtures.get("models").and_then(|m| m.as_array()) {
        let mut sorted_models = models.clone();
        sorted_models.sort_by_key(|m| {
            match m.get("name").and_then(|n| n.as_str()) {
                Some("Role") => 0,
                Some("User") => 1,
                Some("Tag") => 2,
                Some("CartanzaProductVendor") => 3,
                Some("CartanzaProductType") => 4,
                Some("CartanzaOption") => 5,
                Some("CartanzaOptionValue") => 6,
                Some("CartanzaProduct") => 7,
                _ => 10,
            }
        });

        for model in sorted_models {
            let model_name = model.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let table_name = match model_name {
                "Role" => "roles",
                "User" => "users",
                "Tag" => "tags",
                "Permission" => "permissions",
                "Newsletter" => "newsletters",
                "Product" => "products",
                "Collection" => "collections",
                "Post" => "posts",
                "Integration" => "integrations",
                "Setting" => "settings",
                "CartanzaCountries" => "cartanza_countries",
                "CartanzaCurrencies" => "cartanza_currencies",
                "CartanzaRegions" => "cartanza_regions",
                "CartanzaProductVendor" => "cartanza_product_vendors",
                "CartanzaProductType" => "cartanza_product_types",
                "CartanzaOption" => "cartanza_options",
                "CartanzaOptionValue" => "cartanza_option_values",
                "CartanzaVariant" => "cartanza_variants",
                "CartanzaProduct" => "cartanza_products",
                "CartanzaCollection" => "cartanza_collections",
                "CartanzaProductImage" => "cartanza_product_images",
                "CartanzaCollectionProduct" => "cartanza_collection_products",
                "Label" => "labels",
                _ => continue,
            };

            let count_query = format!("SELECT COUNT(*) FROM `{}`", table_name);
            let count: i64 = sqlx::query_scalar(&count_query)
                .fetch_one(&mut *tx)
                .await
                .unwrap_or(0);

            if count > 0 {
                continue;
            }

            tracing::info!("Populatingtable`{}`fromfixtures...",table_name);

            if let Some(entries) = model.get("entries").and_then(|e| e.as_array()) {
                for (index, entry) in entries.iter().enumerate() {
                    if let Some(obj) = entry.as_object() {
                        let now = Utc::now().naive_utc();
                        let mut has_id = false;
                        let mut has_uuid = false;
                        let mut has_created_at = false;
                        let mut has_created_by = false;

                        let mut entry_data = obj.clone();

                        if model_name == "CartanzaRegions" {
                            if let Some(country_code_val) = entry_data.remove("country_code") {
                                if let Some(country_code) = country_code_val.as_str() {
                                    let country_id: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_countries WHERE code = ?")
                                        .bind(country_code)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(cid) = country_id {
                                        entry_data.insert("countries_id".to_string(), Value::String(cid));
                                    }
                                }
                            }
                        }

                        if model_name == "CartanzaOptionValue" {
                            if let Some(on_val) = entry_data.remove("option_name") {
                                if let Some(on) = on_val.as_str() {
                                    let oid: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_options WHERE name = ?")
                                        .bind(on)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(id) = oid {
                                        entry_data.insert("options_id".to_string(), Value::String(id));
                                    }
                                }
                            }
                        }

                        if model_name == "CartanzaProduct" {
                            if let Some(vt_val) = entry_data.remove("vendor_title") {
                                if let Some(vt) = vt_val.as_str() {
                                    let vid: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_product_vendors WHERE title = ?")
                                        .bind(vt)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(id) = vid {
                                        entry_data.insert("product_vendors_id".to_string(), Value::String(id));
                                    }
                                }
                            }
                            if let Some(tt_val) = entry_data.remove("type_title") {
                                if let Some(tt) = tt_val.as_str() {
                                    let tid: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_product_types WHERE title = ?")
                                        .bind(tt)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(id) = tid {
                                        entry_data.insert("product_types_id".to_string(), Value::String(id));
                                    }
                                }
                            }
                            // Also optionally handle option_1_id if option_1_name is provided
                            if let Some(on_val) = entry_data.remove("option_1_name") {
                                if let Some(on) = on_val.as_str() {
                                    let oid: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_options WHERE name = ?")
                                        .bind(on)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(id) = oid {
                                        entry_data.insert("option_1_id".to_string(), Value::String(id));
                                    }
                                }
                            }
                        }

                        if model_name == "CartanzaVariant" {
                            if let Some(ps_val) = entry_data.remove("product_slug") {
                                if let Some(ps) = ps_val.as_str() {
                                    let pid: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_products WHERE slug = ?")
                                        .bind(ps)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(id) = pid {
                                        entry_data.insert("products_id".to_string(), Value::String(id));
                                    }
                                }
                            }
                            if let Some(ov_val) = entry_data.remove("option_1_value") {
                                if let Some(ov) = ov_val.as_str() {
                                    let ovid: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_option_values WHERE value = ?")
                                        .bind(ov)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(id) = ovid {
                                        entry_data.insert("option_1_values_id".to_string(), Value::String(id));
                                    }
                                }
                            }
                        }

                        if model_name == "CartanzaProductImage" {
                            if let Some(ps_val) = entry_data.remove("product_slug") {
                                if let Some(ps) = ps_val.as_str() {
                                    let pid: Option<String> = sqlx::query_scalar("SELECT id FROM cartanza_products WHERE slug = ?")
                                        .bind(ps)
                                        .fetch_optional(&mut *tx).await?;
                                    if let Some(id) = pid {
                                        entry_data.insert("products_id".to_string(), Value::String(id));
                                    }
                                }
                            }
                        }

                        if model_name == "Post" && !entry_data.contains_key("published_at"){
                            let published_dt = now + chrono::Duration::seconds(index as i64);
                            entry_data.insert("published_at".to_string(), Value::String(published_dt.format("%Y-%m-%d %H:%M:%S").to_string()));
                        }

                        let mut columns = Vec::new();
                        let mut placeholders = Vec::new();
                        let mut values = Vec::new();

                        for (key, val) in &entry_data {
                            if key == "roles" && model_name == "User" { continue; }
                            if key == "permissions" && model_name == "Role" { continue; }
                            if key == "api_keys" && model_name == "Integration" { continue; }

                            if key == "id" { has_id = true; }
                            if key == "uuid" { has_uuid = true; }
                            if key == "created_at" { has_created_at = true; }
                            if key == "created_by" { has_created_by = true; }

                            columns.push(format!("`{}`",key));
                            placeholders.push("?");
                            
                            let sql_val = if val.is_string() {
                                val.as_str().unwrap().to_string()
                            } else if val.is_null() {
                                "".to_string()
                            } else if val.is_boolean() {
                                if val.as_bool().unwrap_or(false) { "1".to_string() } else { "0".to_string() }
                            } else {
                                val.to_string()
                            };
                            values.push(sql_val);
                        }

                        if !has_id{
                            columns.push("`id`".to_string());
                            placeholders.push("?");
                            values.push(crate::models::generate_object_id());
                        }
                        if !has_created_at && model_name != "CartanzaCountries" && model_name != "CartanzaRegions" {
                            columns.push("`created_at`".to_string());
                            placeholders.push("?");
                            values.push(now.format("%Y-%m-%d %H:%M:%S").to_string());
                        }
                        if !has_created_by && ["User", "Post", "Role", "Permission", "Integration", "Label", "Tag"].contains(&model_name) {
                            columns.push("`created_by`".to_string());
                            placeholders.push("?");
                            values.push("1".to_string());
                        }
                        if !has_uuid && ["Newsletter", "Post", "Email"].contains(&model_name) {
                            columns.push("`uuid`".to_string());
                            placeholders.push("?");
                            values.push(uuid::Uuid::new_v4().to_string());
                        }

                        let insert_query = format!(
                            "INSERT INTO `{}` ({}) VALUES ({})",
                            table_name,
                            columns.join(", "),
                            placeholders.join(", ")
                        );

                        let mut q = sqlx::query(&insert_query);
                        for v in values {
                            q = q.bind(v);
                        }
                        q.execute(&mut *tx).await?;
                    }
                }
            }
        }
    }

    if let Some(relations) = fixtures.get("relations").and_then(|r| r.as_array()) {
        for rel in relations {
            let from_model = rel.get("from").and_then(|f| f.get("model")).and_then(|m| m.as_str());
            let to_model = rel.get("to").and_then(|t| t.get("model")).and_then(|m| m.as_str());
            let relation_name = rel.get("from").and_then(|f| f.get("relation")).and_then(|r| r.as_str());
            
            let junction_table = match (from_model, to_model, relation_name) {
                (Some("Role"), Some("Permission"), Some("permissions")) => "permissions_roles",
                (Some("User"), Some("Role"), Some("roles")) => "roles_users",
                (Some("Post"), Some("Tag"), Some("tags")) => "posts_tags",
                (Some("Post"), Some("User"), Some("authors")) => "posts_authors",
                (Some("CartanzaCollection"), Some("CartanzaProduct"), Some("products")) => "cartanza_collection_products",
                _ => continue,
            };

            let jcount: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM `{}`", junction_table))
                .fetch_one(&mut *tx).await.unwrap_or(0);
            if jcount > 0 { continue; }

            tracing::info!("Populatingjunction`{}`fromfixtures...",junction_table);

            if let Some(entries) = rel.get("entries").and_then(|e| e.as_object()) {
                let from_match = rel.get("from").and_then(|f| f.get("match")).and_then(|m| m.as_str()).unwrap_or("id");
                let to_match = rel.get("to").and_then(|t| t.get("match"));
                
                let from_table = match from_model {
                    Some("Role") => "roles", Some("User") => "users", Some("Post") => "posts", Some("CartanzaCollection") => "cartanza_collections", _ => continue
                };
                let to_table = match to_model {
                    Some("Permission") => "permissions", Some("Role") => "roles", Some("Tag") => "tags", Some("CartanzaProduct") => "cartanza_products", _ => continue
                };

                for (from_val, to_vals_raw) in entries {
                    let from_id: Option<String> = sqlx::query_scalar(&format!("SELECT id FROM `{}` WHERE `{}` = ?",from_table,from_match))
                        .bind(from_val).fetch_optional(&mut *tx).await?;
                    
                    if let Some(fid) = from_id {
                        let mut target_ids = Vec::new();
                        
                        if junction_table == "permissions_roles" {
                            if let Some(mapping) = to_vals_raw.as_object() {
                                for (obj_type, acts) in mapping {
                                    if acts.as_str() == Some("all") {
                                        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM permissions WHERE object_type = ?")
                                            .bind(obj_type).fetch_all(&mut *tx).await?;
                                        target_ids.extend(ids);
                                    } else if let Some(arr) = acts.as_array() {
                                        for a in arr {
                                            if let Some(as_str) = a.as_str() {
                                                let pid: Option<String> = sqlx::query_scalar("SELECT id FROM permissions WHERE object_type = ? AND action_type = ?")
                                                    .bind(obj_type).bind(as_str).fetch_optional(&mut *tx).await?;
                                                if let Some(p) = pid { target_ids.push(p); }
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            let mut to_vals = Vec::new();
                            if let Some(arr) = to_vals_raw.as_array() {
                                for v in arr { if let Some(v_str) = v.as_str() { to_vals.push(v_str.to_string()); } }
                            } else if let Some(v_str) = to_vals_raw.as_str() {
                                to_vals.push(v_str.to_string());
                            }

                            let to_match_col = to_match.and_then(|m| m.as_str()).unwrap_or("id");
                            for v in &to_vals {
                                let tid: Option<String> = sqlx::query_scalar(&format!("SELECT id FROM `{}` WHERE `{}` = ?",to_table,to_match_col))
                                    .bind(v).fetch_optional(&mut *tx).await?;
                                if let Some(t) = tid { target_ids.push(t); }
                            }
                        }

                        let from_col = match from_model { Some("Role") => "role_id", Some("User") => "user_id", Some("Post") => "post_id", Some("CartanzaCollection") => "collections_id", _ => "from_id" };
                        let to_col = match to_model { Some("Permission") => "permission_id", Some("Role") => "role_id", Some("Tag") => "tag_id", Some("CartanzaProduct") => "products_id", Some("User") => if junction_table == "posts_authors" { "author_id" } else { "user_id" }, _ => "to_id" };
                        
                        for tid in target_ids {
                            sqlx::query(&format!("INSERT IGNORE INTO `{}` (id, `{}`, `{}`) VALUES (?, ?, ?)", junction_table, from_col, to_col))
                                .bind(crate::models::generate_object_id())
                                .bind(&fid)
                                .bind(tid)
                                .execute(&mut *tx).await?;
                        }
                    }
                }
            }
        }
    }

    sqlx::query("SET FOREIGN_KEY_CHECKS = 1").execute(&mut *tx).await?;
    tx.commit().await?;
    tracing::info!("Successfullypopulatedfixtures.");

    Ok(())
}
