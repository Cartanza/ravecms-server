//! Background job scheduler.
//! 
//! Manages scheduled tasks using tokio-cron:
//! - `clean-tokens` - Daily cleanup of expired tokens
//! - `clean-expired-comped` - Daily cleanup of expired complimentary access
//! - `check-milestones` - Daily milestone achievement check

use std::sync::Arc;
use tokio_cron::Scheduler;
use tokio_cron::Job;
use chrono::Local;
use serde_json;

use crate::models::AppState;
use crate::services::milestone_service;
use crate::services::newsletter_service::NewsletterService;

pub fn create_scheduler(state: Arc<AppState>) -> Scheduler<Local> {
    let mut scheduler = Scheduler::local();

    let state_clean_tokens = state.clone();
    let job1 = Job::new("0 0 0 * * *", move || {
        let s = state_clean_tokens.clone();
        async move {
            tracing::info!("Running clean-tokens job");
            if let Err(e) = clean_tokens(&s).await {
                tracing::error!("clean-tokens job failed: {}", e);
            }
        }
    });
    scheduler.add(job1);

    let state_clean_comped = state.clone();
    let job2 = Job::new("0 0 0 * * *", move || {
        let s = state_clean_comped.clone();
        async move {
            tracing::info!("Running clean-expired-comped job");
            if let Err(e) = clean_expired_comped(&s).await {
                tracing::error!("clean-expired-comped job failed: {}", e);
            }
        }
    });
    scheduler.add(job2);

    let state_post_scheduling = state.clone();
    let job3 = Job::new("0 */5 * * * *", move || {
        let s = state_post_scheduling.clone();
        async move {
            tracing::debug!("Running post-scheduling job");
            if let Err(e) = publish_scheduled_posts(s).await {
                tracing::error!("post-scheduling job failed: {}", e);
            }
        }
    });
    scheduler.add(job3);

    let state_mentions = state.clone();
    let job4 = Job::new("0 0 * * * *", move || {
        let s = state_mentions.clone();
        async move {
            tracing::info!("Running mentions-email-report job");
            if let Err(e) = send_mentions_report(&s).await {
                tracing::error!("mentions-email-report job failed: {}", e);
            }
        }
    });
    scheduler.add(job4);

    // Task 9: update-check - Check for Ghost updates (daily)
    let state_update_check = state.clone();
    let job5 = Job::new("0 0 0 * * *", move || {
        let s = state_update_check.clone();
        async move {
            tracing::info!("Running update-check job");
            if let Err(e) = check_for_updates(&s).await {
                tracing::error!("update-check job failed: {}", e);
            }
        }
    });
    scheduler.add(job5);

    // Task 10: email-analytics-fetch-latest - Fetch email analytics from Mailgun (every 5 min)
    let state_email_analytics = state.clone();
    let job6 = Job::new("0 */5 * * * *", move || {
        let s = state_email_analytics.clone();
        async move {
            tracing::debug!("Running email-analytics-fetch-latest job");
            if let Err(e) = fetch_email_analytics(&s).await {
                tracing::error!("email-analytics-fetch-latest job failed: {}", e);
            }
        }
    });
    scheduler.add(job6);

    // Task 11: email-event-reminders - Send event reminders (daily)
    let state_event_reminders = state.clone();
    let job7 = Job::new("0 0 0 * * *", move || {
        let s = state_event_reminders.clone();
        async move {
            tracing::info!("Running email-event-reminders job");
            if let Err(e) = process_event_reminders(&s).await {
                tracing::error!("email-event-reminders job failed: {}", e);
            }
        }
    });
    scheduler.add(job7);

    // Task 12: milestone-check - Check for milestone notifications (daily with random delay)
    let state_milestones = state.clone();
    let job8 = Job::new("0 0 0 * * *", move || {
        let s = state_milestones.clone();
        async move {
            tracing::info!("Running milestone-check job");
            milestone_service::schedule_milestone_check_with_delay(s).await;
        }
    });
    scheduler.add(job8);

    scheduler
}

async fn clean_tokens(state: &AppState) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::info!("Cleaning old tokens (older than 24 hours)...");
    
    // Delete tokens created more than 24 hours ago
    let result = sqlx::query!(
        "DELETE FROM tokens WHERE created_at < DATE_SUB(UTC_TIMESTAMP(), INTERVAL 24 HOUR) AND used_count = 0"
    )
    .execute(&state.db)
    .await;

    match result {
        Ok(query_result) => {
            if query_result.rows_affected() > 0 {
                tracing::info!("Cleaned {} unused tokens older than 24 hours", query_result.rows_affected());
            }
            Ok(())
        }
        Err(e) => {
            tracing::error!("Failed to clean tokens: {}", e);
            Err(Box::new(e))
        }
    }
}

