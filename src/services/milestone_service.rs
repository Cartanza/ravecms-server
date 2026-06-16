//! Milestone service - Achievement notifications.
//! 
//! Checks and notifies staff when site reaches milestones:
//! - Member count thresholds (10, 25, 50, 100, etc.)
//! - ARR (Annual Recurring Revenue) thresholds
//! 
//! Runs as a scheduled background job.

use crate::models::{AppState, Milestone};
use crate::services::staff_notifications::notify_milestone;
use rand::Rng;
use std::sync::Arc;

const DEFAULT_MEMBER_THRESHOLDS: &[i64] = &[10, 25, 50, 100, 250, 500, 1000, 2500, 5000, 10000];
const DEFAULT_ARR_THRESHOLDS: &[i64] = &[100, 1000, 10000, 50000, 100000, 250000, 500000, 1000000];
const DEFAULT_MIN_DAYS_SINCE_IMPORTED: i64 = 7;

pub async fn check_milestones(state: &Arc<AppState>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing::info!("Running milestone check job");

    let min_days_since_imported = state.settings.get_int("milestone_min_days_since_imported")
        .await
        .unwrap_or(DEFAULT_MIN_DAYS_SINCE_IMPORTED);

    if was_recently_imported(state, min_days_since_imported).await? {
        tracing::info!("Members were imported recently, skipping milestone check");
        return Ok(());
    }

    let member_thresholds = get_member_thresholds(state).await;
    let arr_thresholds = get_arr_thresholds(state).await;

    let current_member_count = get_current_member_count(state).await?;
    tracing::debug!("Current member count: {}", current_member_count);

    let existing_milestones = get_existing_milestones(state).await?;

    check_and_notify_members_milestone(state, &existing_milestones, current_member_count, &member_thresholds).await;

    let stripe_livemode = state.settings.get_bool("stripe_connect_livemode").await.unwrap_or(false);
    if stripe_livemode {
        let current_arr = get_current_arr(state).await?;
        tracing::debug!("Current ARR: {}", current_arr);
        check_and_notify_arr_milestone(state, &existing_milestones, current_arr, &arr_thresholds).await;
    } else {
        tracing::debug!("Stripe live mode is disabled, skipping ARR milestone check");
    }

    tracing::info!("Milestone check job completed");
    Ok(())
}

fn get_random_delay_days() -> i64 {
    let mut rng = rand::thread_rng();
    rng.gen_range(0..=4)
}

pub async fn schedule_milestone_check_with_delay(state: Arc<AppState>) {
    let delay_days = get_random_delay_days();
    tracing::info!("Scheduling milestone check with random delay of {} days", delay_days);

    tokio::time::sleep(tokio::time::Duration::from_secs((delay_days * 24 * 60 * 60) as u64)).await;

    if let Err(e) = check_milestones(&state).await {
        tracing::error!("Milestone check failed: {}", e);
    }
}

async fn was_recently_imported(state: &Arc<AppState>, min_days: i64) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    let count: Option<(i64,)> = sqlx::query_as(
        "SELECT COUNT(*) FROM members_created_events WHERE created_at > DATE_SUB(NOW(), INTERVAL ? DAY) AND source = 'import'"
    )
    .bind(min_days)
    .fetch_optional(&state.db)
    .await?;

    Ok(count.map(|(c,)| c > 0).unwrap_or(false))
}

async fn get_current_member_count(state: &Arc<AppState>) -> Result<i64, Box<dyn std::error::Error + Send + Sync>> {
    let count: Option<(i64,)> = sqlx::query_as(
        "SELECT COUNT(*) FROM members WHERE status IN ('free', 'paid', 'comped')"
    )
    .fetch_optional(&state.db)
    .await?;

    Ok(count.map(|(c,)| c).unwrap_or(0))
}

async fn get_current_arr(state: &Arc<AppState>) -> Result<i64, Box<dyn std::error::Error + Send + Sync>> {
    let result: Option<(i64,)> = sqlx::query_as(
        r#"
        SELECT COALESCE(SUM(
            CASE
                WHEN sp.interval = 'month' THEN sp.amount * 12
                WHEN sp.interval = 'year' THEN sp.amount
                ELSE 0
            END
        ), 0) as total_arr
        FROM members_products mp
        INNER JOIN stripe_prices sp ON mp.price_id = sp.stripe_price_id
        WHERE mp.status = 'active'
        "#
    )
    .fetch_optional(&state.db)
    .await?;

    Ok(result.map(|(arr,)| arr).unwrap_or(0))
}

async fn get_existing_milestones(state: &Arc<AppState>) -> Result<Vec<Milestone>, Box<dyn std::error::Error + Send + Sync>> {
    let milestones = sqlx::query_as::<_, Milestone>(
        "SELECT id, type as milestone_type, value, currency, created_at, email_sent_at FROM milestones ORDER BY value DESC"
    )
    .fetch_all(&state.db)
    .await?;

    Ok(milestones)
}

