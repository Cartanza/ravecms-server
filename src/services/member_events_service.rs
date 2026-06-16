use chrono::Utc;
use sqlx::MySqlPool;

pub struct MemberEventsService {
    db: MySqlPool,
}

impl MemberEventsService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    pub async fn log_created_event(
        &self,
        member_id: &str,
        source: &str,
        attribution: Option<AttributionData>,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberCreatedEvent {
            id: id.clone(),
            created_at: now,
            member_id: member_id.to_string(),
            source: source.to_string(),
            attribution_id: attribution.as_ref().and_then(|a| a.id.clone()),
            attribution_type: attribution.as_ref().and_then(|a| a.r#type.clone()),
            attribution_url: attribution.as_ref().and_then(|a| a.url.clone()),
            referrer_source: attribution.as_ref().and_then(|a| a.referrer_source.clone()),
            referrer_medium: attribution.as_ref().and_then(|a| a.referrer_medium.clone()),
            referrer_url: attribution.as_ref().and_then(|a| a.referrer_url.clone()),
            batch_id: None,
        };

        sqlx::query!(
            "INSERT INTO members_created_events (id, created_at, member_id, attribution_id, attribution_type, attribution_url, referrer_source, referrer_medium, referrer_url, source)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            event.id,
            event.created_at,
            event.member_id,
            event.attribution_id,
            event.attribution_type,
            event.attribution_url,
            event.referrer_source,
            event.referrer_medium,
            event.referrer_url,
            event.source
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_login_event(&self, member_id: &str) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberLoginEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_login_events (id, member_id, created_at)
             VALUES (?, ?, ?)",
            event.id,
            event.member_id,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_subscribe_event(
        &self,
        member_id: &str,
        subscribed: bool,
        source: Option<&str>,
        newsletter_id: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberSubscribeEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            subscribed: if subscribed { 1 } else { 0 },
            created_at: now,
            source: source.map(|s| s.to_string()),
            newsletter_id: newsletter_id.map(|s| s.to_string()),
        };

        sqlx::query!(
            "INSERT INTO members_subscribe_events (id, member_id, subscribed, created_at, source, newsletter_id)
             VALUES (?, ?, ?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.subscribed,
            event.created_at,
            event.source,
            event.newsletter_id
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_status_event(
        &self,
        member_id: &str,
        from_status: Option<&str>,
        to_status: &str,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberStatusEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            from_status: from_status.map(|s| s.to_string()),
            to_status: Some(to_status.to_string()),
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_status_events (id, member_id, from_status, to_status, created_at)
             VALUES (?, ?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.from_status,
            event.to_status,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_payment_event(
        &self,
        member_id: &str,
        amount: i32,
        currency: &str,
        source: &str,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberPaymentEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            amount,
            currency: currency.to_string(),
            source: source.to_string(),
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_payment_events (id, member_id, amount, currency, source, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.amount,
            event.currency,
            event.source,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_paid_subscription_event(
        &self,
        member_id: &str,
        subscription_id: Option<&str>,
        from_plan: Option<&str>,
        to_plan: Option<&str>,
        currency: &str,
        mrr_delta: i32,
        event_type: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberPaidSubscriptionEvent {
            id: id.clone(),
            r#type: event_type.map(|s| s.to_string()),
            member_id: member_id.to_string(),
            subscription_id: subscription_id.map(|s| s.to_string()),
            from_plan: from_plan.map(|s| s.to_string()),
            to_plan: to_plan.map(|s| s.to_string()),
            currency: currency.to_string(),
            source: "stripe".to_string(),
            mrr_delta,
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_paid_subscription_events (id, member_id, subscription_id, from_plan, to_plan, currency, source, mrr_delta, type, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.subscription_id,
            event.from_plan,
            event.to_plan,
            event.currency,
            event.source,
            event.mrr_delta,
            event.r#type,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_email_change_event(
        &self,
        member_id: &str,
        from_email: &str,
        to_email: &str,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberEmailChangeEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            from_email: from_email.to_string(),
            to_email: to_email.to_string(),
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_email_change_events (id, member_id, from_email, to_email, created_at)
             VALUES (?, ?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.from_email,
            event.to_email,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_cancel_event(
        &self,
        member_id: &str,
        from_plan: &str,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberCancelEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            from_plan: from_plan.to_string(),
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_cancel_events (id, member_id, from_plan, created_at)
             VALUES (?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.from_plan,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_product_event(
        &self,
        member_id: &str,
        product_id: &str,
        action: &str,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberProductEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            product_id: product_id.to_string(),
            action: Some(action.to_string()),
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_product_events (id, member_id, product_id, action, created_at)
             VALUES (?, ?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.product_id,
            event.action,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_subscription_created_event(
        &self,
        member_id: &str,
        subscription_id: &str,
        attribution: Option<AttributionData>,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberSubscriptionCreatedEvent {
            id: id.clone(),
            created_at: now,
            member_id: member_id.to_string(),
            subscription_id: subscription_id.to_string(),
            attribution_id: attribution.as_ref().and_then(|a| a.id.clone()),
            attribution_type: attribution.as_ref().and_then(|a| a.r#type.clone()),
            attribution_url: attribution.as_ref().and_then(|a| a.url.clone()),
            referrer_source: attribution.as_ref().and_then(|a| a.referrer_source.clone()),
            referrer_medium: attribution.as_ref().and_then(|a| a.referrer_medium.clone()),
            referrer_url: attribution.as_ref().and_then(|a| a.referrer_url.clone()),
            batch_id: None,
        };

        sqlx::query!(
            "INSERT INTO members_subscription_created_events (id, created_at, member_id, subscription_id, attribution_id, attribution_type, attribution_url, referrer_source, referrer_medium, referrer_url)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            event.id,
            event.created_at,
            event.member_id,
            event.subscription_id,
            event.attribution_id,
            event.attribution_type,
            event.attribution_url,
            event.referrer_source,
            event.referrer_medium,
            event.referrer_url
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }

    pub async fn log_click_event(
        &self,
        member_id: &str,
        redirect_id: &str,
    ) -> Result<(), sqlx::Error> {
        let id = crate::models::generate_object_id();
        let now = Utc::now().naive_utc();

        let event = crate::models::MemberClickEvent {
            id: id.clone(),
            member_id: member_id.to_string(),
            redirect_id: redirect_id.to_string(),
            created_at: now,
        };

        sqlx::query!(
            "INSERT INTO members_click_events (id, member_id, redirect_id, created_at)
             VALUES (?, ?, ?, ?)",
            event.id,
            event.member_id,
            event.redirect_id,
            event.created_at
        )
        .execute(&self.db)
        .await?;

        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct AttributionData {
    pub id: Option<String>,
    pub r#type: Option<String>,
    pub url: Option<String>,
    pub referrer_source: Option<String>,
    pub referrer_medium: Option<String>,
    pub referrer_url: Option<String>,
}
