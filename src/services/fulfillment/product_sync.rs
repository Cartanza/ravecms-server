use sqlx::mysql::MySqlPool;
use anyhow::Result;
use crate::services::fulfillment::{PodProduct, ProviderKind};
use crate::models::generate_object_id;

pub async fn sync_pod_product(
    pool: &MySqlPool,
    pod_product: PodProduct,
    provider: ProviderKind,
) -> Result<String> {
    let mut tx = pool.begin().await?;

    tracing::info!("Syncing product {} (External ID: {})", pod_product.title, pod_product.external_id);

    // 1. Check if the product already exists
    let existing_product = sqlx::query!(
        "SELECT id, option_1_id, option_2_id, option_3_id FROM cartanza_products WHERE pod_external_product_id = ? AND pod_provider = ?",
        pod_product.external_id,
        provider.as_str()
    ).fetch_optional(&mut *tx).await?;

    let product_id = if let Some(ref p) = existing_product {
        p.id.clone()
    } else {
        generate_object_id()
    };

    let slug = pod_product.title.to_lowercase()
        .replace(' ', "-")
        .replace(|c: char| !c.is_alphanumeric() && c != '-', "");

    // 0. Ensure default type and vendor exist
    sqlx::query!("INSERT IGNORE INTO cartanza_product_types (id, title, created_at) VALUES ('default', 'Default', NOW())").execute(&mut *tx).await?;
    sqlx::query!("INSERT IGNORE INTO cartanza_product_vendors (id, title, created_at) VALUES ('default', 'Default', NOW())").execute(&mut *tx).await?;

    if existing_product.is_some() {
        // 2. Update existing product
        sqlx::query!(
            r#"
            UPDATE cartanza_products SET
                slug = ?, title = ?, description = ?,
                pod_blueprint_id = ?, pod_print_provider_id = ?,
                pod_synced_at = NOW()
            WHERE id = ?
            "#,
            slug, pod_product.title, pod_product.description,
            pod_product.blueprint_id, pod_product.print_provider_id,
            product_id
        )
        .execute(&mut *tx)
        .await?;
    } else {
        // 2. Insert fresh product
        sqlx::query!(
            r#"
            INSERT INTO cartanza_products (
                id, slug, title, description, created_at, published_at, 
                product_types_id, product_vendors_id, gift_card, event,
                pod_provider, pod_external_product_id, pod_blueprint_id, pod_print_provider_id,
                pod_synced_at
            ) VALUES (?, ?, ?, ?, NOW(), NOW(), 'default', 'default', 0, 0, ?, ?, ?, ?, NOW())
            "#,
            product_id, slug, pod_product.title, pod_product.description,
            provider.as_str(), pod_product.external_id, pod_product.blueprint_id, pod_product.print_provider_id
        )
        .execute(&mut *tx)
        .await?;
    }

    tracing::info!("DEBUG: Syncing product_id: '{}'", product_id);

    // 3. Handle Options
    let mut option_ids = vec![
        existing_product.as_ref().and_then(|p| p.option_1_id.clone()),
        existing_product.as_ref().and_then(|p| p.option_2_id.clone()),
        existing_product.as_ref().and_then(|p| p.option_3_id.clone()),
    ];

    let mut option_value_map = std::collections::HashMap::new(); // (option_index, value_name) -> value_id

    // Update or insert options up to 3
    for opt_idx in 0..3 {
        if opt_idx < pod_product.options.len() {
            let opt = &pod_product.options[opt_idx];
            let oid = if let Some(ref oid) = option_ids[opt_idx] {
                // Update existing option
                sqlx::query!(
                    "UPDATE cartanza_options SET name = ?, position = ? WHERE id = ?",
                    opt.name, opt_idx as i32, oid
                )
                .execute(&mut *tx)
                .await?;
                oid.clone()
            } else {
                // Insert new option
                let new_oid = generate_object_id();
                sqlx::query!(
                    "INSERT INTO cartanza_options (id, name, position, created_at) VALUES (?, ?, ?, NOW())",
                    new_oid, opt.name, opt_idx as i32
                )
                .execute(&mut *tx)
                .await?;
                option_ids[opt_idx] = Some(new_oid.clone());
                new_oid
            };

            // Sync option values for this option
            for val in &opt.values {
                let existing_val = sqlx::query!(
                    "SELECT id FROM cartanza_option_values WHERE options_id = ? AND value = ?",
                    oid, val
                )
                .fetch_optional(&mut *tx)
                .await?;

                let vid = if let Some(row) = existing_val {
                    row.id
                } else {
                    let new_vid = generate_object_id();
                    sqlx::query!(
                        "INSERT INTO cartanza_option_values (id, options_id, value, created_at) VALUES (?, ?, ?, NOW())",
                        new_vid, oid, val
                    )
                    .execute(&mut *tx)
                    .await?;
                    new_vid
                };
                option_value_map.insert((opt_idx, val.clone()), vid);
            }
        } else {
            // Synced product has fewer options, set the corresponding option column to NULL
            option_ids[opt_idx] = None;
        }
    }

    // Update product with option IDs
    sqlx::query!(
        "UPDATE cartanza_products SET option_1_id = ?, option_2_id = ?, option_3_id = ? WHERE id = ?",
        option_ids.get(0).and_then(|o| o.as_deref()),
        option_ids.get(1).and_then(|o| o.as_deref()),
        option_ids.get(2).and_then(|o| o.as_deref()),
        product_id
    ).execute(&mut *tx).await?;

    // 4. Handle Variants
    // Instead of deleting all variants, we upsert new/existing ones, and handle orphans.
    let mut active_variant_ids = Vec::new();

    for variant in &pod_product.variants {
        let v1 = variant.option_values.get(0).and_then(|val| option_value_map.get(&(0, val.clone())).cloned());
        let v2 = variant.option_values.get(1).and_then(|val| option_value_map.get(&(1, val.clone())).cloned());
        let v3 = variant.option_values.get(2).and_then(|val| option_value_map.get(&(2, val.clone())).cloned());

        let existing_variant = sqlx::query!(
            "SELECT id FROM cartanza_variants WHERE pod_external_variant_id = ? AND products_id = ?",
            variant.external_id,
            product_id
        )
        .fetch_optional(&mut *tx)
        .await?;

        let vid = if let Some(row) = existing_variant {
            let row_id = row.id.clone();
            tracing::info!("DEBUG: Updating variant '{}' for product '{}' (SKU: {:?})", row_id, product_id, variant.sku);
            sqlx::query!(
                r#"
                UPDATE cartanza_variants SET
                    sku = ?, price = ?, cost_per_item = ?, 
                    inventory_quantity = ?, weight = ?,
                    option_1_values_id = ?, option_2_values_id = ?, option_3_values_id = ?,
                    fullfillment_service = ?, weight_unit = ?, image_src = ?
                WHERE id = ?
                "#,
                variant.sku, variant.price, variant.cost,
                if variant.is_available { 999 } else { 0 },
                variant.weight_grams,
                v1, v2, v3,
                provider.as_str(),
                variant.weight_unit,
                variant.image_src,
                row_id
            )
            .execute(&mut *tx)
            .await?;
            row_id
        } else {
            let new_vid = generate_object_id();
            tracing::info!("DEBUG: Inserting variant '{}' for product '{}' (SKU: {:?})", new_vid, product_id, variant.sku);
            sqlx::query!(
                r#"
                INSERT INTO cartanza_variants (
                    id, products_id, sku, price, cost_per_item, 
                    inventory_quantity, weight,
                    option_1_values_id, option_2_values_id, option_3_values_id,
                    pod_external_variant_id, fullfillment_service, weight_unit,
                    image_src, created_at, taxable, requires_shipping
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW(), 1, 1)
                "#,
                new_vid, product_id, variant.sku, variant.price, variant.cost, 
                if variant.is_available { 999 } else { 0 },
                variant.weight_grams,
                v1, v2, v3,
                variant.external_id,
                provider.as_str(),
                variant.weight_unit,
                variant.image_src
            )
            .execute(&mut *tx)
            .await?;
            new_vid
        };

        active_variant_ids.push(vid);
    }

    // Identify variants in DB that are no longer returned by the provider
    let db_variants = sqlx::query!(
        "SELECT id FROM cartanza_variants WHERE products_id = ?",
        product_id
    )
    .fetch_all(&mut *tx)
    .await?;

    for db_var in db_variants {
        if !active_variant_ids.contains(&db_var.id) {
            // Delete cart items for discontinued variant to prevent checkout errors
            sqlx::query!("DELETE FROM cartanza_cart_items WHERE variants_id = ?", db_var.id)
                .execute(&mut *tx)
                .await?;

            // Check if there are any order items referencing this variant
            let order_count = sqlx::query!(
                "SELECT COUNT(*) as count FROM cartanza_order_items WHERE variants_id = ?",
                db_var.id
            )
            .fetch_one(&mut *tx)
            .await?;

            if order_count.count > 0 {
                tracing::info!("Variant {} is referenced by order items. Marking as unavailable (inventory=0) instead of deleting.", db_var.id);
                sqlx::query!(
                    "UPDATE cartanza_variants SET inventory_quantity = 0 WHERE id = ?",
                    db_var.id
                )
                .execute(&mut *tx)
                .await?;
            } else {
                sqlx::query!("DELETE FROM cartanza_variants WHERE id = ?", db_var.id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }

    // Clean up orphaned option values / options if possible
    for oid in option_ids.iter().flatten() {
        let opt_vals = sqlx::query!(
            "SELECT id FROM cartanza_option_values WHERE options_id = ?",
            oid
        )
        .fetch_all(&mut *tx)
        .await?;

        for val in opt_vals {
            // Check if any variant is still referencing this option value
            let variant_count = sqlx::query!(
                "SELECT COUNT(*) as count FROM cartanza_variants WHERE option_1_values_id = ? OR option_2_values_id = ? OR option_3_values_id = ?",
                val.id, val.id, val.id
            )
            .fetch_one(&mut *tx)
            .await?;

            if variant_count.count == 0 {
                let _ = sqlx::query!("DELETE FROM cartanza_option_values WHERE id = ?", val.id)
                    .execute(&mut *tx)
                    .await;
            }
        }
    }

    // If an option ID was removed (fewer options), try to delete the option itself (which cascades to values)
    if let Some(ref p) = existing_product {
        let old_oids = vec![p.option_1_id.clone(), p.option_2_id.clone(), p.option_3_id.clone()];
        for old_oid in old_oids.into_iter().flatten() {
            if !option_ids.contains(&Some(old_oid.clone())) {
                // Check if any product is still referencing this option
                let product_count = sqlx::query!(
                    "SELECT COUNT(*) as count FROM cartanza_products WHERE option_1_id = ? OR option_2_id = ? OR option_3_id = ?",
                    old_oid, old_oid, old_oid
                )
                .fetch_one(&mut *tx)
                .await?;

                if product_count.count == 0 {
                    let _ = sqlx::query!("DELETE FROM cartanza_options WHERE id = ?", old_oid)
                        .execute(&mut *tx)
                        .await;
                }
            }
        }
    }

    // 5. Handle Images
    sqlx::query!("DELETE FROM cartanza_product_images WHERE products_id = ?", product_id).execute(&mut *tx).await?;
    let mut position_counter = 1;
    for img in &pod_product.images {
        let img_id = generate_object_id();
        let featured: i8 = if img.is_default { 1 } else { 0 };
        let position = if img.is_default {
            Some(0)
        } else {
            let parsed = img.position.parse::<i32>().ok().map(|p| if p <= 0 { p + 1 } else { p });
            if let Some(pos) = parsed {
                Some(pos)
            } else {
                let pos = position_counter;
                position_counter += 1;
                Some(pos)
            }
        };
        sqlx::query!(
            "INSERT INTO cartanza_product_images (id, products_id, src, position, featured, created_at) VALUES (?, ?, ?, ?, ?, NOW())",
            img_id, product_id, img.src, position, featured
        )
        .execute(&mut *tx)
        .await?;
    }

    // 6. Handle Tags
    sqlx::query!("DELETE FROM cartanza_product_product_tags WHERE products_id = ?", product_id)
        .execute(&mut *tx)
        .await?;

    for tag_name in &pod_product.tags {
        let existing_tag = sqlx::query!("SELECT id FROM cartanza_product_tags WHERE value = ?", tag_name)
            .fetch_optional(&mut *tx)
            .await?;
        
        let tid = if let Some(row) = existing_tag {
            row.id
        } else {
            let new_tid = generate_object_id();
            sqlx::query!("INSERT INTO cartanza_product_tags (id, value, created_at) VALUES (?, ?, NOW())", 
                new_tid, tag_name
            ).execute(&mut *tx).await?;
            new_tid
        };

        let link_id = generate_object_id();
        sqlx::query!(
            "INSERT IGNORE INTO cartanza_product_product_tags (id, products_id, product_tags_id, created_at) VALUES (?, ?, ?, NOW())",
            link_id, product_id, tid
        )
        .execute(&mut *tx)
        .await?;
    }

    // 7. Automatic Collections Sync
    let mut collection_names_and_slugs = Vec::new();
    
    // Provider collection (Printify/Printful/Gelato)
    let provider_title = match provider {
        ProviderKind::Printify => "Printify",
        ProviderKind::Printful => "Printful",
        ProviderKind::Gelato => "Gelato",
    };
    let provider_slug = provider_title.to_lowercase();
    collection_names_and_slugs.push((provider_title.to_string(), provider_slug));
    
    // Tag-based collections
    for tag in &pod_product.tags {
        let trimmed = tag.trim();
        if !trimmed.is_empty() {
            let title = trimmed.split_whitespace()
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        None => String::new(),
                        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str().to_lowercase().as_str(),
                    }
                })
                .collect::<Vec<String>>()
                .join(" ");
            let slug = title.to_lowercase()
                .replace(' ', "-")
                .replace(|c: char| !c.is_alphanumeric() && c != '-', "");
            if !slug.is_empty() {
                collection_names_and_slugs.push((title, slug));
            }
        }
    }

    let default_image = pod_product.images.first().map(|img| img.src.as_str()).unwrap_or("");

    for (col_title, col_slug) in collection_names_and_slugs {
        // Find existing collection by slug
        let existing_collection = sqlx::query!(
            "SELECT id FROM cartanza_collections WHERE slug = ?",
            col_slug
        )
        .fetch_optional(&mut *tx)
        .await?;

        let col_id = if let Some(col) = existing_collection {
            col.id
        } else {
            let new_col_id = generate_object_id();
            sqlx::query!(
                r#"
                INSERT INTO cartanza_collections (id, slug, title, description, image_src, created_at, published_at)
                VALUES (?, ?, ?, ?, ?, NOW(), NOW())
                "#,
                new_col_id,
                col_slug,
                col_title,
                format!("Automatically created collection for {}", col_title),
                default_image
            )
            .execute(&mut *tx)
            .await?;
            new_col_id
        };

        // Check if product is already associated with this collection
        let existing_assoc = sqlx::query!(
            "SELECT id FROM cartanza_collection_products WHERE collections_id = ? AND products_id = ?",
            col_id,
            product_id
        )
        .fetch_optional(&mut *tx)
        .await?;

        if existing_assoc.is_none() {
            let pos_row = sqlx::query!(
                "SELECT MAX(position) as max_pos FROM cartanza_collection_products WHERE collections_id = ?",
                col_id
            )
            .fetch_one(&mut *tx)
            .await?;
            let next_pos = pos_row.max_pos.map(|m| m + 1).unwrap_or(0);

            let cp_id = generate_object_id();
            sqlx::query!(
                "INSERT INTO cartanza_collection_products (id, collections_id, products_id, position, created_at) VALUES (?, ?, ?, ?, NOW())",
                cp_id,
                col_id,
                product_id,
                next_pos
            )
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;
    Ok(product_id)
}
