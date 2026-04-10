use axum::{
    routing::post,
    Router,
    response::{Json, IntoResponse},
    extract::State,
    http::StatusCode,
};
use serde::Deserialize;
use std::sync::Arc;
use crate::models::AppState;
use reqwest::Client;
use serde_json::{json, Value};

#[derive(Deserialize, Debug)]
pub struct AITextRequest {
    #[serde(rename = "isSelection")]
    pub is_selection: Option<bool>,
    pub selection: Option<String>,
    pub aiprompt: String,
    pub markdown: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct AIImageRequest {
    pub aiprompt: String,
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/cartanzaservices/aitext", post(aitext))
        .route("/cartanzaservices/aiimage", post(aiimage))
}

pub async fn aitext(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AITextRequest>,
) -> impl IntoResponse {
    let openai_api_key = match state.settings.get_string("openai_api_key").await {
        Ok(Some(key)) => key,
        _ => return (StatusCode::INTERNAL_SERVER_ERROR, "OpenAI API key not configured").into_response(),
    };

    let openai_text_model = state.settings.get_string("openai_text_model").await.unwrap_or(Some("gpt-4o".to_string())).unwrap_or("gpt-4o".to_string());

    let full_prompt = if req.is_selection.unwrap_or(false) {
        if let Some(selection) = &req.selection {
            format!("{}: \"{}\" .", req.aiprompt, selection)
        } else {
            req.aiprompt.clone()
        }
    } else {
        format!("{}. Return this in markdown format.", req.aiprompt)
    };

    let mut messages = Vec::new();

    messages.push(json!({
        "role": "developer",
        "content": [
            {
                "type": "text",
                "text": "You are a helpful blog writing assistant."
            }
        ]
    }));

    if !req.is_selection.unwrap_or(false) {
        if let Some(md) = &req.markdown {
            if !md.is_empty() {
                messages.push(json!({
                    "role": "assistant",
                    "content": [
                        {
                            "type": "text",
                            "text": md
                        }
                    ]
                }));
            }
        }
    }

    messages.push(json!({
        "role": "user",
        "content": [
            {
                "type": "text",
                "text": full_prompt
            }
        ]
    }));

    let client = Client::new();
    let res_result: Result<reqwest::Response, reqwest::Error> = client.post("https://api.openai.com/v1/chat/completions")
        .bearer_auth(&openai_api_key)
        .json(&json!({
            "model": openai_text_model,
            "messages": messages,
        }))
        .send()
        .await;

    match res_result {
        Ok(res) => {
            if res.status().is_success() {
                let completion: Value = match res.json::<Value>().await {
                    Ok(v) => v,
                    Err(_) => json!({}),
                };
                if let Some(msg) = completion["choices"][0]["message"].as_object() {
                    Json(json!({
                        "cartanzaservices": [msg]
                    })).into_response()
                } else {
                    (StatusCode::INTERNAL_SERVER_ERROR, "Invalid response from OpenAI").into_response()
                }
            } else {
                let err_text = match res.text().await {
                    Ok(t) => t,
                    Err(_) => "Unknown error".to_string(),
                };
                (StatusCode::INTERNAL_SERVER_ERROR, format!("OpenAI API error: {}", err_text)).into_response()
            }
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Network error: {}", e)).into_response(),
    }
}

pub async fn aiimage(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AIImageRequest>,
) -> impl IntoResponse {
    let openai_api_key = match state.settings.get_string("openai_api_key").await {
        Ok(Some(key)) => key,
        _ => return (StatusCode::INTERNAL_SERVER_ERROR, "OpenAI API key not configured").into_response(),
    };

    let openai_image_model = state.settings.get_string("openai_image_model").await.unwrap_or(Some("gpt-image-1-mini".to_string())).unwrap_or("gpt-image-1-mini".to_string());

    let client = Client::new();
    let res_result: Result<reqwest::Response, reqwest::Error> = client.post("https://api.openai.com/v1/images/generations")
        .bearer_auth(&openai_api_key)
        .json(&json!({
            "model": openai_image_model,
            "prompt": req.aiprompt,
            "n": 1,
            "size": "1024x1024"
        }))
        .send()
        .await;

    match res_result {
        Ok(res) => {
            if res.status().is_success() {
                let image_data: Value = match res.json::<Value>().await {
                    Ok(v) => v,
                    Err(_) => json!({}),
                };
                if let Some(b64_data) = image_data["data"][0]["b64_json"].as_str() {
                    use base64::{Engine as _, engine::general_purpose};
                    match general_purpose::STANDARD.decode(b64_data) {
                        Ok(bytes) => {
                            let filename = format!("ai_{}.png", uuid::Uuid::new_v4());
                            match state.image_storage.save(&filename, &bytes).await {
                                Ok(url) => {
                                    let index = url.find("/content/images").unwrap_or(0);
                                    let relative_path = &url[index..];
                                    Json(json!({
                                        "cartanzaservices": [relative_path]
                                    })).into_response()
                                }
                                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to save image: {}", e)).into_response(),
                            }
                        }
                        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Failed to decode base64 image: {}", e)).into_response(),
                    }
                } else {
                    (StatusCode::INTERNAL_SERVER_ERROR, "Invalid response from OpenAI: missing b64_json").into_response()
                }
            } else {
                let err_text = match res.text().await {
                    Ok(t) => t,
                    Err(_) => "Unknown error".to_string(),
                };
                (StatusCode::INTERNAL_SERVER_ERROR, format!("OpenAI API error: {}", err_text)).into_response()
            }
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("Network error: {}", e)).into_response(),
    }
}
