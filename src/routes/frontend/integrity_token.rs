//! Integrity token route - Secure token generation.
//! 
//! Generates HMAC-based integrity tokens for secure theme operations.

use crate::models::AppState;
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use hmac::{Hmac, Mac};
use rand::{thread_rng, RngCore};
use sha2::Sha256;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<Sha256>;

pub async fn create_integrity_token(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let secret_res = state.settings.get_string("theme_session_secret").await;

    let secret = match secret_res {
        Ok(Some(s)) => s,
        _ => {
            // Default or error handling
            return (StatusCode::NO_CONTENT, "").into_response();
        }
    };

    let start = SystemTime::now();
    let since_the_epoch = start
        .duration_since(UNIX_EPOCH)
        .expect("Time went backwards");

    let current_time_ms = since_the_epoch.as_millis();
    let token_duration_ms = 300_000; // 5 minutes
    let expiry_time = current_time_ms + token_duration_ms;

    let mut nonce_bytes = [0u8; 16];
    thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = data_encoding::HEXLOWER.encode(&nonce_bytes);

    let message = format!("{}:{}", expiry_time, nonce);

    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC can take key of any size");
    mac.update(message.as_bytes());
    let result = mac.finalize();
    let hmac_hex = data_encoding::HEXLOWER.encode(&result.into_bytes());

    let token = format!("{}:{}:{}", expiry_time, nonce, hmac_hex);

    (StatusCode::OK, token).into_response()
}
