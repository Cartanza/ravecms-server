use crate::models::CartanzaCustomer;
use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPool;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AdminCustomer {
    pub id: String,
    pub email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    pub status: Option<String>,
    pub accepts_marketing: i32,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminOrder {
    pub id: String,
    pub customers_id: String,
    pub customer_email: Option<String>,
    pub customer_name: Option<String>,
    pub financial_status: Option<String>,
    pub fulfillment_status: Option<String>,
    pub total_price: Option<i32>,
    pub cancelled: i32,
    pub created_at: chrono::NaiveDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomerAddress {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub company: String,
    pub address1: String,
    pub address2: String,
    pub city: String,
    pub state: String,
    pub zip: String,
    pub country: String,
    pub phone: String,
    pub default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomerEditData {
    pub customer: Option<AdminCustomer>,
    pub orders: Vec<AdminOrder>,
    pub addresses: Vec<CustomerAddress>,
}

pub struct CustomerService {
    db: MySqlPool,
}

impl CustomerService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_customers(&self, limit: u32, offset: u32, search: Option<&str>) -> Result<Vec<AdminCustomer>, sqlx::Error> {
        let search_term = search.unwrap_or("");
        
        if search_term.is_empty() {
            sqlx::query_as::<_, AdminCustomer>(
                r#"
                SELECT id, email, first_name, last_name, phone, status,
                       accepts_marketing, created_at
                FROM cartanza_customers
                ORDER BY created_at DESC
                LIMIT ? OFFSET ?
                "#
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.db)
            .await
        } else {
            let pattern = format!("%{}%", search_term);
            sqlx::query_as::<_, AdminCustomer>(
                r#"
                SELECT id, email, first_name, last_name, phone, status,
                       accepts_marketing, created_at
                FROM cartanza_customers
                WHERE email LIKE ? OR first_name LIKE ? OR last_name LIKE ?
                ORDER BY created_at DESC
                LIMIT ? OFFSET ?
                "#
            )
            .bind(&pattern)
            .bind(&pattern)
            .bind(&pattern)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.db)
            .await
        }
    }

    pub async fn get_customers_total(&self, search: Option<&str>) -> Result<u32, sqlx::Error> {
        let search_term = search.unwrap_or("");
        
        #[derive(serde::Deserialize, sqlx::FromRow)]
        struct TotalCount { count: i64 }

        let result = if search_term.is_empty() {
            sqlx::query_as::<_, TotalCount>("SELECT COUNT(*) as count FROM cartanza_customers")
                .fetch_one(&self.db)
                .await?
        } else {
            let pattern = format!("%{}%", search_term);
            sqlx::query_as::<_, TotalCount>(
                "SELECT COUNT(*) as count FROM cartanza_customers WHERE email LIKE ? OR first_name LIKE ? OR last_name LIKE ?"
            )
            .bind(&pattern)
            .bind(&pattern)
            .bind(&pattern)
            .fetch_one(&self.db)
            .await?
        };

        Ok(result.count as u32)
    }


    pub async fn get_customers_paginated(&self, limit: i32, offset: i32) -> Result<Vec<CartanzaCustomer>, sqlx::Error> {
        sqlx::query_as!(
            CartanzaCustomer,
            r#"
            SELECT id, member_id, email, first_name, last_name, phone, accepts_marketing, tax_exempt, status, created_at, updated_at
            FROM cartanza_customers
            ORDER BY created_at DESC
            LIMIT ? OFFSET ?
            "#,
            limit,
            offset
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_customer_by_id(&self, id: &str) -> Result<Option<AdminCustomer>, sqlx::Error> {
        sqlx::query_as!(
            AdminCustomer,
            r#"
            SELECT id as "id!", email as "email!", first_name, last_name, phone, status,
                   accepts_marketing as "accepts_marketing!", created_at as "created_at!"
            FROM cartanza_customers
            WHERE id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }

    pub async fn get_customer_orders(&self, customer_id: &str) -> Result<Vec<AdminOrder>, sqlx::Error> {
        sqlx::query_as!(
            AdminOrder,
            r#"
            SELECT o.id as "id!", o.customers_id as "customers_id!", c.email as customer_email,
                   CONCAT(c.first_name, ' ', c.last_name) as customer_name,
                   o.financial_status, o.fulfillment_status, o.total_price, o.cancelled as "cancelled!",
                   o.created_at as "created_at!"
            FROM cartanza_orders o
            LEFT JOIN cartanza_customers c ON o.customers_id = c.id
            WHERE o.customers_id = ?
            ORDER BY o.created_at DESC
            "#,
            customer_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn get_customer_addresses(&self, customer_id: &str) -> Result<Vec<CustomerAddress>, sqlx::Error> {
        let addresses = sqlx::query!(
            r#"
            SELECT id, first_name, last_name, company, address1, address2, city, state, zip, country, phone, `default`
            FROM cartanza_customer_addresses
            WHERE customers_id = ?
            "#,
            customer_id
        )
        .fetch_all(&self.db)
        .await?;

        let addresses_json: Vec<CustomerAddress> = addresses.into_iter().map(|a| {
            CustomerAddress {
                id: a.id,
                first_name: a.first_name,
                last_name: a.last_name,
                company: a.company.unwrap_or_default(),
                address1: a.address1,
                address2: a.address2.unwrap_or_default(),
                city: a.city,
                state: a.state,
                zip: a.zip,
                country: a.country,
                phone: a.phone.unwrap_or_default(),
                default: a.default != 0,
            }
        }).collect();

        Ok(addresses_json)
    }

    pub async fn get_customer_edit_data(&self, id: &str) -> Result<CustomerEditData, sqlx::Error> {
        let customer = self.get_customer_by_id(id).await?;
        let orders = self.get_customer_orders(id).await?;
        let addresses = self.get_customer_addresses(id).await?;

        Ok(CustomerEditData {
            customer,
            orders,
            addresses,
        })
    }

    pub async fn update_customer(&self, id: &str, first_name: Option<String>, last_name: Option<String>, phone: Option<String>) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            UPDATE cartanza_customers
            SET first_name = ?, last_name = ?, phone = ?
            WHERE id = ?
            "#,
            first_name, last_name, phone, id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn delete_customer(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query!("DELETE FROM cartanza_customers WHERE id = ?", id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn delete_customer_orders(&self, customer_id: &str) -> Result<(), sqlx::Error> {
        sqlx::query!("DELETE FROM cartanza_order_items WHERE orders_id IN (SELECT id FROM cartanza_orders WHERE customers_id = ?)", customer_id)
            .execute(&self.db)
            .await?;
        sqlx::query!("DELETE FROM cartanza_orders WHERE customers_id = ?", customer_id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    pub async fn get_customer_by_id_raw(&self, id: &str) -> Result<Option<CartanzaCustomer>, sqlx::Error> {
        sqlx::query_as!(
            CartanzaCustomer,
            r#"
            SELECT id, member_id, email, first_name, last_name, phone, accepts_marketing, tax_exempt, status, created_at, updated_at
            FROM cartanza_customers
            WHERE id = ?
            LIMIT 1
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await
    }
}
