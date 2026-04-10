//! JWT service - JSON Web Token handling.
//!
//! Provides JWT token creation and validation for magic link authentication.
//! Used for member sign-in links and email verification.

use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize, Deserialize)]
pub struct MagicLinkClaims {
    pub sub: String, // member id or email
    pub email: String,
    pub exp: usize,
    pub r#type: String, // e.g., "signin"
}

pub struct JwtService {
    secret: String,
}

impl JwtService {
    pub fn new(secret: String) -> Self {
        Self { secret }
    }

    pub fn create_token(
        &self,
        member_id: &str,
        email: &str,
        expires_in_seconds: u64,
    ) -> Result<String, jsonwebtoken::errors::Error> {
        let start = SystemTime::now();
        let since_the_epoch = start
            .duration_since(UNIX_EPOCH)
            .expect("Time went backwards");
        let exp = (since_the_epoch.as_secs() + expires_in_seconds) as usize;

        let claims = MagicLinkClaims {
            sub: member_id.to_string(),
            email: email.to_string(),
            exp,
            r#type: "signin".to_string(),
        };

        encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(self.secret.as_bytes()),
        )
    }

    pub fn validate_token(
        &self,
        token: &str,
    ) -> Result<MagicLinkClaims, jsonwebtoken::errors::Error> {
        let token_data = decode::<MagicLinkClaims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &Validation::new(Algorithm::HS256),
        )?;
        Ok(token_data.claims)
    }
}
