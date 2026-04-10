use crate::models::{AppState, Member};
use axum::{
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use serde_json::json;


pub async fn render_error(
    state: &AppState,
    status: StatusCode,
    message: &str,
    member: Option<Member>,
) -> Response {
    render_error_with_locale(state, status, message, member, None).await
}

pub async fn render_error_with_locale(
    state: &AppState,
    status: StatusCode,
    message: &str,
    member: Option<Member>,
    locale: Option<String>,
) -> Response {
    let data = json!({
        "statusCode": status.as_u16(),
        "message": message,
        "errorDetails": []
    });

    let rendered = crate::render_template_with_locale(state, "error/error", data, None, member, None, locale).await;

    (status, Html(rendered)).into_response()
}
