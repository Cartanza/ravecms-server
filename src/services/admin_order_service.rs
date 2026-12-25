use crate::models::CartanzaOrder;
use sqlx::mysql::MySqlPool;

#[derive(sqlx::FromRow, serde::Serialize, Clone, Debug)]
pub struct AdminOrder {
    pub id: String,
    pub customers_id: String,
    pub customer_email: Option<String>,
    pub customer_name: Option<String>,
    pub financial_status: Option<String>,
    pub fulfillment_status: Option<String>,
    pub total_price: Option<i32>,
    pub cancelled: i8,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(sqlx::FromRow, serde::Serialize, Clone, Debug)]
pub struct AdminOrderDetail {
    pub id: String,
    pub customers_id: String,
    pub customer_email: Option<String>,
    pub customer_name: Option<String>,
    pub financial_status: Option<String>,
    pub fulfillment_status: Option<String>,
    pub total_price: Option<i32>,
    pub subtotal_price: Option<i32>,
    pub tax_price: Option<i32>,
    pub shipping_price: Option<i32>,
    pub total_refunded_amount: Option<i32>,
    pub order_discount: Option<i32>,
    pub total_discount: Option<i32>,
    pub cancelled: i8,
    pub cancelled_at: Option<chrono::NaiveDateTime>,
    pub created_at: chrono::NaiveDateTime,
    pub note: Option<String>,
    pub rsvp_status: Option<String>,
    pub stripe_payment_intent: Option<String>,
}

#[derive(sqlx::FromRow, serde::Serialize, Clone, Debug)]
pub struct AdminOrderItem {
    pub id: String,
    pub products_id: String,
    pub variants_id: Option<String>,
    pub quantity: i32,
    pub unit_price: Option<i32>,
    pub final_price: Option<i32>,
    pub original_price: Option<i32>,
    pub product: Option<serde_json::Value>,
    pub variant: Option<serde_json::Value>,
}

pub struct AdminOrderService {
    db: MySqlPool,
}

impl AdminOrderService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_orders(&self, limit: u32, offset: u32, search: Option<&str>) -> Result<Vec<AdminOrder>, sqlx::Error> {
        let raw_search = search.unwrap_or("").trim();
        let has_search = !raw_search.is_empty();
        let like_pattern = format!(
            "%{}%",
            raw_search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
        );

        let search_clause = if has_search {
            "WHERE o.id LIKE ? OR c.email LIKE ? OR c.first_name LIKE ? OR c.last_name LIKE ?"
        } else {
            ""
        };

        let query = format!(
            r#"
            SELECT o.id, o.customers_id, c.email as customer_email,
                   CONCAT(c.first_name, ' ', c.last_name) as customer_name,
                   o.financial_status, o.fulfillment_status, o.total_price, o.cancelled,
                   o.created_at
            FROM cartanza_orders o
            LEFT JOIN cartanza_customers c ON o.customers_id = c.id
            {}
            ORDER BY o.created_at DESC
            LIMIT ? OFFSET ?
            "#,
            search_clause
        );

