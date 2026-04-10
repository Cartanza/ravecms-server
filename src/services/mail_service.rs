//! Email service - SMTP email delivery.
//! 
//! Provides async email sending via SMTP using the `lettre` crate.
//! 
//! # Configuration
//! Add to `.env`:
//! - `SMTP_HOST` - SMTP server hostname
//! - `SMTP_PORT` - SMTP port (usually 587 or 465)
//! - `SMTP_USER` - Username/API key
//! - `SMTP_PASSWORD` - Password or API secret

/*
How to use:

1. Add SMTP configuration to your .env file:
   SMTP_HOST=smtp.example.com
   SMTP_PORT=587
   SMTP_USER=user@example.com
   SMTP_PASSWORD=your_password_or_api_key

2. In your handler:
   use crate::services::mail_service::MailService;

   let mail_service = MailService::new();
   mail_service.send_email(
       "to@example.com",
       "Subject line",
       "Email body content"
   ).await?;
*/

use lettre::transport::smtp::authentication::Credentials;
use lettre::Tokio1Executor;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message};
use crate::services::settings_cache::SettingsCache;

pub struct MailService {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from_email: String,
}

impl MailService {
    pub async fn new(settings: &SettingsCache) -> Self {
        let host = settings.get_string("smtp_host").await.unwrap_or_default().unwrap_or_default();
        let port = settings.get_int("smtp_port").await.unwrap_or(587) as u16;
        let user = settings.get_string("smtp_user").await.unwrap_or_default().unwrap_or_default();
        let password = settings.get_string("smtp_pass").await.unwrap_or_default().unwrap_or_default();

        // Use members_support_address, but fall back to smtp_user setting.
        let from_email = settings.get_string("members_support_address").await
            .unwrap_or_default()
            .unwrap_or_else(|| user.clone());

        let creds = Credentials::new(user, password);

        let transport = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
            .expect("Failed to create SMTP transport")
            .port(port)
            .credentials(creds)
            .build();

        Self {
            transport,
            from_email,
        }
    }

    pub async fn send_email(
        &self,
        to: &str,
        subject: &str,
        html_body: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let email = Message::builder()
            .from(self.from_email.parse()?)
            .to(to.parse()?)
            .subject(subject)
            .header(lettre::message::header::ContentType::TEXT_HTML)
            .body(html_body.to_string())?;
        tracing::info!("Sending email to {}", to);
        self.transport.send(email).await?;
        tracing::info!("Email sent to {}", to);
        Ok(())
    }
}
