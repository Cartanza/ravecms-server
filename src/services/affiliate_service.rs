use crate::models::{CartanzaAffiliate, CartanzaAffiliatePayout};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::mysql::MySqlPool;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AffiliateWithMember {
    pub id: String,
    pub member_id: Option<String>,
    pub affiliate_code: Option<String>,
    pub commission_rate: Option<i32>,
    pub status: Option<String>,
    pub payment_method: Option<String>,
    pub created_at: Option<chrono::NaiveDateTime>,
    pub member_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AffiliateDetails {
    #[serde(flatten)]
    pub affiliate: AffiliateWithMember,
    pub stats: AffiliateStats,
    pub payouts: Vec<CartanzaAffiliatePayout>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AffiliateStats {
    pub total_clicks: i64,
    pub total_conversions: i64,
    pub total_payouts: i64,
    pub total_earned: f64,
    pub total_paid: f64,
    pub formatted_total_earned: String,
    pub formatted_total_paid: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AffiliateInput {
    pub member_id: Option<String>,
    pub affiliate_code: Option<String>,
    pub commission_rate: Option<i32>,
    pub status: Option<String>,
    pub payment_method: Option<String>,
    pub payment_details: Option<String>,
}

pub struct AffiliateService {
    db: MySqlPool,
}

impl AffiliateService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn get_affiliates(&self, limit: i32) -> Result<Vec<AffiliateWithMember>, sqlx::Error> {
        let affiliates = sqlx::query_as!(
            AffiliateWithMember,
            r#"
            SELECT af.id as "id", af.member_id as "member_id", af.affiliate_code as "affiliate_code",
                   af.commission_rate as "commission_rate", af.status, af.payment_method as "payment_method",
                   af.created_at, m.name as "member_name"
            FROM cartanza_affiliates af
            LEFT JOIN members m ON af.member_id = m.id
            ORDER BY af.created_at DESC
            LIMIT ?
            "#,
            limit
        )
        .fetch_all(&self.db)
        .await?;

        Ok(affiliates)
    }

    pub async fn get_all_affiliates(&self) -> Result<Vec<CartanzaAffiliate>, sqlx::Error> {
        sqlx::query_as::<_, CartanzaAffiliate>("SELECT * FROM cartanza_affiliates")
            .fetch_all(&self.db)
            .await
    }

    pub async fn get_affiliate_by_id(&self, id: &str) -> Result<Option<AffiliateWithMember>, sqlx::Error> {
        let affiliate = sqlx::query_as!(
            AffiliateWithMember,
            r#"
            SELECT af.id as "id", af.member_id as "member_id", af.affiliate_code as "affiliate_code",
                   af.commission_rate as "commission_rate", af.status, af.payment_method as "payment_method",
                   af.created_at, m.name as "member_name"
            FROM cartanza_affiliates af
            LEFT JOIN members m ON af.member_id = m.id
            WHERE af.id = ?
            "#,
            id
        )
        .fetch_optional(&self.db)
        .await?;

        Ok(affiliate)
    }

    pub async fn get_affiliate_by_id_raw(&self, id: &str) -> Result<Option<CartanzaAffiliate>, sqlx::Error> {
        sqlx::query_as::<_, CartanzaAffiliate>("SELECT * FROM cartanza_affiliates WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.db)
            .await
    }

    pub async fn create_affiliate(&self, input: AffiliateInput) -> Result<String, sqlx::Error> {
        let id = crate::models::generate_object_id();

        sqlx::query!(
            r#"
            INSERT INTO cartanza_affiliates (id, member_id, affiliate_code, commission_rate, status, payment_method, created_at)
            VALUES (?, ?, ?, ?, ?, ?, NOW())
            "#,
            id,
            input.member_id,
            input.affiliate_code,
            input.commission_rate,
            input.status,
            input.payment_method
        )
        .execute(&self.db)
        .await?;

        Ok(id)
    }

    pub async fn update_affiliate(&self, id: &str, input: AffiliateInput) -> Result<CartanzaAffiliate, sqlx::Error> {
        let now = Utc::now().naive_utc();

        sqlx::query!(
            "UPDATE cartanza_affiliates SET affiliate_code = ?, commission_rate = ?, status = ?, payment_method = ?, payment_details = ?, updated_at = ? WHERE id = ?",
            input.affiliate_code,
            input.commission_rate,
            input.status,
            input.payment_method,
            input.payment_details,
            now,
            id
        )
        .execute(&self.db)
        .await?;

        let affiliate = sqlx::query_as::<_, CartanzaAffiliate>("SELECT * FROM cartanza_affiliates WHERE id = ?")
            .bind(id)
            .fetch_one(&self.db)
            .await?;

        Ok(affiliate)
    }

    pub async fn update_affiliate_route(&self, id: &str, member_id: String, affiliate_code: String, commission_rate: i32, status: Option<String>, payment_method: String) -> Result<(), sqlx::Error> {
        sqlx::query!(
            r#"
            UPDATE cartanza_affiliates
            SET member_id = ?, affiliate_code = ?, commission_rate = ?, status = ?, payment_method = ?
            WHERE id = ?
            "#,
            member_id, affiliate_code, commission_rate, status, payment_method, id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn delete_affiliate(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM cartanza_affiliates WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;

        Ok(())
    }

    pub async fn get_affiliate_stats(&self, affiliate_id: &str) -> Result<AffiliateStats, sqlx::Error> {
        let total_clicks: i64 = sqlx::query_scalar!("SELECT COUNT(*) FROM cartanza_affiliate_clicks WHERE affiliates_id = ?", affiliate_id)
            .fetch_one(&self.db)
            .await?;

        let total_conversions: i64 = sqlx::query_scalar!("SELECT COUNT(*) FROM cartanza_affiliate_conversions WHERE affiliates_id = ?", affiliate_id)
            .fetch_one(&self.db)
            .await?;

        let total_payouts: i64 = sqlx::query_scalar!("SELECT COUNT(*) FROM cartanza_affiliate_payouts WHERE affiliates_id = ?", affiliate_id)
            .fetch_one(&self.db)
            .await?;

        // Use query_scalar! with explicit casting for SUM to avoid type inference issues
        let total_earned_cents: i64 = sqlx::query_scalar!(
            "SELECT CAST(COALESCE(SUM(commission_amount), 0) AS SIGNED) FROM cartanza_affiliate_conversions WHERE affiliates_id = ?",
            affiliate_id
        )
        .fetch_one(&self.db)
        .await?;

        let total_paid_cents: i64 = sqlx::query_scalar!(
            "SELECT CAST(COALESCE(SUM(amount), 0) AS SIGNED) FROM cartanza_affiliate_payouts WHERE affiliates_id = ?",
            affiliate_id
        )
        .fetch_one(&self.db)
        .await?;

        let total_earned = (total_earned_cents as f64) / 100.0;
        let total_paid = (total_paid_cents as f64) / 100.0;

        Ok(AffiliateStats {
            total_clicks,
            total_conversions,
            total_payouts,
            total_earned,
            total_paid,
            formatted_total_earned: format!("{:.2}", total_earned),
            formatted_total_paid: format!("{:.2}", total_paid),
        })
    }

    pub async fn get_payout_history(&self, affiliate_id: &str) -> Result<Vec<crate::models::CartanzaAffiliatePayout>, sqlx::Error> {
        sqlx::query_as!(
            crate::models::CartanzaAffiliatePayout,
            "SELECT id, affiliates_id, amount, status, created_at, payment_method, notes FROM cartanza_affiliate_payouts WHERE affiliates_id = ? ORDER BY created_at DESC",
            affiliate_id
        )
        .fetch_all(&self.db)
        .await
    }

    pub async fn create_payout(&self, affiliate_id: &str, amount: i32, method: &str, notes: Option<String>) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        sqlx::query!(
            "INSERT INTO cartanza_affiliate_payouts (id, affiliates_id, amount, status, created_at, payment_method, notes) VALUES (?, ?, ?, 'processed', NOW(), ?, ?)",
            id, affiliate_id, amount, method, notes
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn delete_payout(&self, payout_id: &str) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "DELETE FROM cartanza_affiliate_payouts WHERE id = ?",
            payout_id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }
}
