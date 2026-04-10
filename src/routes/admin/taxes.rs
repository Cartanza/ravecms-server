//! Admin taxes route - Tax configuration.
//! 
//! Handles tax rates and tax zone configuration.

use crate::models::*;
use crate::render_template;
use axum::{
    extract::{State, Path},
    http::HeaderMap,
    response::{Html, IntoResponse},
    Form,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

#[derive(sqlx::FromRow, Debug)]
struct CartanzaSetting {
    value: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TaxRule {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub rate: serde_json::Value,
    #[serde(default)]
    pub applies_to: String, // e.g. "sub_total_without_shipping", "sub_total_only"
    #[serde(default)]
    pub defined_by: String, // e.g. "billing_address", "shipping_address"
    #[serde(default)]
    pub regions: Vec<Region>,
    #[serde(default)]
    pub editing: bool,
}

fn default_true() -> bool { true }

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Region {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TaxesConfig {
    #[serde(default)]
    pub taxes_enabled: bool,
    #[serde(default)]
    pub rules: Vec<TaxRule>,
}

pub struct TaxRuleForm {
    pub _id: String,
    pub name: String,
    pub enabled: bool,
    pub rate: serde_json::Value,
    pub applies_to: String,
    pub defined_by: String,
    pub region_codes: Vec<String>,
    pub region_names: Vec<String>,
    pub taxes_enabled: bool,
    pub editing: bool,
}

impl TaxRuleForm {
    pub fn from_params(params: Vec<(String, String)>) -> Self {
        let mut _id = String::new();
        let mut name = String::new();
        let mut enabled = false;
        let mut rate_str = String::new();
        let mut applies_to = String::new();
        let mut defined_by = String::new();
        let mut region_codes = Vec::new();
        let mut region_names = Vec::new();
        let mut taxes_enabled = false;
        let mut editing = false;

        for (k, v) in params {
            match k.as_str() {
                "id" => _id = v,
                "name" => name = v,
                "enabled" => enabled = v == "true" || v == "on",
                "rate" => rate_str = v,
                "applies_to" => applies_to = v,
                "defined_by" => defined_by = v,
                "region_codes" | "region_codes[]" => region_codes.push(v),
                "region_names" | "region_names[]" => region_names.push(v),
                "taxes_enabled" => taxes_enabled = v == "true" || v == "on",
                "editing" => editing = v == "true" || v == "on",
                _ => {}
            }
        }

        let rate = if let Ok(n) = rate_str.parse::<f64>() {
            json!(n)
        } else {
            json!(rate_str)
        };

        Self {
            _id,
            name,
            enabled,
            rate,
            applies_to,
            defined_by,
            region_codes,
            region_names,
            taxes_enabled,
            editing,
        }
    }
}

#[derive(sqlx::FromRow, Debug, Serialize, Deserialize)]
pub struct DBRegion {
    pub code: String,
    pub name: String,
}

pub async fn get_taxes(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let config = get_taxes_config(&state).await;
    let rule_count = config.rules.len();

    let data = json!({
        "taxes_enabled": config.taxes_enabled,
        "rules": config.rules,
        "rule_count": rule_count,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/taxes/list"
    } else {
        "admin/templates/commerce/taxes/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn edit_tax_rule(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let config = get_taxes_config(&state).await;
    let rule = config.rules.iter().find(|r| r.id == id).cloned();

    let all_regions = sqlx::query_as!(
        DBRegion,
        r#"SELECT code, name FROM cartanza_regions ORDER BY name ASC"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let data = json!({
        "rule": rule,
        "is_new": false,
        "taxes_enabled": config.taxes_enabled,
        "all_regions": all_regions,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/taxes/edit"
    } else {
        "admin/templates/commerce/taxes/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn new_tax_rule(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let config = get_taxes_config(&state).await;
    
    let all_regions = sqlx::query_as!(
        DBRegion,
        r#"SELECT code, name FROM cartanza_regions ORDER BY name ASC"#
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let data = json!({
        "rule": {
            "id": "new",
            "name": "",
            "enabled": true,
            "rate": 0.0,
            "applies_to": "sub_total_without_shipping",
            "defined_by": "billing_address",
            "regions": [],
            "editing": false
        },
        "is_new": true,
        "taxes_enabled": config.taxes_enabled,
        "all_regions": all_regions,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/taxes/edit"
    } else {
        "admin/templates/commerce/taxes/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn create_tax_rule(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(params): Form<Vec<(String, String)>>,
) -> impl IntoResponse {
    let form = TaxRuleForm::from_params(params);
    process_tax_update(state, headers, "new".to_string(), form).await
}

pub async fn update_tax_rule(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(params): Form<Vec<(String, String)>>,
) -> impl IntoResponse {
    let form = TaxRuleForm::from_params(params);
    process_tax_update(state, headers, id, form).await
}

async fn process_tax_update(
    state: Arc<AppState>,
    _headers: HeaderMap,
    id: String,
    form: TaxRuleForm,
) -> impl IntoResponse {
    let mut config = get_taxes_config(&state).await;
    
    // Update global toggle
    config.taxes_enabled = form.taxes_enabled;

    let mut regions = Vec::new();
    for (i, code) in form.region_codes.iter().enumerate() {
        regions.push(Region {
            code: code.clone(),
            name: form.region_names.get(i).cloned().unwrap_or_default(),
        });
    }

    let rule_id = if id == "new" { Uuid::new_v4().to_string() } else { id.clone() };
    
    let new_rule = TaxRule {
        id: rule_id.clone(),
        name: form.name,
        enabled: form.enabled,
        rate: form.rate,
        applies_to: form.applies_to,
        defined_by: form.defined_by,
        regions,
        editing: form.editing,
    };

    if id == "new" {
        config.rules.push(new_rule);
    } else if let Some(idx) = config.rules.iter().position(|r| r.id == id) {
        config.rules[idx] = new_rule;
    }

    save_taxes_config(&state, &config).await;

    // Return to list
    let rule_count = config.rules.len();
    let data = json!({
        "taxes_enabled": config.taxes_enabled,
        "rules": config.rules,
        "rule_count": rule_count,
    });
    
    let rendered = render_template(&state, "admin/templates/commerce/taxes/list", data, None, None, None).await;
    Html(rendered)
}

pub async fn toggle_taxes_global(
    State(state): State<Arc<AppState>>,
    Form(params): Form<Vec<(String, String)>>,
) -> impl IntoResponse {
    let mut config = get_taxes_config(&state).await;
    
    // Check if the parameter was sent (HTMX sends checkbox values if they are checked)
    let mut sent_enabled = false;
    for (name, value) in &params {
        if name == "taxes_enabled" {
            config.taxes_enabled = value == "true" || value == "on";
            sent_enabled = true;
            break;
        }
    }

    // If it wasn't sent, and this was a toggle request, it likely means it was unchecked
    if !sent_enabled {
        config.taxes_enabled = !config.taxes_enabled;
    }

    save_taxes_config(&state, &config).await;

    let data = json!({
        "taxes_enabled": config.taxes_enabled,
        "rules": config.rules,
        "rule_count": config.rules.len(),
    });
    let rendered = render_template(&state, "admin/templates/commerce/taxes/list", data, None, None, None).await;
    Html(rendered)
}

pub async fn toggle_tax_rule(
    State(state): State<Arc<AppState>>,
    _headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let mut config = get_taxes_config(&state).await;
    if let Some(idx) = config.rules.iter().position(|r| r.id == id) {
        config.rules[idx].enabled = !config.rules[idx].enabled;
        save_taxes_config(&state, &config).await;
    }

    let data = json!({
        "taxes_enabled": config.taxes_enabled,
        "rules": config.rules,
        "rule_count": config.rules.len(),
    });
    let rendered = render_template(&state, "admin/templates/commerce/taxes/list", data, None, None, None).await;
    Html(rendered)
}

pub async fn delete_tax_rule(
    State(state): State<Arc<AppState>>,
    _headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let mut config = get_taxes_config(&state).await;
    config.rules.retain(|r| r.id != id);
    save_taxes_config(&state, &config).await;

    let data = json!({
        "taxes_enabled": config.taxes_enabled,
        "rules": config.rules,
        "rule_count": config.rules.len(),
    });
    let rendered = render_template(&state, "admin/templates/commerce/taxes/list", data, None, None, None).await;
    Html(rendered)
}

async fn get_taxes_config(state: &AppState) -> TaxesConfig {
    let setting = sqlx::query_as!(
        CartanzaSetting,
        r#"SELECT value FROM cartanza_settings WHERE `key` = 'rules'"#
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let raw_val = setting.and_then(|s| s.value).unwrap_or_else(|| "{}".to_string());
    
    let mut config: TaxesConfig = match serde_json::from_str(&raw_val) {
        Ok(c) => c,
        Err(_) => {
            // Try to see if it's just the rules array (legacy or misconfigured)
            if let Ok(rules) = serde_json::from_str::<Vec<TaxRule>>(&raw_val) {
                TaxesConfig { taxes_enabled: false, rules }
            } else {
                TaxesConfig { taxes_enabled: false, rules: Vec::new() }
            }
        }
    };

    // Ensure IDs exist for all rules
    let mut updated = false;
    for rule in &mut config.rules {
        if rule.id.is_empty() {
            rule.id = Uuid::new_v4().to_string();
            updated = true;
        }
    }

    if updated {
        save_taxes_config(state, &config).await;
    }

    config
}

async fn save_taxes_config(state: &AppState, config: &TaxesConfig) {
    let json_val = serde_json::to_string(config).unwrap_or_else(|_| "{}".to_string());
    
    let res = sqlx::query!(
        r#"UPDATE cartanza_settings SET value = ? WHERE `key` = 'rules'"#,
        json_val
    )
    .execute(&state.db)
    .await;

    match res {
        Ok(r) if r.rows_affected() == 0 => {
            let ins_res = sqlx::query!(
                r#"INSERT INTO cartanza_settings (`key`, value) VALUES ('rules', ?)"#,
                json_val
            )
            .execute(&state.db)
            .await;
            if let Err(e) = ins_res {
                println!("DEBUG: Failed to insert taxes config: {}", e);
            }
        },
        Ok(_) => {},
        Err(e) => {
            println!("DEBUG: Failed to update taxes config: {}", e);
        }
    }
}
