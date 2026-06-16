//! Authentication service - Token validation utilities.
//!
//! Provides HMAC-based integrity token validation for secure operations.
//! Used for validating time-limited tokens with embedded signatures.
//!
//! # Usage
//! Validates tokens in format: `timestamp:nonce:hmac_signature`

use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<Sha256>;

pub fn validate_integrity_token(token: &str, secret: &str) -> bool {
    let parts: Vec<&str> = token.split(':').collect();
    if parts.len() != 3 {
        return false;
    }

    let timestamp_str = parts[0];
    let nonce = parts[1];
    let candidate_hmac = parts[2];

    let timestamp: u128 = match timestamp_str.parse() {
        Ok(t) => t,
        Err(_) => return false,
    };

    let start = SystemTime::now();
    let since_the_epoch = start
        .duration_since(UNIX_EPOCH)
        .expect("Time went backwards");
    let current_time_ms = since_the_epoch.as_millis();

    if current_time_ms > timestamp {
        return false;
    }

    let message = format!("{}:{}", timestamp_str, nonce);
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC can take key of any size");
    mac.update(message.as_bytes());
    let result = mac.finalize();
    let expected_hmac = data_encoding::HEXLOWER.encode(&result.into_bytes());

    expected_hmac == candidate_hmac
}
