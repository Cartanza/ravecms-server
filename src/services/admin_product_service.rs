use sqlx::mysql::MySqlPool;
use serde::{Serialize, Deserialize};
use serde_json::json;
use axum_extra::extract::Multipart;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct AdminProduct {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    pub gift_card: i8,
    pub event: i8,
    pub product_types_id: Option<String>,
    pub product_vendors_id: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub published_at: Option<chrono::NaiveDateTime>,
}

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct AdminProductDetail {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    pub gift_card: i8,
    pub event: i8,
    pub seotitle: Option<String>,
    pub seodescription: Option<String>,
    pub template: Option<String>,
    pub product_types_id: String,
    pub product_vendors_id: String,
    pub option_1_id: Option<String>,
    pub option_2_id: Option<String>,
    pub option_3_id: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub published_at: Option<chrono::NaiveDateTime>,
}

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct AdminOption {
    pub id: String,
    pub name: String,
    pub position: Option<i32>,
}

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct AdminOptionValue {
    pub id: String,
    pub options_id: String,
    pub value: String,
}

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct ProductType {
    pub id: String,
    pub title: String,
}

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct ProductVendor {
    pub id: String,
    pub title: String,
}

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct AdminVariant {
    pub id: String,
    pub products_id: String,
    pub option_1_values_id: Option<String>,
    pub option_2_values_id: Option<String>,
    pub option_3_values_id: Option<String>,
    pub price: i32,
    pub compare_at_price: Option<i32>,
    pub inventory_quantity: i32,
    pub sku: Option<String>,
    pub weight: i32,
    pub weight_unit: Option<String>,
    pub taxable: i8,
    pub requires_shipping: i8,
    pub digital: i8,
    pub barcode: Option<String>,
    pub created_at: chrono::NaiveDateTime,
    pub starts_at: Option<chrono::NaiveDateTime>,
    pub ends_at: Option<chrono::NaiveDateTime>,
    pub location: Option<String>,
    pub cost_per_item: Option<i32>,
    pub image_src: Option<String>,
    pub image_alt: Option<String>,
    pub image_height: Option<i32>,
    pub image_width: Option<i32>,
    pub download_url: Option<String>,
    pub download_limit: Option<i32>,
}