async fn get_member_thresholds(state: &Arc<AppState>) -> Vec<i64> {
    let config_json = state.settings.get_string("milestones").await.ok().flatten();
    
    if let Some(json_str) = config_json {
        if let Ok(config) = serde_json::from_str::<serde_json::Value>(&json_str) {
            if let Some(members) = config.get("members").and_then(|m| m.as_array()) {
                return members.iter()
                    .filter_map(|v| v.as_i64())
                    .collect();
            }
        }
    }
    
    DEFAULT_MEMBER_THRESHOLDS.to_vec()
}

async fn get_arr_thresholds(state: &Arc<AppState>) -> Vec<i64> {
    let config_json = state.settings.get_string("milestones").await.ok().flatten();
    
    if let Some(json_str) = config_json {
        if let Ok(config) = serde_json::from_str::<serde_json::Value>(&json_str) {
            if let Some(arr) = config.get("arr").and_then(|a| a.as_array()) {
                if let Some(first) = arr.first() {
                    if let Some(values) = first.get("values").and_then(|v| v.as_array()) {
                        return values.iter()
                            .filter_map(|v| v.as_i64())
                            .collect();
                    }
                }
            }
        }
    }
    
    DEFAULT_ARR_THRESHOLDS.to_vec()
}

async fn check_and_notify_members_milestone(
    state: &Arc<AppState>,
    existing: &[Milestone],
    current_count: i64,
    thresholds: &[i64],
) {
    if existing.is_empty() {
        tracing::debug!("No existing milestones, skipping initial check (will be recorded on next run)");
        return;
    }

    let highest_existing: i64 = existing.iter()
        .filter(|m| m.milestone_type == "members")
        .map(|m| m.value)
        .max()
        .unwrap_or(0);

    for &threshold in thresholds {
        if current_count >= threshold && threshold > highest_existing {
            tracing::info!("Members milestone reached: {}", threshold);
            
            let reason = if threshold > highest_existing + 1 {
                "skipped"
            } else {
                "achieved"
            };

            if let Err(e) = save_and_notify_milestone(state, "members", threshold, None, reason).await {
                tracing::error!("Failed to save/notify members milestone: {}", e);
            }
            break;
        }
    }
}

async fn check_and_notify_arr_milestone(
    state: &Arc<AppState>,
    existing: &[Milestone],
    current_arr: i64,
    thresholds: &[i64],
) {
    if existing.is_empty() {
        tracing::debug!("No existing milestones, skipping initial ARR check");
        return;
    }

    let highest_existing: i64 = existing.iter()
        .filter(|m| m.milestone_type == "arr")
        .map(|m| m.value)
        .max()
        .unwrap_or(0);

    for &threshold in thresholds {
        if current_arr >= threshold && threshold > highest_existing {
            tracing::info!("ARR milestone reached: ${}", threshold);
            
            let reason = if threshold > highest_existing + 1 {
                "skipped"
            } else {
                "achieved"
            };

            if let Err(e) = save_and_notify_milestone(state, "arr", threshold, Some("usd".to_string()), reason).await {
                tracing::error!("Failed to save/notify ARR milestone: {}", e);
            }
            break;
        }
    }
}

async fn save_and_notify_milestone(
    state: &Arc<AppState>,
    milestone_type: &str,
    value: i64,
    currency: Option<String>,
    reason: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let id = crate::models::generate_object_id();
    let now = chrono::Local::now().naive_local();

    sqlx::query(
        "INSERT INTO milestones (id, type, value, currency, created_at, email_sent_at) VALUES (?, ?, ?, ?, ?, ?)"
    )
    .bind(&id)
    .bind(milestone_type)
    .bind(value)
    .bind(&currency)
    .bind(now)
    .bind(now)
    .execute(&state.db)
    .await?;

    send_milestone_notification(state, milestone_type, value, currency).await;

    tracing::info!("Milestone recorded: {} - {} ({})", milestone_type, value, reason);
    Ok(())
}

async fn send_milestone_notification(
    state: &Arc<AppState>,
    milestone_type: &str,
    value: i64,
    _currency: Option<String>,
) {
    let (subject, heading, content) = match milestone_type {
        "arr" => {
            let amount = format!("${}", value);
            (
                format!("🎉 {} ARR Milestone Reached!", amount),
                "Annual Recurring Revenue Milestone".to_string(),
                vec![
                    format!("Your Annual Recurring Revenue has reached {}", amount),
                    "Thank you for your continued success!".to_string(),
                ],
            )
        }
        _ => {
            let count = format!("{}", value);
            (
                format!("🎉 {} Members Milestone Reached!", count),
                "Members Milestone".to_string(),
                vec![
                    format!("Your site now has {} members!", count),
                    "Thank you for growing your community!".to_string(),
                ],
            )
        }
    };

    let image_url = None;
    let cta_text = "View Dashboard";

    notify_milestone(
        state,
        &subject,
        &heading,
        content,
        image_url,
        cta_text,
    ).await;
}
