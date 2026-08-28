use crate::models::CartanzaCollection;
use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPool;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionProduct {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub image_src: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminCollection {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub slug: String,
    pub image_src: String,
    pub created_at: chrono::NaiveDateTime,
    pub published_at: Option<chrono::NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminCollectionDetail {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub description: Option<String>,
    pub image_alt: Option<String>,
    pub image_src: String,
    pub image_height: Option<i32>,
    pub image_width: Option<i32>,
    pub created_at: chrono::NaiveDateTime,
    pub published_at: Option<chrono::NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminProductOption {
    pub id: String,
    pub title: String,
    pub slug: String,
    pub image_src: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CollectionInput {
    pub title: String,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub image_src: Option<String>,
    pub image_alt: Option<String>,
    pub image_width: Option<i32>,
    pub image_height: Option<i32>,
    pub product_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionEditData {
    pub collection: Option<AdminCollectionDetail>,
    pub all_products: Vec<AdminProductOption>,
    pub product_ids: Vec<String>,
    pub associated_products: Vec<CollectionProduct>,
}

pub struct CollectionService {
    db: MySqlPool,
}

impl CollectionService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_collections(&self, limit: i32, search: Option<&str>) -> Result<Vec<AdminCollection>, sqlx::Error> {
        let search_pattern = format!("%{}%", search.unwrap_or(""));
        let has_search = search.is_some() && !search.unwrap().is_empty();

        sqlx::query_as!(
            AdminCollection,
            r#"
            SELECT id as "id!", title as "title!", description, slug, image_src as "image_src!", created_at as "created_at!", published_at
            FROM cartanza_collections
            WHERE ? = false OR (title LIKE ? OR slug LIKE ?)
            ORDER BY created_at DESC
            LIMIT ?
            "#,
            has_search,
            search_pattern,
            search_pattern,
            limit
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_all_collections(&self) -> Result<Vec<CartanzaCollection>, sqlx::Error> {
        sqlx::query_as::<_, CartanzaCollection>("SELECT * FROM cartanza_collections")
            .fetch_all(&self.db)
            .await
    }

    pub async fn get_collection_by_id(&self, id: &str) -> Result<Option<AdminCollectionDetail>, sqlx::Error> {
        sqlx::query_as!(
            AdminCollectionDetail,
            r#"
            SELECT id as "id!", title as "title!", slug as "slug!", description, image_alt, image_src as "image_src!",
                    image_height, image_width, created_at as "created_at!", published_at
            FROM cartanza_collections
            WHERE id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_collection_by_id_raw(&self, id: &str) -> Result<Option<CartanzaCollection>, sqlx::Error> {
        sqlx::query_as::<_, CartanzaCollection>("SELECT * FROM cartanza_collections WHERE id = ? OR slug = ?")
            .bind(id)
            .bind(id)
            .fetch_optional(&self.db)
            .await
    }

    pub async fn get_all_products(&self) -> Result<Vec<AdminProductOption>, sqlx::Error> {
        sqlx::query_as!(
            AdminProductOption,
            r#"
            SELECT p.id, p.title, p.slug,
            (SELECT src FROM cartanza_product_images WHERE products_id = p.id LIMIT 1) as "image_src"
            FROM cartanza_products p
            ORDER BY p.title
            "#
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_associated_products(&self, collection_id: &str) -> Result<Vec<CollectionProduct>, sqlx::Error> {
        sqlx::query_as!(
            CollectionProduct,
            r#"
            SELECT p.id as "id!", p.title as "title!", p.slug as "slug!",
                   (SELECT src FROM cartanza_product_images WHERE products_id = p.id LIMIT 1) as "image_src"
            FROM cartanza_products p
            JOIN cartanza_collection_products cp ON p.id = cp.products_id
            WHERE cp.collections_id = ?
            ORDER BY cp.position ASC
            "#,
            collection_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_collection_edit_data(&self, id: &str) -> Result<CollectionEditData, sqlx::Error> {
        let collection = self.get_collection_by_id(id).await?;
        let all_products = self.get_all_products().await?;
        let associated_products = self.get_associated_products(id).await?;

        let product_ids: Vec<String> = associated_products.iter().map(|p| p.id.clone()).collect();

        Ok(CollectionEditData {
            collection,
            all_products,
            product_ids,
            associated_products,
        })
    }

    pub async fn create_collection(&self, input: CollectionInput) -> Result<String, sqlx::Error> {
        let id = crate::models::generate_object_id();
        let slug = input.slug.clone().unwrap_or_else(|| {
            input.title.to_lowercase().replace(' ', "-")
        });

        sqlx::query!(
            r#"
            INSERT INTO cartanza_collections (id, title, slug, description, image_src, image_alt, image_width, image_height, created_at, published_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, NOW(), NOW())
            "#,
            id,
            input.title,
            slug,
            input.description,
            input.image_src,
            input.image_alt,
            input.image_width,
            input.image_height
        )
        .execute(&self.db)
        .await?;

        if let Some(product_ids) = input.product_ids {
            self.associate_products(&id, product_ids).await?;
        }

        Ok(id)
    }

    pub async fn create_collection_route(&self, title: String, slug: String, description: Option<String>, image_src: Option<String>, image_alt: Option<String>, image_width: Option<i32>, image_height: Option<i32>, product_ids: Vec<String>) -> Result<String, sqlx::Error> {
        let id = data_encoding::HEXLOWER.encode(&rand::random::<[u8; 12]>());

        sqlx::query!(
            r#"
            INSERT INTO cartanza_collections (id, title, slug, description, image_src, image_alt, image_width, image_height, created_at, published_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, NOW(), NOW())
            "#,
            id, title, slug, description, image_src, image_alt, image_width, image_height
        )
        .execute(&self.db)
        .await?;

        if !product_ids.is_empty() {
            self.associate_products(&id, product_ids).await?;
        }

        Ok(id)
    }

    pub async fn update_collection(&self, id: &str, input: CollectionInput) -> Result<CartanzaCollection, sqlx::Error> {
        let slug = input.slug.clone().unwrap_or_else(|| input.title.to_lowercase().replace(" ", "-"));

        sqlx::query!(
            "UPDATE cartanza_collections SET slug = ?, title = ?, description = ?, image_src = ?, image_alt = ? WHERE id = ?",
            slug, input.title, input.description, input.image_src, input.image_alt, id
        )
        .execute(&self.db)
        .await?;

        if let Some(product_ids) = input.product_ids {
            self.associate_products(id, product_ids).await?;
        }

        let collection = sqlx::query_as::<_, CartanzaCollection>("SELECT * FROM cartanza_collections WHERE id = ?")
            .bind(id)
            .fetch_one(&self.db)
            .await?;

        Ok(collection)
    }

    pub async fn update_collection_route(&self, id: &str, title: String, description: Option<String>, slug: Option<String>, image_src: Option<String>, image_alt: Option<String>, image_width: Option<i32>, image_height: Option<i32>, published_at: Option<String>, product_ids: Vec<String>) -> Result<(), sqlx::Error> {
        let mut tx = self.db.begin().await?;

        sqlx::query(
            "UPDATE cartanza_collections SET title = ?, description = ?, slug = ?, image_src = ?, image_alt = ?, image_width = ?, image_height = ?, published_at = ? WHERE id = ?"
        )
        .bind(&title).bind(&description).bind(&slug).bind(&image_src).bind(&image_alt)
        .bind(image_width).bind(image_height).bind(&published_at).bind(id)
        .execute(&mut *tx)
        .await?;

        sqlx::query("DELETE FROM cartanza_collection_products WHERE collections_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;

        if !product_ids.is_empty() {
            for (position, product_id) in product_ids.iter().enumerate() {
                let cp_id = data_encoding::HEXLOWER.encode(&rand::random::<[u8; 12]>());
                let position_i32 = position as i32;
                sqlx::query(
                    "INSERT INTO cartanza_collection_products (id, collections_id, products_id, position, created_at) VALUES (?, ?, ?, ?, NOW())"
                )
                .bind(&cp_id).bind(id).bind(product_id).bind(position_i32)
                .execute(&mut *tx)
                .await?;
            }
        }

        tx.commit().await?;
        tracing::info!(collection_id = %id, product_count = product_ids.len(), "Collection updated with products");
        Ok(())
    }

    async fn associate_products(&self, collection_id: &str, product_ids: Vec<String>) -> Result<(), sqlx::Error> {
        for (position, product_id) in product_ids.into_iter().enumerate() {
            let position_i32 = position as i32;
            let cp_id = data_encoding::HEXLOWER.encode(&rand::random::<[u8; 12]>());
            sqlx::query!(
                "INSERT INTO cartanza_collection_products (id, collections_id, products_id, position, created_at) VALUES (?, ?, ?, ?, NOW())",
                cp_id, collection_id, product_id, position_i32
            )
            .execute(&self.db)
            .await?;
        }
        Ok(())
    }

    pub async fn delete_collection(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM cartanza_collections WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn publish_collection(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE cartanza_collections SET published_at = NOW() WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn unpublish_collection(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE cartanza_collections SET published_at = NULL WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn bulk_publish_collections(&self, ids: &[String]) -> Result<(), sqlx::Error> {
        for id in ids {
            self.publish_collection(id).await?;
        }
        Ok(())
    }

    pub async fn bulk_unpublish_collections(&self, ids: &[String]) -> Result<(), sqlx::Error> {
        for id in ids {
            self.unpublish_collection(id).await?;
        }
        Ok(())
    }
}