#[derive(sqlx::FromRow, Serialize, Clone, Debug)]
pub struct AdminProductImage {
    pub id: String,
    pub products_id: String,
    pub alt: Option<String>,
    pub src: String,
    pub height: Option<i32>,
    pub width: Option<i32>,
    pub featured: i8,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AdminVariantJson {
    pub id: String,
    pub price: i32,
    pub compare_at_price: Option<i32>,
    pub inventory_quantity: i32,
    pub sku: Option<String>,
    pub weight: i32,
    pub taxable: i8,
    pub requires_shipping: i8,
    pub digital: i8,
    pub barcode: Option<String>,
    pub option_1_values_id: Option<String>,
    pub option_2_values_id: Option<String>,
    pub option_3_values_id: Option<String>,
    pub cost_per_item: Option<i32>,
    pub download_url: Option<String>,
    pub download_limit: Option<i32>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AdminOptionJson {
    pub id: String,
    pub name: String,
    pub position: Option<i32>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AdminOptionValueJson {
    pub id: String,
    pub options_id: String,
    pub value: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ProductJsonData {
    pub title: Option<String>,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub seotitle: Option<String>,
    pub seodescription: Option<String>,
    pub template: Option<String>,
    pub published_at: Option<String>,
    pub product_types_id: Option<String>,
    pub product_types_title: Option<String>,
    pub product_vendors_id: Option<String>,
    pub product_vendors_title: Option<String>,
    pub event: Option<String>,
    pub gift_card: Option<String>,
    pub variants: Vec<AdminVariantJson>,
    pub options: Vec<AdminOptionJson>,
    pub option_values: Vec<AdminOptionValueJson>,
    pub product_tags: Option<Vec<String>>,
}

pub struct AdminProductService {
    db: MySqlPool,
}

impl AdminProductService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_products(
        &self,
        limit: u32,
        offset: u32,
        search: Option<&str>,
        sort_by: Option<&str>,
        sort_dir: Option<&str>,
    ) -> Result<Vec<AdminProduct>, sqlx::Error> {
        let raw_search = search.unwrap_or("").trim();
        let has_search = !raw_search.is_empty();
        let like_pattern = format!(
            "%{}%",
            raw_search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
        );

        let search_clause = if has_search {
            "WHERE title LIKE ?"
        } else {
            ""
        };

        let direction = match sort_dir.unwrap_or("").to_lowercase().as_str() {
            "asc" => "ASC",
            _ => "DESC",
        };

        let order_clause = match sort_by.unwrap_or("").to_lowercase().as_str() {
            "title" | "name" => format!("ORDER BY title {}", direction),
            "type" => format!("ORDER BY event {}, gift_card {}", direction, direction),
            "status" => format!("ORDER BY published_at {}", direction),
            "created" | "created_at" => format!("ORDER BY created_at {}", direction),
            _ => "ORDER BY created_at DESC".to_string(),
        };

        let query = format!(
            r#"
            SELECT id, slug, title, description, gift_card, event, product_types_id, product_vendors_id, created_at, published_at
            FROM cartanza_products
            {}
            {}
            LIMIT ? OFFSET ?
            "#,
            search_clause,
            order_clause
        );

        let mut q = sqlx::query_as::<_, AdminProduct>(&query);
        if has_search {
            q = q.bind(&like_pattern);
        }
        q.bind(limit)
            .bind(offset)
            .fetch_all(&self.db)
            .await
    }

    pub async fn get_products_total(&self, search: Option<&str>) -> Result<u32, sqlx::Error> {
        let raw_search = search.unwrap_or("").trim();
        let has_search = !raw_search.is_empty();
        let like_pattern = format!(
            "%{}%",
            raw_search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
        );

        let search_clause = if has_search {
            "WHERE title LIKE ?"
        } else {
            ""
        };

        let query = format!(
            "SELECT COUNT(*) as count FROM cartanza_products {}",
            search_clause
        );

        #[derive(serde::Deserialize, sqlx::FromRow)]
        struct TotalCount { count: i64 }

        let mut q = sqlx::query_as::<_, TotalCount>(&query);
        if has_search {
            q = q.bind(&like_pattern);
        }
        let total_count = q
            .fetch_one(&self.db)
            .await?
            .count as u32;

        Ok(total_count)
    }

    pub async fn get_product(&self, id: &str) -> Result<Option<AdminProductDetail>, sqlx::Error> {
        sqlx::query_as!(
            AdminProductDetail,
            r#"
            SELECT id as "id!", slug as "slug!", title as "title!", description, gift_card as "gift_card!", event as "event!", 
                   seotitle, seodescription, template, product_types_id as "product_types_id!", product_vendors_id as "product_vendors_id!",
                   option_1_id, option_2_id, option_3_id, created_at as "created_at!", published_at
            FROM cartanza_products
            WHERE id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_product_types(&self) -> Result<Vec<ProductType>, sqlx::Error> {
        sqlx::query_as!(
            ProductType,
            r#"
            SELECT id as "id!", title as "title!"
            FROM cartanza_product_types
            ORDER BY title ASC
            "#
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_product_vendors(&self) -> Result<Vec<ProductVendor>, sqlx::Error> {
        sqlx::query_as!(
            ProductVendor,
            r#"
            SELECT id as "id!", title as "title!"
            FROM cartanza_product_vendors
            ORDER BY title ASC
            "#
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_variants(&self, product_id: &str) -> Result<Vec<AdminVariant>, sqlx::Error> {
        sqlx::query_as!(
            AdminVariant,
            r#"
            SELECT id as "id!", products_id as "products_id!", option_1_values_id, option_2_values_id, option_3_values_id,
                   price as "price!", compare_at_price, cost_per_item, inventory_quantity as "inventory_quantity!", sku, 
                   weight as "weight!", weight_unit, taxable as "taxable!", requires_shipping as "requires_shipping!", 
                   digital as "digital!", barcode, created_at as "created_at!", starts_at, ends_at, location,
                   image_src, image_alt, image_height, image_width, download_url, download_limit
            FROM cartanza_variants
            WHERE products_id = ?
            ORDER BY created_at ASC
            "#,
            product_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_product_images(&self, product_id: &str) -> Result<Vec<AdminProductImage>, sqlx::Error> {
        sqlx::query_as!(
            AdminProductImage,
            r#"
            SELECT id as "id!", products_id as "products_id!", alt, src as "src!", height, width, featured as "featured!"
            FROM cartanza_product_images
            WHERE products_id = ?
            ORDER BY featured DESC, position ASC, created_at ASC
            "#,
            product_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_options(&self, option_ids: &[String]) -> Result<Vec<AdminOption>, sqlx::Error> {
        let mut options = Vec::new();
        for opt_id in option_ids {
            if let Ok(Some(opt)) = sqlx::query_as!(
                AdminOption,
                "SELECT id as \"id!\", name as \"name!\", position FROM cartanza_options WHERE id = ?",
                opt_id
            )
            .fetch_optional(&self.db)
            .await {
                options.push(opt);
            }
        }
        Ok(options)
    }

    pub async fn get_option_values(&self, option_ids: &[String]) -> Result<Vec<AdminOptionValue>, sqlx::Error> {
        let mut values = Vec::new();
        for opt_id in option_ids {
            if let Ok(vals) = sqlx::query_as!(
                AdminOptionValue,
                "SELECT id as \"id!\", options_id as \"options_id!\", value as \"value!\" FROM cartanza_option_values WHERE options_id = ?",
                opt_id
            )
            .fetch_all(&self.db)
            .await {
                values.extend(vals);
            }
        }
        Ok(values)
    }

    pub async fn get_product_tags(&self, product_id: &str) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar!(
            "SELECT pt.value FROM cartanza_product_tags pt 
             JOIN cartanza_product_product_tags ppt ON pt.id = ppt.product_tags_id 
             WHERE ppt.products_id = ?
             ORDER BY pt.created_at ASC",
            product_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn create_variant(&self, product_id: &str) -> Result<String, sqlx::Error> {
        let variant_id = crate::models::generate_object_id();
        sqlx::query!(
            "INSERT INTO cartanza_variants (id, products_id, price, inventory_quantity, created_at, taxable, requires_shipping, digital, weight) VALUES (?, ?, 0, 0, NOW(), 1, 1, 0, 0)",
            variant_id, product_id
        )
        .execute(&self.db)
        .await?;
        Ok(variant_id)
    }

    pub async fn get_product_edit_data(&self, product_id: &str) -> Result<serde_json::Value, sqlx::Error> {
        let product = self.get_product(product_id).await?;
        let product_types = self.get_product_types().await?;
        let product_vendors = self.get_product_vendors().await?;
        let variants = self.get_variants(product_id).await?;
        let images = self.get_product_images(product_id).await?;
        let product_tags = self.get_product_tags(product_id).await.unwrap_or_default();

        let mut options = Vec::new();
        let mut option_values = Vec::new();

        if let Some(ref p) = product {
            let option_ids: Vec<String> = vec![
                p.option_1_id.clone(),
                p.option_2_id.clone(),
                p.option_3_id.clone(),
            ].into_iter().flatten().collect();
            
            options = self.get_options(&option_ids).await?;
            option_values = self.get_option_values(&option_ids).await?;
        }

        let option_value_map: std::collections::HashMap<String, String> = option_values.iter()
            .map(|ov| (ov.id.clone(), ov.value.clone()))
            .collect();

        let variants_with_names: Vec<serde_json::Value> = variants.iter().map(|v| {
            let opt1 = v.option_1_values_id.as_ref().and_then(|id| option_value_map.get(id).cloned()).unwrap_or_default();
            let opt2 = v.option_2_values_id.as_ref().and_then(|id| option_value_map.get(id).cloned()).unwrap_or_default();
            let opt3 = v.option_3_values_id.as_ref().and_then(|id| option_value_map.get(id).cloned()).unwrap_or_default();
            let name = [opt1, opt2, opt3].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" + ");
            let name = if name.is_empty() { "Default".to_string() } else { name };
            
            serde_json::json!({
                "id": v.id,
                "products_id": v.products_id,
                "option_1_values_id": v.option_1_values_id,
                "option_2_values_id": v.option_2_values_id,
                "option_3_values_id": v.option_3_values_id,
                "price": v.price,
                "compare_at_price": v.compare_at_price,
                "inventory_quantity": v.inventory_quantity,
                "sku": v.sku,
                "weight": v.weight,
                "weight_unit": v.weight_unit,
                "taxable": v.taxable,
                "requires_shipping": v.requires_shipping,
                "digital": v.digital,
                "barcode": v.barcode,
                "created_at": v.created_at,
                "starts_at": v.starts_at,
                "ends_at": v.ends_at,
                "location": v.location,
                "cost_per_item": v.cost_per_item,
                "image_src": v.image_src,
                "image_alt": v.image_alt,
                "image_height": v.image_height,
                "image_width": v.image_width,
                "download_url": v.download_url,
                "download_limit": v.download_limit,
                "name": name
            })
        }).collect();

        let variant_count = variants.len();
        let image_count = images.len();

        Ok(json!({
            "product": product,
            "product_types": product_types,
            "product_vendors": product_vendors,
            "variants": variants_with_names,
            "variant_count": variant_count,
            "images": images,
            "image_count": image_count,
            "options": options,
            "option_values": option_values,
            "product_tags": product_tags,
        }))
    }















    pub async fn create_product_type(&self, title: &str) -> Result<String, sqlx::Error> {
        let id = crate::models::generate_object_id();
        sqlx::query!(
            "INSERT INTO cartanza_product_types (id, title, created_at) VALUES (?, ?, NOW())",
            id, title
        )
        .execute(&self.db)
        .await?;
        Ok(id)
    }

    pub async fn create_product_vendor(&self, title: &str) -> Result<String, sqlx::Error> {
        let id = crate::models::generate_object_id();
        sqlx::query!(
            "INSERT INTO cartanza_product_vendors (id, title, created_at) VALUES (?, ?, NOW())",
            id, title
        )
        .execute(&self.db)
        .await?;
        Ok(id)
    }

    pub async fn add_image_from_multipart(
        &self,
        product_id: &str,
        image_storage: Arc<crate::services::image_storage::ImageStorage>,
        mut multipart: Multipart,
    ) -> Result<(), String> {
        while let Some(field) = multipart.next_field().await.map_err(|e| e.to_string())? {
            let name = field.name().unwrap_or("file").to_string();
            
            if name != "file" {
                continue;
            }

            let filename = match field.file_name() {
                Some(name) => name.to_string(),
                None => continue,
            };

            let extension = PathBuf::from(&filename)
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();

            let allowed_extensions = ["jpg", "jpeg", "gif", "png", "svg", "svgz", "ico", "webp"];
            if !allowed_extensions.contains(&extension.as_str()) {
                tracing::warn!("Invalid file extension: {}", extension);
                continue;
            }

            let filename = filename.replace("_o", "");
            
            let data = match field.bytes().await {
                Ok(d) => d.to_vec(),
                Err(e) => {
                    tracing::error!("Failed to read file data: {}", e);
                    continue;
                }
            };

            let target_dir = image_storage.get_images_dir().join("products");
            
            let result = image_storage.save_to_dir_with_processing(
                target_dir,
                &filename, 
                &data, 
                2000, // DEFAULT_MAX_WIDTH
            ).await;

            match result {
                Ok(save_result) => {
                    // Just take the filename, the template prefixes with /content/images/products/
                    let relative_src = save_result.url.split('/').last().unwrap_or("").to_string();

                    let image_id = crate::models::generate_object_id();
                    let _ = sqlx::query!(
                        "INSERT INTO cartanza_product_images (id, products_id, src, created_at) VALUES (?, ?, ?, NOW())",
                        image_id, product_id, relative_src
                    )
                    .execute(&self.db)
                    .await;
                }
                Err(e) => {
                    tracing::error!("Failed to save image: {}", e);
                }
            }
        }
        
        Ok(())
    }

    pub async fn delete_image(&self, image_id: &str) -> Result<(), String> {
        let _ = sqlx::query!("DELETE FROM cartanza_product_images WHERE id = ?", image_id)
            .execute(&self.db)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn make_image_featured(&self, product_id: &str, image_id: &str) -> Result<(), sqlx::Error> {
        // 1. Set featured = 0 for all other images of this product
        sqlx::query!(
            "UPDATE cartanza_product_images SET featured = 0 WHERE products_id = ?",
            product_id
        )
        .execute(&self.db)
        .await?;

        // 2. Set featured = 1 for the selected image
        sqlx::query!(
            "UPDATE cartanza_product_images SET featured = 1 WHERE id = ?",
            image_id
        )
        .execute(&self.db)
        .await?;

        // 3. Set position = 0 for the featured image, and position = 1 for others
        sqlx::query!(
            "UPDATE cartanza_product_images SET position = 1 WHERE products_id = ? AND id != ?",
            product_id,
            image_id
        )
        .execute(&self.db)
        .await?;

        sqlx::query!(
            "UPDATE cartanza_product_images SET position = 0 WHERE id = ?",
            image_id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn add_variant_image_from_multipart(
        &self,
        variant_id: &str,
        mut multipart: Multipart,
        image_storage: Arc<crate::services::image_storage::ImageStorage>,
    ) -> Result<(), String> {
        while let Some(field) = multipart.next_field().await.map_err(|e| e.to_string())? {
            let filename = field.file_name().unwrap_or("variant-image.jpg").to_string();
            let data = field.bytes().await.map_err(|e| e.to_string())?;
            
            let images_dir = image_storage.get_images_dir();
            let products_dir = images_dir.join("products");

            // Save to products directory
            match image_storage.save_to_dir_with_processing(products_dir, &filename, &data, 1200).await {
                Ok(result) => {
                    let relative_src = result.relative_path.replace("products/", "");
                    sqlx::query!(
                        "UPDATE cartanza_variants SET image_src = ? WHERE id = ?",
                        relative_src, variant_id
                    )
                    .execute(&self.db)
                    .await
                    .map_err(|e| e.to_string())?;
                }
                Err(e) => {
                    tracing::error!("Failed to save variant image: {}", e);
                    return Err(format!("Failed to save image: {}", e));
                }
            }
        }
        Ok(())
    }

    pub async fn delete_variant_image(&self, variant_id: &str) -> Result<(), String> {
        let _ = sqlx::query!(
            "UPDATE cartanza_variants SET image_src = NULL, image_alt = NULL, image_height = NULL, image_width = NULL WHERE id = ?",
            variant_id
        )
        .execute(&self.db)
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub async fn update_product_from_json(
        &self,
        product_id: &str,
        form: ProductJsonData,
    ) -> Result<(), String> {
        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        // Title validation
        if let Some(ref t) = form.title {
            if t.trim().is_empty() {
                return Err("Product title cannot be empty".to_string());
            }
        } else {
            return Err("Product title is required".to_string());
        }

        // Variant price validation
        for v in &form.variants {
            if v.price < 0 {
                return Err("Variant price cannot be negative".to_string());
            }
            if let Some(compare_at) = v.compare_at_price {
                if compare_at < 0 {
                    return Err("Variant compare at price cannot be negative".to_string());
                }
            }
        }

        // Resolve unique slug
        let title_val = form.title.clone().unwrap_or_else(|| "Untitled Product".to_string());
        let raw_slug = form.slug.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
            title_val
                .to_lowercase()
                .replace(' ', "-")
                .replace(|c| !char::is_alphanumeric(c) && c != '-', "")
        });
        let slug = self.generate_unique_slug(&mut tx, Some(product_id), &raw_slug).await.map_err(|e| e.to_string())?;

        // Check if product exists
        let exists = sqlx::query!("SELECT id FROM cartanza_products WHERE id = ?", product_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;

        if exists.is_none() {
            return Err("Product not found".to_string());
        }

        // Handle Product Type
        let product_types_id = if let Some(title) = form.product_types_title.clone() {
            if title.trim().is_empty() {
                "default".to_string()
            } else {
                let mut existing_id = form.product_types_id.clone();
                if let Some(ref tid) = existing_id {
                    let match_count = sqlx::query!(
                        "SELECT count(*) as count FROM cartanza_product_types WHERE id = ? AND title = ?",
                        tid, title
                    )
                    .fetch_one(&mut *tx)
                    .await
                    .map(|r| r.count)
                    .unwrap_or(0);
                    if match_count == 0 { existing_id = None; }
                }

                if let Some(tid) = existing_id {
                    tid
                } else {
                    let existing = sqlx::query!("SELECT id FROM cartanza_product_types WHERE title = ?", title)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;

                    if let Some(row) = existing {
                        row.id
                    } else {
                        let new_id = crate::models::generate_object_id();
                        let _ = sqlx::query!("INSERT INTO cartanza_product_types (id, title, created_at) VALUES (?, ?, NOW())", new_id, title)
                            .execute(&mut *tx)
                            .await;
                        new_id
                    }
                }
            }
        } else {
            form.product_types_id.clone().unwrap_or_else(|| "default".to_string())
        };

        // Handle Product Vendor
        let product_vendors_id = if let Some(title) = form.product_vendors_title.clone() {
            if title.trim().is_empty() {
                "default".to_string()
            } else {
                let mut existing_id = form.product_vendors_id.clone();
                if let Some(ref vid) = existing_id {
                    let match_count = sqlx::query!(
                        "SELECT count(*) as count FROM cartanza_product_vendors WHERE id = ? AND title = ?",
                        vid, title
                    )
                    .fetch_one(&mut *tx)
                    .await
                    .map(|r| r.count)
                    .unwrap_or(0);
                    if match_count == 0 { existing_id = None; }
                }

                if let Some(vid) = existing_id {
                    vid
                } else {
                    let existing = sqlx::query!("SELECT id FROM cartanza_product_vendors WHERE title = ?", title)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;

                    if let Some(row) = existing {
                        row.id
                    } else {
                        let new_id = crate::models::generate_object_id();
                        let _ = sqlx::query!("INSERT INTO cartanza_product_vendors (id, title, created_at) VALUES (?, ?, NOW())", new_id, title)
                            .execute(&mut *tx)
                            .await;
                        new_id
                    }
                }
            }
        } else {
            form.product_vendors_id.clone().unwrap_or_else(|| "default".to_string())
        };

        let event = if form.event.is_some() { 1 } else { 0 };
        let gift_card = if form.gift_card.is_some() { 1 } else { 0 };

        // Fetch current options BEFORE NULLing them out
        let current_options = sqlx::query!("SELECT option_1_id, option_2_id, option_3_id FROM cartanza_products WHERE id = ?", product_id)
          .fetch_one(&mut *tx)
          .await
          .ok();

        // CRITICAL: NULL out option fields first to avoid CASCADE DELETE of the product
        let _ = sqlx::query!(
            "UPDATE cartanza_products SET option_1_id = NULL, option_2_id = NULL, option_3_id = NULL WHERE id = ?",
            product_id
        )
        .execute(&mut *tx)
        .await;
        
        if let Some(opts) = current_options {
            let ids = vec![opts.option_1_id, opts.option_2_id, opts.option_3_id];
            for oid in ids.into_iter().flatten() {
                let _ = sqlx::query!("DELETE FROM cartanza_option_values WHERE options_id = ?", oid).execute(&mut *tx).await;
                let _ = sqlx::query!("DELETE FROM cartanza_options WHERE id = ?", oid).execute(&mut *tx).await;
            }
        }

        let mut opt_ids = Vec::new();
        let mut option_id_map = std::collections::HashMap::new();
        let mut value_id_map = std::collections::HashMap::new();

        for opt in &form.options {
            let oid = if opt.id.starts_with("new_") { crate::models::generate_object_id() } else { opt.id.clone() };
            option_id_map.insert(opt.id.clone(), oid.clone());
            
            let _ = sqlx::query!("INSERT INTO cartanza_options (id, name, position, created_at) VALUES (?, ?, ?, NOW())", oid, opt.name, opt.position).execute(&mut *tx).await;
            opt_ids.push(oid.clone());
            
            for val in &form.option_values {
                if val.options_id == opt.id {
                    let vid = if val.id.starts_with("new_") { crate::models::generate_object_id() } else { val.id.clone() };
                    value_id_map.insert(val.id.clone(), vid.clone());
                    let _ = sqlx::query!("INSERT INTO cartanza_option_values (id, options_id, value, created_at) VALUES (?, ?, ?, NOW())", vid, oid, val.value).execute(&mut *tx).await;
                }
            }
        }

        let option_1_id = opt_ids.get(0).cloned();
        let option_2_id = opt_ids.get(1).cloned();
        let option_3_id = opt_ids.get(2).cloned();

         let published_at = form.published_at.as_ref().and_then(|s| {
             let trimmed = s.trim();
             if trimmed.is_empty() {
                 None
             } else {
                 // Try common formats: YYYY-MM-DDTHH:MM or YYYY-MM-DD HH:MM:SS
                 chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M")
                     .or_else(|_| chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S"))
                     .ok()
             }
         });

         // Now perform the main update using runtime query to be more explicit with NULLs
         let update_result = sqlx::query(
             r#"
             UPDATE cartanza_products 
             SET title = ?, description = ?, slug = ?, seotitle = ?, seodescription = ?, template = ?, published_at = ?, 
                 product_types_id = ?, product_vendors_id = ?, event = ?, gift_card = ?,
                 option_1_id = ?, option_2_id = ?, option_3_id = ?
             WHERE id = ?
             "#
         )
         .bind(form.title.as_deref())
         .bind(form.description.as_deref())
         .bind(&slug)
         .bind(form.seotitle.as_deref())
         .bind(form.seodescription.as_deref())
         .bind(form.template.as_deref())
         .bind(published_at)
         .bind(product_types_id)
         .bind(product_vendors_id)
         .bind(event)
         .bind(gift_card)
         .bind(option_1_id)
         .bind(option_2_id)
         .bind(option_3_id)
         .bind(product_id)
         .execute(&mut *tx)
         .await;

         if let Err(e) = update_result {
             let _ = tx.rollback().await;
             return Err(format!("Failed to update product: {}", e));
         }

        // Update Variants
        let _ = sqlx::query!("DELETE FROM cartanza_variants WHERE products_id = ?", product_id).execute(&mut *tx).await;
        for v in &form.variants {
            let vid = if v.id.starts_with("new_") { crate::models::generate_object_id() } else { v.id.clone() };
            let v1 = v.option_1_values_id.as_ref().and_then(|id| value_id_map.get(id).cloned().or(Some(id.clone())));
            let v2 = v.option_2_values_id.as_ref().and_then(|id| value_id_map.get(id).cloned().or(Some(id.clone())));
            let v3 = v.option_3_values_id.as_ref().and_then(|id| value_id_map.get(id).cloned().or(Some(id.clone())));

            let _ = sqlx::query!(
                "INSERT INTO cartanza_variants (id, products_id, sku, price, compare_at_price, cost_per_item, inventory_quantity, weight, taxable, requires_shipping, digital, barcode, option_1_values_id, option_2_values_id, option_3_values_id, download_url, download_limit, created_at) 
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW())",
                 vid, product_id, v.sku, v.price, v.compare_at_price, v.cost_per_item, v.inventory_quantity, v.weight, v.taxable, v.requires_shipping, v.digital, v.barcode, v1, v2, v3, v.download_url, v.download_limit
             ).execute(&mut *tx).await;
        }
    
         // Update Tags
         if let Some(tags) = form.product_tags {
             let _ = sqlx::query!("DELETE FROM cartanza_product_product_tags WHERE products_id = ?", product_id).execute(&mut *tx).await;
             for tag_val in tags {
                 if tag_val.trim().is_empty() { continue; }
                 let tag_val = tag_val.trim();
                 
                 // Find or create tag
                 let tag_id = if let Some(row) = sqlx::query!("SELECT id FROM cartanza_product_tags WHERE value = ?", tag_val).fetch_optional(&mut *tx).await.ok().flatten() {
                     row.id
                 } else {
                     let new_id = crate::models::generate_object_id();
                     let _ = sqlx::query!("INSERT INTO cartanza_product_tags (id, value, created_at) VALUES (?, ?, NOW())", new_id, tag_val).execute(&mut *tx).await;
                     new_id
                 };
    
                 let ppt_id = crate::models::generate_object_id();
                 let _ = sqlx::query!("INSERT INTO cartanza_product_product_tags (id, products_id, product_tags_id, created_at) VALUES (?, ?, ?, NOW())", ppt_id, product_id, tag_id).execute(&mut *tx).await;
             }
         }
    
         tx.commit().await.map_err(|e| format!("Failed to commit transaction: {}", e))?;
         Ok(())
     }

    pub async fn create_product_from_json(
        &self,
        form: ProductJsonData,
    ) -> Result<String, String> {
        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        // Title validation
        if let Some(ref t) = form.title {
            if t.trim().is_empty() {
                return Err("Product title cannot be empty".to_string());
            }
        } else {
            return Err("Product title is required".to_string());
        }

        // Variant price validation
        for v in &form.variants {
            if v.price < 0 {
                return Err("Variant price cannot be negative".to_string());
            }
            if let Some(compare_at) = v.compare_at_price {
                if compare_at < 0 {
                    return Err("Variant compare at price cannot be negative".to_string());
                }
            }
        }

        let product_id = crate::models::generate_object_id();

        // Handle Product Type
        let product_types_id = if let Some(title) = form.product_types_title.clone() {
            if title.trim().is_empty() {
                "default".to_string()
            } else {
                let mut existing_id = form.product_types_id.clone();
                if let Some(ref tid) = existing_id {
                    let match_count = sqlx::query!(
                        "SELECT count(*) as count FROM cartanza_product_types WHERE id = ? AND title = ?",
                        tid, title
                    )
                    .fetch_one(&mut *tx)
                    .await
                    .map(|r| r.count)
                    .unwrap_or(0);
                    if match_count == 0 { existing_id = None; }
                }

                if let Some(tid) = existing_id {
                    tid
                } else {
                    let existing = sqlx::query!("SELECT id FROM cartanza_product_types WHERE title = ?", title)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;

                    if let Some(row) = existing {
                        row.id
                    } else {
                        let new_id = crate::models::generate_object_id();
                        let _ = sqlx::query!("INSERT INTO cartanza_product_types (id, title, created_at) VALUES (?, ?, NOW())", new_id, title)
                            .execute(&mut *tx)
                            .await;
                        new_id
                    }
                }
            }
        } else {
            form.product_types_id.clone().unwrap_or_else(|| "default".to_string())
        };

        // Handle Product Vendor
        let product_vendors_id = if let Some(title) = form.product_vendors_title.clone() {
            if title.trim().is_empty() {
                "default".to_string()
            } else {
                let mut existing_id = form.product_vendors_id.clone();
                if let Some(ref vid) = existing_id {
                    let match_count = sqlx::query!(
                        "SELECT count(*) as count FROM cartanza_product_vendors WHERE id = ? AND title = ?",
                        vid, title
                    )
                    .fetch_one(&mut *tx)
                    .await
                    .map(|r| r.count)
                    .unwrap_or(0);
                    if match_count == 0 { existing_id = None; }
                }

                if let Some(vid) = existing_id {
                    vid
                } else {
                    let existing = sqlx::query!("SELECT id FROM cartanza_product_vendors WHERE title = ?", title)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;

                    if let Some(row) = existing {
                        row.id
                    } else {
                        let new_id = crate::models::generate_object_id();
                        let _ = sqlx::query!("INSERT INTO cartanza_product_vendors (id, title, created_at) VALUES (?, ?, NOW())", new_id, title)
                            .execute(&mut *tx)
                            .await;
                        new_id
                    }
                }
            }
        } else {
            form.product_vendors_id.clone().unwrap_or_else(|| "default".to_string())
        };

        let event = if form.event.is_some() { 1 } else { 0 };
        let gift_card = if form.gift_card.is_some() { 1 } else { 0 };

        let mut opt_ids = Vec::new();
        let mut option_id_map = std::collections::HashMap::new();
        let mut value_id_map = std::collections::HashMap::new();

        for opt in &form.options {
            let oid = if opt.id.starts_with("new_") { crate::models::generate_object_id() } else { opt.id.clone() };
            option_id_map.insert(opt.id.clone(), oid.clone());
            
            let _ = sqlx::query!("INSERT INTO cartanza_options (id, name, position, created_at) VALUES (?, ?, ?, NOW())", oid, opt.name, opt.position).execute(&mut *tx).await;
            opt_ids.push(oid.clone());
            
            for val in &form.option_values {
                if val.options_id == opt.id {
                    let vid = if val.id.starts_with("new_") { crate::models::generate_object_id() } else { val.id.clone() };
                    value_id_map.insert(val.id.clone(), vid.clone());
                    let _ = sqlx::query!("INSERT INTO cartanza_option_values (id, options_id, value, created_at) VALUES (?, ?, ?, NOW())", vid, oid, val.value).execute(&mut *tx).await;
                }
            }
        }

        let option_1_id = opt_ids.get(0).cloned();
        let option_2_id = opt_ids.get(1).cloned();
        let option_3_id = opt_ids.get(2).cloned();

        let published_at = form.published_at.as_ref().and_then(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M")
                    .or_else(|_| chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S"))
                    .ok()
            }
        });

        // Ensure we have a unique slug
        let title = form.title.clone().unwrap_or_else(|| "Untitled Product".to_string());
        let raw_slug = form.slug.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
            title
                .to_lowercase()
                .replace(' ', "-")
                .replace(|c| !char::is_alphanumeric(c) && c != '-', "")
        });
        let slug = self.generate_unique_slug(&mut tx, None, &raw_slug).await.map_err(|e| e.to_string())?;

        // Insert new product
        let insert_result = sqlx::query(
            r#"
            INSERT INTO cartanza_products 
            (id, slug, title, description, seotitle, seodescription, template, published_at, 
             product_types_id, product_vendors_id, event, gift_card,
             option_1_id, option_2_id, option_3_id, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW())
            "#
        )
        .bind(&product_id)
        .bind(&slug)
        .bind(&title)
        .bind(form.description.as_deref())
        .bind(form.seotitle.as_deref())
        .bind(form.seodescription.as_deref())
        .bind(form.template.as_deref())
        .bind(published_at)
        .bind(product_types_id)
        .bind(product_vendors_id)
        .bind(event)
        .bind(gift_card)
        .bind(option_1_id)
        .bind(option_2_id)
        .bind(option_3_id)
        .execute(&mut *tx)
        .await;

        if let Err(e) = insert_result {
            let _ = tx.rollback().await;
            return Err(format!("Failed to insert product: {}", e));
        }

        // Insert Variants
        for v in &form.variants {
            let vid = if v.id.starts_with("new_") { crate::models::generate_object_id() } else { v.id.clone() };
            let v1 = v.option_1_values_id.as_ref().and_then(|id| value_id_map.get(id).cloned().or(Some(id.clone())));
            let v2 = v.option_2_values_id.as_ref().and_then(|id| value_id_map.get(id).cloned().or(Some(id.clone())));
            let v3 = v.option_3_values_id.as_ref().and_then(|id| value_id_map.get(id).cloned().or(Some(id.clone())));

            let _ = sqlx::query!(
                "INSERT INTO cartanza_variants (id, products_id, sku, price, compare_at_price, cost_per_item, inventory_quantity, weight, taxable, requires_shipping, digital, barcode, option_1_values_id, option_2_values_id, option_3_values_id, download_url, download_limit, created_at) 
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW())",
                 vid, product_id, v.sku, v.price, v.compare_at_price, v.cost_per_item, v.inventory_quantity, v.weight, v.taxable, v.requires_shipping, v.digital, v.barcode, v1, v2, v3, v.download_url, v.download_limit
             ).execute(&mut *tx).await;
        }

        // Insert Tags
        if let Some(tags) = form.product_tags {
            for tag_val in tags {
                if tag_val.trim().is_empty() { continue; }
                let tag_val = tag_val.trim();
                
                let tag_id = if let Some(row) = sqlx::query!("SELECT id FROM cartanza_product_tags WHERE value = ?", tag_val).fetch_optional(&mut *tx).await.ok().flatten() {
                    row.id
                } else {
                    let new_id = crate::models::generate_object_id();
                    let _ = sqlx::query!("INSERT INTO cartanza_product_tags (id, value, created_at) VALUES (?, ?, NOW())", new_id, tag_val).execute(&mut *tx).await;
                    new_id
                };
   
                let ppt_id = crate::models::generate_object_id();
                let _ = sqlx::query!("INSERT INTO cartanza_product_product_tags (id, products_id, product_tags_id, created_at) VALUES (?, ?, ?, NOW())", ppt_id, product_id, tag_id).execute(&mut *tx).await;
            }
        }

        tx.commit().await.map_err(|e| format!("Failed to commit transaction: {}", e))?;
        Ok(product_id)
    }

    pub async fn delete_product(&self, id: &str) -> Result<bool, String> {
        let mut tx = self.db.begin().await.map_err(|e| format!("Failed to start transaction: {}", e))?;

        // Check if there are placed orders referencing this product
        let has_orders = sqlx::query!(
            "SELECT 1 as has_order FROM cartanza_order_items WHERE products_id = ? LIMIT 1",
            id
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| format!("Failed to check orders: {}", e))?
        .is_some();

        if has_orders {
            // Un-publish the product instead of deleting it
            if let Err(e) = sqlx::query!("UPDATE cartanza_products SET published_at = NULL WHERE id = ?", id)
                .execute(&mut *tx)
                .await
            {
                let _ = tx.rollback().await;
                return Err(format!("Failed to unpublish product: {}", e));
            }
            tx.commit().await.map_err(|e| format!("Failed to commit transaction: {}", e))?;
            return Ok(false); // false indicates it was unpublished instead of deleted
        }

        // 1. Delete cart items referencing this product
        if let Err(e) = sqlx::query!("DELETE FROM cartanza_cart_items WHERE products_id = ?", id)
            .execute(&mut *tx)
            .await
        {
            let _ = tx.rollback().await;
            return Err(format!("Failed to delete cart items: {}", e));
        }

        // 2. Delete the product itself (cascades to variants, images, product tags, collection products)
        if let Err(e) = sqlx::query!("DELETE FROM cartanza_products WHERE id = ?", id)
            .execute(&mut *tx)
            .await
        {
            let _ = tx.rollback().await;
            return Err(format!("Failed to delete product: {}", e));
        }

        // 3. Clean up orphaned options
        let cleanup_result = sqlx::query!(
            r#"
            DELETE FROM cartanza_options WHERE id NOT IN (
                SELECT DISTINCT option_1_id FROM cartanza_products WHERE option_1_id IS NOT NULL
                UNION
                SELECT DISTINCT option_2_id FROM cartanza_products WHERE option_2_id IS NOT NULL
                UNION
                SELECT DISTINCT option_3_id FROM cartanza_products WHERE option_3_id IS NOT NULL
            )
            "#
        )
        .execute(&mut *tx)
        .await;

        if let Err(e) = cleanup_result {
            let _ = tx.rollback().await;
            return Err(format!("Failed to clean up orphaned options: {}", e));
        }

        tx.commit().await.map_err(|e| format!("Failed to commit transaction: {}", e))?;
        Ok(true) // true indicates the product was deleted
    }

    pub async fn unpublish_product(&self, id: &str) -> Result<(), String> {
        sqlx::query!("UPDATE cartanza_products SET published_at = NULL WHERE id = ?", id)
            .execute(&self.db)
            .await
            .map_err(|e| format!("Failed to unpublish product: {}", e))?;
        Ok(())
    }

    pub async fn publish_product(&self, id: &str) -> Result<(), String> {
        sqlx::query!("UPDATE cartanza_products SET published_at = NOW() WHERE id = ?", id)
            .execute(&self.db)
            .await
            .map_err(|e| format!("Failed to publish product: {}", e))?;
        Ok(())
    }

    pub async fn bulk_publish_products(&self, ids: &[String]) -> Result<(), String> {
        for id in ids {
            self.publish_product(id).await?;
        }
        Ok(())
    }

    pub async fn bulk_unpublish_products(&self, ids: &[String]) -> Result<(), String> {
        for id in ids {
            self.unpublish_product(id).await?;
        }
        Ok(())
    }

    async fn generate_unique_slug(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
        current_id: Option<&str>,
        desired_slug: &str,
    ) -> Result<String, sqlx::Error> {
        let base_slug = desired_slug
            .trim()
            .to_lowercase()
            .replace(' ', "-")
            .replace(|c: char| !c.is_alphanumeric() && c != '-', "");

        let base_slug = if base_slug.is_empty() {
            "untitled-product".to_string()
        } else {
            base_slug
        };

        let mut candidate = base_slug.clone();
        let mut count = 0;

        loop {
            let exists = if let Some(cid) = current_id {
                sqlx::query!(
                    "SELECT id FROM cartanza_products WHERE slug = ? AND id != ?",
                    candidate,
                    cid
                )
                .fetch_optional(&mut **tx)
                .await?
                .map(|r| r.id)
            } else {
                sqlx::query!(
                    "SELECT id FROM cartanza_products WHERE slug = ?",
                    candidate
                )
                .fetch_optional(&mut **tx)
                .await?
                .map(|r| r.id)
            };

            if exists.is_none() {
                return Ok(candidate);
            }

            count += 1;
            candidate = format!("{}-{}", base_slug, count);
        }
    }
}
