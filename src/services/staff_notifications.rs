//! Staff notification service.
//! 
//! Sends email notifications to staff members about site events:
//! - New member signups
//! - Milestone achievements
//! - New comments
//! - Mention notifications

use crate::models::*;
use serde::Serialize;
use serde_json::json;

/// Shared site data used across all staff notification emails
struct SiteData {
    title: String,
    url: String,
    domain: String,
    accent_color: String,
}

#[allow(dead_code)]
#[derive(Serialize)]
pub struct Mention {
    #[serde(rename = "sourceUrl")]
    pub source_url: String,
    #[serde(rename = "sourceTitle")]
    pub source_title: String,
    #[serde(rename = "sourceExcerpt")]
    pub source_excerpt: Option<String>,
    #[serde(rename = "sourceFavicon")]
    pub source_favicon: Option<String>,
    #[serde(rename = "sourceSiteTitle")]
    pub source_site_title: Option<String>,
    #[serde(rename = "sourceFeaturedImage")]
    pub source_featured_image: Option<String>,
}

async fn get_site_data(state: &AppState) -> SiteData {
    let title = state.settings.get_string("title").await
        .unwrap_or(Some("Ghost".to_string()))
        .unwrap_or("Ghost".to_string());

    let url = std::env::var("GHOST_URL")
        .unwrap_or_else(|_| "http://localhost:3000".to_string());

    let domain = url.replace("https://", "")
        .replace("http://", "")
        .split('/')
        .next()
        .unwrap_or("")
        .to_string();

    let accent_color = state.settings.get_string("accent_color").await
        .unwrap_or(Some("#15171A".to_string()))
        .unwrap_or("#15171A".to_string());

    SiteData { title, url, domain, accent_color }
}

/// Find users who should receive this notification type
async fn get_notification_recipients(state: &AppState, flag: &str) -> Vec<User> {
    // Allowlist valid notification flag columns to prevent SQL identifier injection
    let column = match flag {
        "comment_notifications" => "comment_notifications",
        "free_member_signup_notification" => "free_member_signup_notification",
        "paid_subscription_started_notification" => "paid_subscription_started_notification",
        "paid_subscription_canceled_notification" => "paid_subscription_canceled_notification",
        "mention_notifications" => "mention_notifications",
        "recommendation_notifications" => "recommendation_notifications",
        "milestone_notifications" => "milestone_notifications",
        "donation_notifications" => "donation_notifications",
        _ => {
            tracing::warn!("Rejected unknown staff notification flag '{}'", flag);
            return Vec::new();
        }
    };

    let query = format!(
        "SELECT u.* FROM users u
         JOIN roles_users ru ON u.id = ru.user_id
         JOIN roles r ON ru.role_id = r.id
         WHERE r.name IN ('Owner', 'Administrator')
         AND u.status = 'active'
         AND u.{} = 1",
        column
    );

    sqlx::query_as::<_, User>(&query)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default()
}

/// Build the common member data JSON used in all staff notification templates
fn build_member_data(name: &str, email: &str, admin_url: &str) -> serde_json::Value {
    let show_email = name != email;
    json!({
        "name": name,
        "email": email,
        "showEmail": show_email,
        "adminUrl": admin_url
    })
}

