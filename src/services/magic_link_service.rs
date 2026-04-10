//! Magic link service - Email-based authentication.
//! 
//! Generates and sends magic link emails for member sign-in.
//! Combines JWT token generation with email delivery.

use crate::services::jwt_service::JwtService;
use crate::services::mail_service::MailService;
use handlebars::Handlebars;
use serde_json::json;

use std::sync::Arc;
use tokio::sync::RwLock;

pub struct MagicLinkService<'a> {
    mail_service: &'a MailService,
    jwt_service: &'a JwtService,
    site_url: String,
    hbs: Arc<RwLock<Handlebars<'static>>>,
}

impl<'a> MagicLinkService<'a> {
    pub fn new(
        mail_service: &'a MailService,
        jwt_service: &'a JwtService,
        site_url: String,
        hbs: Arc<RwLock<Handlebars<'static>>>,
    ) -> Self {
        let normalized_url = site_url.trim_end_matches('/').to_string();
        Self {
            mail_service,
            jwt_service,
            site_url: normalized_url,
            hbs,
        }
    }

    pub fn get_signin_url(&self, token: &str, r#type: &str) -> String {
        let site_url_with_slash = format!("{}/", self.site_url);
        let site_url_encoded = urlencoding::encode(&site_url_with_slash);
        format!(
            "{}/members?token={}&action={}&r={}",
            self.site_url, token, r#type, site_url_encoded
        )
    }

    pub async fn send_magic_link(
        &self,
        email: &str,
        member_id: &str,
        email_type: &str,
        site_title: &str,
        accent_color: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let token = self.jwt_service.create_token(member_id, email, 1800)?; // 30 minutes
        let signin_url = self.get_signin_url(&token, email_type);
        let site_domain = self.site_url.replace("http://", "").replace("https://", "");

        let data = json!({
            "siteTitle": site_title,
            "accentColor": accent_color,
            "signin_url": signin_url,
            "siteUrl": self.site_url,
            "siteDomain": site_domain,
            "email": email,
        });

        let html = self.hbs.read().await.render("emails/signin", &data)?;
        let subject = format!("🔑 Secure sign in link for {}", site_title);

        self.mail_service.send_email(email, &subject, &html).await?;

        Ok(())
    }
}
