use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPool;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminDiscount {
    pub id: String,
    pub code: String,
    pub title: String,
    pub discount_type: String,
    pub amount: i32,
    pub uses: i32,
    pub limit_value: Option<i32>,
    pub automatic: i32,
    pub starts_at: chrono::NaiveDateTime,
    pub ends_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(Debug, Deserialize)]
pub struct DiscountInput {
    pub code: String,
    pub title: String,
    pub discount_type: String,
    pub amount: i32,
    pub limit_value: Option<i32>,
    pub automatic: i32,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
}

pub struct DiscountService {
    db: MySqlPool,
}

impl DiscountService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_discounts(&self, limit: i32) -> Result<Vec<AdminDiscount>, sqlx::Error> {
        sqlx::query_as!(
            AdminDiscount,
            r#"
            SELECT id as "id!", code as "code!", title as "title!", 
                    CASE 
                        WHEN type = 'PercentageDiscount' THEN 'percentage'
                        WHEN type = 'FixedAmountDiscount' THEN 'fixed'
                        ELSE type 
                    END as "discount_type!",
                    amount as "amount!", uses as "uses!", limit_value, automatic as "automatic!",
                   starts_at as "starts_at!", ends_at, created_at as "created_at!"
            FROM cartanza_discounts
            ORDER BY created_at DESC
            LIMIT ?
            "#,
            limit
        )
        .fetch_all(&self.db)
        .await
    }


    pub async fn get_discount_by_id(&self, id: &str) -> Result<Option<AdminDiscount>, sqlx::Error> {
        sqlx::query_as!(
            AdminDiscount,
            r#"
            SELECT id as "id!", code as "code!", title as "title!", 
                    CASE 
                        WHEN type = 'PercentageDiscount' THEN 'percentage'
                        WHEN type = 'FixedAmountDiscount' THEN 'fixed'
                        ELSE type 
                    END as "discount_type!",
                    amount as "amount!", uses, limit_value, automatic as "automatic!", starts_at as "starts_at!", ends_at, created_at as "created_at!"
            FROM cartanza_discounts
            WHERE id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }


    pub async fn create_discount(&self, input: DiscountInput) -> Result<String, sqlx::Error> {
        let id = crate::models::generate_object_id();

        sqlx::query!(
            r#"
            INSERT INTO cartanza_discounts (id, code, title, type, amount, uses, limit_value, automatic, starts_at, ends_at, created_at)
            VALUES (?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?)
            "#,
            id,
            input.code,
            input.title,
            match input.discount_type.as_str() {
                "percentage" => "PercentageDiscount",
                "fixed" => "FixedAmountDiscount",
                _ => &input.discount_type,
            },
            input.amount,
            input.limit_value,
            input.automatic,
            input.starts_at.unwrap_or_else(|| "".to_string()),
            input.ends_at.unwrap_or_else(|| "NULL".to_string()),
            chrono::Utc::now().to_rfc3339()
        )
        .execute(&self.db)
        .await?;

        Ok(id)
    }

    pub async fn update_discount(&self, id: &str, input: DiscountInput) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            UPDATE cartanza_discounts
            SET code = ?, title = ?, type = ?, amount = ?, limit_value = ?, automatic = ?
            WHERE id = ?
            "#,
            input.code,
            input.title,
            match input.discount_type.as_str() {
                "percentage" => "PercentageDiscount",
                "fixed" => "FixedAmountDiscount",
                _ => &input.discount_type,
            },
            input.amount,
            input.limit_value,
            input.automatic,
            id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn delete_discount(&self, id: &str) -> Result<bool, sqlx::Error> {
        // First check if the discount code is used in any orders
        let discount = sqlx::query!("SELECT code FROM cartanza_discounts WHERE id = ?", id)
            .fetch_optional(&self.db)
            .await?;

        if let Some(d) = discount {
            let has_been_used = sqlx::query!(
                "SELECT 1 as used FROM cartanza_order_discount_applications WHERE title = ? LIMIT 1",
                d.code
            )
            .fetch_optional(&self.db)
            .await?
            .is_some();

            if has_been_used {
                return Ok(false); // blocked from deletion
            }
        }

        sqlx::query!("DELETE FROM cartanza_discounts WHERE id = ?", id)
            .execute(&self.db)
            .await?;
        Ok(true)
    }
}