        let mut q = sqlx::query_as::<_, AdminOrder>(&query);
        if has_search {
            q = q
                .bind(&like_pattern)
                .bind(&like_pattern)
                .bind(&like_pattern)
                .bind(&like_pattern);
        }
        q.bind(limit)
            .bind(offset)
            .fetch_all(&self.db)
            .await
    }

    pub async fn get_orders_total(&self, search: Option<&str>) -> Result<u32, sqlx::Error> {
        let raw_search = search.unwrap_or("").trim();
        let has_search = !raw_search.is_empty();
        let like_pattern = format!(
            "%{}%",
            raw_search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
        );

        let search_clause = if has_search {
            "WHERE o.id LIKE ? OR c.email LIKE ? OR c.first_name LIKE ? OR c.last_name LIKE ?"
        } else {
            ""
        };

        let query = format!(
            "SELECT COUNT(*) as count FROM cartanza_orders o LEFT JOIN cartanza_customers c ON o.customers_id = c.id {}",
            search_clause
        );

        #[derive(serde::Deserialize, sqlx::FromRow)]
        struct TotalCount { count: i64 }

        let mut q = sqlx::query_as::<_, TotalCount>(&query);
        if has_search {
            q = q
                .bind(&like_pattern)
                .bind(&like_pattern)
                .bind(&like_pattern)
                .bind(&like_pattern);
        }
        let total_count = q
            .fetch_one(&self.db)
            .await?
            .count as u32;

        Ok(total_count)
    }

    pub async fn get_order(&self, id: &str) -> Result<Option<AdminOrderDetail>, sqlx::Error> {
        sqlx::query_as!(
            AdminOrderDetail,
            r#"
            SELECT o.id as "id!", o.customers_id as "customers_id!", o.financial_status, o.fulfillment_status,
                   o.total_price, o.subtotal_price, o.tax_price, o.shipping_price, o.cancelled as "cancelled!",
                   o.created_at as "created_at!", c.email as customer_email,
                   CONCAT(c.first_name, ' ', c.last_name) as customer_name,
                   o.total_refunded_amount, o.order_discount, o.total_discount, o.cancelled_at, o.note, o.rsvp_status,
                   o.stripe_payment_intent
            FROM cartanza_orders o
            LEFT JOIN cartanza_customers c ON o.customers_id = c.id
            WHERE o.id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_order_items(&self, order_id: &str) -> Result<Vec<AdminOrderItem>, sqlx::Error> {
        sqlx::query_as!(
            AdminOrderItem,
            r#"
            SELECT id as "id!", products_id as "products_id!", variants_id, quantity as "quantity!",
                   unit_price, final_price, original_price, product, variant
            FROM cartanza_order_items
            WHERE orders_id = ?
            "#,
            order_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_orders_api(&self, limit: u32, offset: u32) -> Result<Vec<CartanzaOrder>, sqlx::Error> {
        sqlx::query_as!(
            CartanzaOrder,
            r#"
            SELECT o.id, o.customers_id, o.currencies_id, c.iso_code as currency_iso_code, o.cancelled, o.requires_shipping, o.financial_status, o.fulfillment_status, o.total_price, o.tax_price, o.subtotal_price, o.shipping_price, o.total_refunded_amount, o.total_weight, o.order_discount, o.total_discount, o.original_total_price, o.shipping_methods, o.charges, o.note, o.stripe_client_secret, o.token, o.stripe_payment_intent, o.cancel_reason, o.cancelled_at, o.created_at, o.updated_at, o.rsvp_status, o.pod_provider, o.pod_external_order_id, o.pod_status
            FROM cartanza_orders o
            LEFT JOIN cartanza_currencies c ON o.currencies_id = c.id
            ORDER BY o.created_at DESC
            LIMIT ? OFFSET ?
            "#,
            limit,
            offset
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_order_api(&self, id: &str) -> Result<Option<CartanzaOrder>, sqlx::Error> {
        sqlx::query_as!(
            CartanzaOrder,
            r#"
            SELECT o.id, o.customers_id, o.currencies_id, c.iso_code as currency_iso_code, o.cancelled, o.requires_shipping, o.financial_status, o.fulfillment_status, o.total_price, o.tax_price, o.subtotal_price, o.shipping_price, o.total_refunded_amount, o.total_weight, o.order_discount, o.total_discount, o.original_total_price, o.shipping_methods, o.charges, o.note, o.stripe_client_secret, o.token, o.stripe_payment_intent, o.cancel_reason, o.cancelled_at, o.created_at, o.updated_at, o.rsvp_status, o.pod_provider, o.pod_external_order_id, o.pod_status
            FROM cartanza_orders o
            LEFT JOIN cartanza_currencies c ON o.currencies_id = c.id
            WHERE o.id = ? OR o.token = ?
            LIMIT 1
            "#,
            id, id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn delete_order(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query!("DELETE FROM cartanza_orders WHERE id = ?", id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn get_order_addresses(&self, order_id: &str) -> Result<Vec<crate::models::CartanzaOrderAddress>, sqlx::Error> {
        sqlx::query_as!(
            crate::models::CartanzaOrderAddress,
            r#"
            SELECT id, orders_id, first_name, last_name, company, address1, address2, city, state, country, zip, phone, type, created_at
            FROM cartanza_order_addresses
            WHERE orders_id = ?
            "#,
            order_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn fulfill_order(&self, id: &str) -> Result<(), sqlx::Error> {
        // Update fulfillment status
        sqlx::query!(
            "UPDATE cartanza_orders SET fulfillment_status = 'fulfilled', updated_at = NOW() WHERE id = ?",
            id
        )
        .execute(&self.db)
        .await?;

        // Decrement inventory for items (optional, but good practice if logic exists)
        // For simplicity now just update the status as requested
        Ok(())
    }

    pub async fn cancel_order(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE cartanza_orders SET cancelled = 1, cancelled_at = NOW(), cancel_reason = 'requested_by_customer', updated_at = NOW() WHERE id = ?",
            id
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn refund_order(&self, id: &str, amount: i32) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "UPDATE cartanza_orders SET total_refunded_amount = COALESCE(total_refunded_amount, 0) + ?, updated_at = NOW() WHERE id = ?",
            amount,
            id
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn update_order_address(&self, order_id: &str, address_type: &str, first_name: Option<String>, last_name: Option<String>, company: Option<String>, address1: Option<String>, address2: Option<String>, city: Option<String>, state: Option<String>, country: Option<String>, zip: Option<String>) -> Result<(), sqlx::Error> {
        // Check if address exists
        let exists = sqlx::query!(
            "SELECT id FROM cartanza_order_addresses WHERE orders_id = ? AND type = ?",
            order_id,
            address_type
        )
        .fetch_optional(&self.db)
        .await?;

        if let Some(row) = exists {
            sqlx::query!(
                "UPDATE cartanza_order_addresses SET first_name = ?, last_name = ?, company = ?, address1 = ?, address2 = ?, city = ?, state = ?, country = ?, zip = ? WHERE id = ?",
                first_name, last_name, company, address1, address2, city, state, country, zip, row.id
            )
            .execute(&self.db)
            .await?;
        } else {
            let id = crate::models::generate_object_id();
            sqlx::query!(
                "INSERT INTO cartanza_order_addresses (id, orders_id, type, first_name, last_name, company, address1, address2, city, state, country, zip, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW())",
                id, order_id, address_type, first_name, last_name, company, address1, address2, city, state, country, zip
            )
            .execute(&self.db)
            .await?;
        }
        Ok(())
    }
}