/// Send a staff notification email for a new free member signup.
pub async fn notify_free_signup(
    state: &AppState,
    member_name: &str,
    member_email: &str,
    member_id: &str,
) {
    let recipients = get_notification_recipients(state, "free_member_signup_notification").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let admin_url = format!("{}/ghost/members/{}", site.url.trim_end_matches('/'), member_id);
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    for recipient in recipients {
        let email_data = json!({
            "siteTitle": site.title,
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "accentColor": site.accent_color,
            "toEmail": recipient.email,
            "staffUrl": staff_url,
            "memberData": build_member_data(member_name, member_email, &admin_url)
        });

        let render_result = state.hbs.read().await.render("emails/new-free-signup", &email_data);

        match render_result {
            Ok(html_body) => {
                let subject = format!("🥳 Free member signup: {}", member_name);
                if let Err(e) = state.mailer.send_email(&recipient.email, &subject, &html_body).await {
                    tracing::error!("Failed to send free signup notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render new-free-signup email template: {:?}", e);
            }
        }
    }
}

/// Send a staff notification email when a paid subscription starts.
pub async fn notify_paid_started(
    state: &AppState,
    member_name: &str,
    member_email: &str,
    member_id: &str,
    tier_name: &str,
    formatted_amount: &str,
    interval: &str,
) {
    let recipients = get_notification_recipients(state, "paid_subscription_started_notification").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let admin_url = format!("{}/ghost/members/{}", site.url.trim_end_matches('/'), member_id);
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    let tier_details = format!("{}/{}", formatted_amount, interval);

    for recipient in recipients {
        let email_data = json!({
            "siteTitle": site.title,
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "accentColor": site.accent_color,
            "toEmail": recipient.email,
            "staffUrl": staff_url,
            "memberData": build_member_data(member_name, member_email, &admin_url),
            "tierData": {
                "name": tier_name,
                "details": tier_details
            }
        });

        let render_result = state.hbs.read().await.render("emails/new-paid-started", &email_data);

        match render_result {
            Ok(html_body) => {
                let subject = format!("💸 Paid subscription started: {}", member_name);
                if let Err(e) = state.mailer.send_email(&recipient.email, &subject, &html_body).await {
                    tracing::error!("Failed to send paid subscription notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render new-paid-started email template: {:?}", e);
            }
        }
    }
}

/// Send a staff notification email when a paid subscription is canceled.
pub async fn notify_paid_canceled(
    state: &AppState,
    member_name: &str,
    member_email: &str,
    member_id: &str,
    tier_name: &str,
    formatted_amount: &str,
    interval: &str,
    expiry_at: &str,
    cancellation_reason: &str,
    cancel_now: bool,
) {
    let recipients = get_notification_recipients(state, "paid_subscription_canceled_notification").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let admin_url = format!("{}/ghost/members/{}", site.url.trim_end_matches('/'), member_id);
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    let tier_details = format!("{}/{}", formatted_amount, interval);

    for recipient in recipients {
        let email_data = json!({
            "siteTitle": site.title,
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "accentColor": site.accent_color,
            "toEmail": recipient.email,
            "staffUrl": staff_url,
            "memberData": build_member_data(member_name, member_email, &admin_url),
            "tierData": {
                "name": tier_name,
                "details": tier_details
            },
            "subscriptionData": {
                "expiryAt": expiry_at,
                "cancelNow": cancel_now,
                "cancellationReason": cancellation_reason
            }
        });

        let render_result = state.hbs.read().await.render("emails/new-paid-cancellation", &email_data);

        match render_result {
            Ok(html_body) => {
                let subject = format!("⚠️ Cancellation: {}", member_name);
                if let Err(e) = state.mailer.send_email(&recipient.email, &subject, &html_body).await {
                    tracing::error!("Failed to send cancellation notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render new-paid-cancellation email template: {:?}", e);
            }
        }
    }
}

/// Send a staff notification email for a new milestone reached.
#[allow(dead_code)]
pub async fn notify_milestone(
    state: &AppState,
    subject: &str,
    heading: &str,
    content: Vec<String>,
    image_url: Option<String>,
    cta_text: &str,
) {
    let recipients = get_notification_recipients(state, "milestone_notifications").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    for recipient in recipients {
        let email_data = json!({
            "subject": subject,
            "heading": heading,
            "content": content,
            "image": { "url": image_url },
            "ctaText": cta_text,
            "adminUrl": format!("{}/ghost/dashboard", site.url.trim_end_matches('/')),
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "toEmail": recipient.email,
            "staffUrl": staff_url
        });

        let render_result = state.hbs.read().await.render("emails/new-milestone-received", &email_data);

        match render_result {
            Ok(html_body) => {
                if let Err(e) = state.mailer.send_email(&recipient.email, subject, &html_body).await {
                    tracing::error!("Failed to send milestone notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render new-milestone-received email template: {:?}", e);
            }
        }
    }
}

/// Send a staff notification email for a donation received.
#[allow(dead_code)]
pub async fn notify_donation(
    state: &AppState,
    donor_name: &str,
    donor_email: &str,
    amount: &str,
    message: Option<String>,
    member_id: Option<&str>,
) {
    let recipients = get_notification_recipients(state, "donation_notifications").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    for recipient in recipients {
        let admin_url = member_id.map(|id| format!("{}/ghost/members/{}", site.url.trim_end_matches('/'), id));
        
        let email_data = json!({
            "donation": {
                "name": donor_name,
                "email": donor_email,
                "amount": amount,
                "donationMessage": message
            },
            "memberData": member_id.map(|_| build_member_data(donor_name, donor_email, admin_url.as_deref().unwrap_or(""))),
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "toEmail": recipient.email,
            "staffUrl": staff_url
        });

        let render_result = state.hbs.read().await.render("emails/donation", &email_data);

        match render_result {
            Ok(html_body) => {
                let subject = format!("💸 New donation received: {}", amount);
                if let Err(e) = state.mailer.send_email(&recipient.email, &subject, &html_body).await {
                    tracing::error!("Failed to send donation notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render donation email template: {:?}", e);
            }
        }
    }
}

/// Send a staff notification email for a new recommendation received.
#[allow(dead_code)]
pub async fn notify_recommendation(
    state: &AppState,
    url: &str,
    title: &str,
    excerpt: Option<&str>,
    favicon: Option<&str>,
    featured_image: Option<&str>,
    recommending_back: bool,
) {
    let recipients = get_notification_recipients(state, "recommendation_notifications").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    for recipient in recipients {
        let email_data = json!({
            "recommendation": {
                "url": url,
                "title": title,
                "excerpt": excerpt,
                "favicon": favicon,
                "featuredImage": featured_image,
                "recommendingBack": recommending_back
            },
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "toEmail": recipient.email,
            "staffUrl": staff_url
        });

        let render_result = state.hbs.read().await.render("emails/recommendation-received", &email_data);

        match render_result {
            Ok(html_body) => {
                let subject = format!("🤝 New recommendation: {}", title);
                if let Err(e) = state.mailer.send_email(&recipient.email, &subject, &html_body).await {
                    tracing::error!("Failed to send recommendation notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render recommendation-received email template: {:?}", e);
            }
        }
    }
}

/// Send a staff notification email for a mentions report.
#[allow(dead_code)]
pub async fn notify_mention_report(
    state: &AppState,
    mentions: Vec<Mention>,
) {
    let recipients = get_notification_recipients(state, "mention_notifications").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    for recipient in recipients {
        let email_data = json!({
            "mentions": mentions,
            "hasMoreMentions": mentions.len() > 5,
            "siteTitle": site.title,
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "toEmail": recipient.email,
            "staffUrl": staff_url,
            "accentColor": site.accent_color
        });

        let render_result = state.hbs.read().await.render("emails/mention-report", &email_data);

        match render_result {
            Ok(html_body) => {
                let subject = format!("💌 New mention{}", if mentions.len() == 1 { "" } else { "s" });
                if let Err(e) = state.mailer.send_email(&recipient.email, &subject, &html_body).await {
                    tracing::error!("Failed to send mention report notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render mention-report email template: {:?}", e);
            }
        }
    }
}
/// Send a staff notification email for a fulfillment error.
pub async fn notify_fulfillment_error(
    state: &AppState,
    order_id: &str,
    error_message: &str,
) {
    let recipients = get_notification_recipients(state, "milestone_notifications").await;
    if recipients.is_empty() { return; }

    let site = get_site_data(state).await;
    let staff_url = format!("{}/ghost/settings", site.url.trim_end_matches('/'));

    for recipient in recipients {
        let email_data = json!({
            "siteTitle": site.title,
            "siteUrl": site.url,
            "siteDomain": site.domain,
            "accentColor": site.accent_color,
            "toEmail": recipient.email,
            "staffUrl": staff_url,
            "order_id": order_id,
            "error_message": error_message,
        });

        let render_result = state.hbs.read().await.render("emails/fulfillment-error", &email_data);

        match render_result {
            Ok(html_body) => {
                let subject = format!("🚨 Fulfillment Error: Order #{}", order_id);
                if let Err(e) = state.mailer.send_email(&recipient.email, &subject, &html_body).await {
                    tracing::error!("Failed to send fulfillment error notification email to {}: {:?}", recipient.email, e);
                }
            }
            Err(e) => {
                tracing::error!("Failed to render fulfillment-error email template: {:?}", e);
            }
        }
    }
}