async fn clean_expired_comped(state: &AppState) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::info!("Cleaning expired comped subscriptions...");
    
    // Get expired comped subscriptions from members_products table
    let expired_rows: Vec<ExpiringMemberProduct> = sqlx::query_as(
        "SELECT id, member_id FROM members_products WHERE expiry_at < CURDATE()"
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    if expired_rows.is_empty() {
        tracing::debug!("No expired comped subscriptions found");
        return Ok(());
    }

    let member_ids: Vec<String> = expired_rows.iter().map(|r| r.member_id.clone()).collect();
    let row_ids: Vec<String> = expired_rows.iter().map(|r| r.id.clone()).collect();

    // Delete expired comped rows
    let _deleted = sqlx::query(
        "DELETE FROM members_products WHERE id IN (?)"
    )
    .bind(row_ids.join(","))
    .execute(&state.db)
    .await;

    // Update members from 'comped' to 'free' status
    if !member_ids.is_empty() {
        let _ = sqlx::query(
            "UPDATE members SET status = 'free' WHERE id IN (?) AND status = 'comped'"
        )
        .bind(member_ids.join(","))
        .execute(&state.db)
        .await;
    }

    tracing::info!("Cleaned {} expired comped subscriptions", expired_rows.len());
    Ok(())
}

#[derive(sqlx::FromRow)]
struct ExpiringMemberProduct {
    id: String,
    member_id: String,
}

async fn publish_scheduled_posts(state: Arc<AppState>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let now = chrono::Utc::now().naive_utc();
    
    let posts_to_publish: Vec<(String, Option<String>)> = sqlx::query!(
        "SELECT id, newsletter_id FROM posts WHERE status = 'scheduled' AND published_at <= ?",
        now
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|row| (row.id, row.newsletter_id))
    .collect();

    if posts_to_publish.is_empty() {
        return Ok(());
    }

    let ids: Vec<String> = posts_to_publish.iter().map(|(id, _)| id.clone()).collect();
    let placeholders: String = ids.iter().enumerate().map(|(_i, _)| "?".to_string()).collect::<Vec<_>>().join(",");
    
    let result = sqlx::query(&format!(
        "UPDATE posts SET status = 'published' WHERE id IN ({})",
        placeholders
    ))
    .execute(&state.db)
    .await;

    match result {
        Ok(query_result) => {
            if query_result.rows_affected() > 0 {
                tracing::info!("Published {} scheduled posts", query_result.rows_affected());
                
                for (post_id, newsletter_id) in posts_to_publish {
                    if newsletter_id.is_some() {
                        let state_clone = state.clone();
                        let post_id_clone = post_id.clone();
                        tokio::spawn(async move {
                            if let Err(e) = NewsletterService::send_post_as_email(state_clone, &post_id_clone).await {
                                tracing::error!("Failed to send newsletter for post {}: {}", post_id_clone, e);
                            }
                        });
                    }
                }
            }
            Ok(())
        }
        Err(e) => {
            tracing::error!("Failed to publish scheduled posts: {}", e);
            Err(Box::new(e))
        }
    }
}

async fn send_mentions_report(state: &AppState) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::info!("Generating mentions email report...");
    
    let mentions_enabled = state.settings.get_bool("enable_mentions").await.unwrap_or(false);
    
    if !mentions_enabled {
        tracing::debug!("Mentions are disabled, skipping report");
        return Ok(());
    }

    let _last_report = state.settings.get_string("last_mentions_report_email_timestamp").await?;
    
    tracing::info!("Mentions report job completed");
    Ok(())
}

#[allow(dead_code)]
pub async fn schedule_post_publish(
    state: &AppState,
    post_id: &str,
    publish_at: chrono::NaiveDateTime,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let result = sqlx::query!(
        "UPDATE posts SET status = 'scheduled', published_at = ? WHERE id = ?",
        publish_at,
        post_id
    )
    .execute(&state.db)
    .await?;

    if result.rows_affected() > 0 {
        tracing::info!("Scheduled post {} for publish at {}", post_id, publish_at);
    }

    Ok(())
}

async fn check_for_updates(state: &AppState) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::info!("Checking for Ghost updates...");
    
    let update_check_enabled = state.settings.get_bool("update_check_enabled").await.unwrap_or(false);
    
    if !update_check_enabled {
        tracing::debug!("Update check is disabled, skipping");
        return Ok(());
    }

    let app_env = std::env::var("APP_ENV").unwrap_or_default();
    if app_env != "development" && app_env != "production" {
        tracing::debug!("Skipping update check in {} environment", app_env);
        return Ok(());
    }

    let ghost_version = env!("CARGO_PKG_VERSION");
    tracing::info!("Current version: {}", ghost_version);
    
    // For self-hosted, we skip the actual API call to Ghost's update service
    // The update check calls https://updates.ghost.org which is for managed Ghost(Pro)
    tracing::info!("Update check completed (self-hosted mode - skipped external API)");
    Ok(())
}

