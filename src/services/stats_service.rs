use sqlx::MySqlPool;
use std::collections::HashMap;
use chrono::{Utc, Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
pub struct MemberStats {
    pub date: String,
    pub free: i64,
    pub paid: i64,
    pub comped: i64,
}

#[derive(Serialize)]
pub struct MonthlyRevenue {
    pub month: String,
    pub total: i64,
}

pub struct StatsService {
    db: MySqlPool,
}

impl StatsService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_order_by_month(&self) -> Result<Vec<MonthlyRevenue>, sqlx::Error> {
        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT DATE_FORMAT(created_at, '%Y-%m') as month, CAST(SUM(total_price) AS SIGNED) as total
             FROM cartanza_orders
             GROUP BY month
             ORDER BY month ASC"
        )
        .fetch_all(&self.db)
        .await?;

        let data_map: HashMap<String, i64> = rows.into_iter().collect();

        let mut stats = Vec::new();
        let today = Utc::now().naive_utc().date();
        let mut current = if let Some(min_month) = data_map.keys().min() {
             let parts: Vec<&str> = min_month.split('-').collect();
             if parts.len() == 2 {
                 let y: i32 = parts[0].parse().unwrap_or(today.year());
                 let m: u32 = parts[1].parse().unwrap_or(today.month());
                 NaiveDate::from_ymd_opt(y, m, 1).unwrap()
             } else {
                 NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap() - chrono::Duration::days(365)
             }
        } else {
            NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap() - chrono::Duration::days(365)
        };

        let end_month = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap();

        while current <= end_month {
            let key = current.format("%Y-%m").to_string();
            let total = *data_map.get(&key).unwrap_or(&0);
            
            stats.push(MonthlyRevenue {
                month: key,
                total: total / 100, // Cents to units
            });

            let mut y = current.year();
            let mut m = current.month();
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
            current = NaiveDate::from_ymd_opt(y, m, 1).unwrap();
        }

        Ok(stats)
    }

    pub async fn get_member_counts(&self) -> Result<Value, sqlx::Error> {
        let free_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM members WHERE status = 'free'")
            .fetch_one(&self.db)
            .await?;

        let paid_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM members WHERE status = 'paid'")
            .fetch_one(&self.db)
            .await?;

        let now = Utc::now().naive_utc().date();
        let stats = vec![
            MemberStats {
                date: now.to_string(),
                free: free_count.0,
                paid: paid_count.0,
                comped: 0,
            }
        ];

        Ok(json!({
            "stats": stats,
            "meta": {
                "totals": {
                    "free": free_count.0,
                    "paid": paid_count.0,
                    "comped": 0
                }
            }
        }))
    }

    pub async fn get_customer_counts(&self) -> Result<Value, sqlx::Error> {
        let total: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM cartanza_customers")
            .fetch_one(&self.db)
            .await?;
            
        let member_customers: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM cartanza_customers WHERE status = 'active'")
            .fetch_one(&self.db)
            .await?;
            
        let guest_customers: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM cartanza_customers WHERE status = 'guest'")
            .fetch_one(&self.db)
            .await?;

        Ok(json!({
            "count": total.0,
            "meta": {
                "totals": {
                    "member": member_customers.0,
                    "guest": guest_customers.0
                }
            }
        }))
    }

    pub async fn get_order_counts(&self) -> Result<Value, sqlx::Error> {
        let created: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM cartanza_orders WHERE financial_status = 'created'")
            .fetch_one(&self.db)
            .await?;

        let succeeded: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM cartanza_orders WHERE financial_status = 'succeeded'")
            .fetch_one(&self.db)
            .await?;

        let failed: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM cartanza_orders WHERE financial_status = 'payment_failed'")
            .fetch_one(&self.db)
            .await?;

        let total = created.0 + succeeded.0 + failed.0; 

        Ok(json!({
            "count": total,
            "meta": {
                "totals": {
                    "succeeded": succeeded.0,
                    "failed": failed.0, 
                    "created": created.0 
                }
            }
        }))
    }

    pub async fn get_mrr(&self) -> Result<Value, sqlx::Error> {
        // Real MRR calculation using members_paid_subscription_events
        // For now, let's keep it simple and query the current total from the subscriptions table
        // usually MRR is calculated by summing up (mrr) from members_stripe_customers_subscriptions
        
        let mrr_total: (i64,) = sqlx::query_as("SELECT COALESCE(SUM(mrr), 0) FROM members_stripe_customers_subscriptions WHERE status IN ('active', 'trialing')")
            .fetch_one(&self.db)
            .await?;

        Ok(json!({
            "stats": [
                {"date": Utc::now().naive_utc().date().to_string(), "mrr": mrr_total.0, "currency": "usd"}
            ],
            "meta": {
                "totals": [{"currency": "usd", "mrr": mrr_total.0}]
            }
        }))
    }
}