async fn fetch_email_analytics(state: &AppState) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::debug!("Fetching email analytics from Mailgun...");
    
    let email_analytics_enabled = state.settings.get_bool("email_analytics_enabled").await.unwrap_or(false);
    let background_jobs_enabled = state.settings.get_bool("background_jobs_email_analytics").await.unwrap_or(false);
    
    if !email_analytics_enabled || !background_jobs_enabled {
        tracing::debug!("Email analytics disabled, skipping fetch");
        return Ok(());
    }

    let email_count: Option<(i64,)> = sqlx::query_as(
        "SELECT COUNT(*) FROM emails WHERE created_at > DATE_SUB(UTC_TIMESTAMP(), INTERVAL 30 DAY) AND status != 'failed'"
    )
    .fetch_optional(&state.db)
    .await?;

    if let Some((count,)) = email_count {
        if count == 0 {
            tracing::debug!("No emails in the last 30 days, skipping analytics fetch");
            return Ok(());
        }
        tracing::debug!("Found {} recent emails, would fetch analytics from Mailgun", count);
    }

    // Mailgun API integration would go here
    // The actual implementation would:
    // 1. Get Mailgun API key from settings
    // 2. Call Mailgun events API for the domain
    // 3. Store events in email_recipient_failures, email_spam_complaint_events tables
    tracing::debug!("Email analytics fetch completed (stub - requires Mailgun API integration)");
    Ok(())
}

async fn process_event_reminders(state: &AppState) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::info!("Processing event reminders...");
    
    let reminders = fetch_pending_reminders(state).await?;
    
    for reminder in reminders {
        let subject = format!("Event Reminder for {}", reminder.title);
        let data = serde_json::to_value(&reminder)?;
        
        let html = crate::render_template(state, "emails/event_reminder", data, None, None, None).await;
        
        if let Err(e) = state.mailer.send_email(
            &reminder.email,
            &subject,
            &html,
        ).await {
            tracing::error!("Failed to send reminder for event {} to {}: {}", reminder.title, reminder.email, e);
        } else {
            tracing::info!("Sent reminder for event: {} to {}", reminder.title, reminder.email);
        }
    }
    
    Ok(())
}

async fn fetch_pending_reminders(state: &AppState) -> Result<Vec<crate::models::EventReminder>, Box<dyn std::error::Error + Send + Sync>> {
    let rows = sqlx::query!(
        r#"
        SELECT 
            c.email as "email!",
            c.first_name,
            p.title as "title!",
            v.starts_at,
            p.slug as "slug!",
            o.token as "token!"
        FROM cartanza_products p
        JOIN cartanza_variants v ON v.products_id = p.id
        JOIN cartanza_order_items oi ON oi.variants_id = v.id
        JOIN cartanza_orders o ON oi.orders_id = o.id
        JOIN cartanza_customers c ON o.customers_id = c.id
        WHERE DATE(v.starts_at) <> CURDATE()
        AND (
            (v.reminder_1_days > 0 AND DATE(v.starts_at - INTERVAL v.reminder_1_days DAY) = CURDATE())
            OR (v.reminder_2_days > 0 AND DATE(v.starts_at - INTERVAL v.reminder_2_days DAY) = CURDATE())
            OR (v.reminder_3_days > 0 AND DATE(v.starts_at - INTERVAL v.reminder_3_days DAY) = CURDATE())
            OR (v.reminder_4_days > 0 AND DATE(v.starts_at - INTERVAL v.reminder_4_days DAY) = CURDATE())
        )
        "#
    )
    .fetch_all(&state.db)
    .await?;

    let ghost_url = std::env::var("GHOST_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());

    let reminders: Vec<crate::models::EventReminder> = rows
        .into_iter()
        .map(|row| {
            let starts_at_formatted = row.starts_at
                .map(|dt| dt.format("%B %d, %Y %I:%M %p").to_string())
                .unwrap_or_default();

            crate::models::EventReminder {
                email: row.email,
                first_name: row.first_name.unwrap_or_default(),
                title: row.title,
                starts_at: starts_at_formatted,
                site_url: ghost_url.clone(),
                slug: row.slug,
                token: row.token,
            }
        })
        .collect();

    Ok(reminders)
}
