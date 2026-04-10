//! Admin shipping route - Shipping configuration.
//! 
//! Handles shipping zones and rates configuration.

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
pub struct Zone {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub countries: Vec<Country>,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub rates: Vec<Rate>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Country {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub code: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Rate {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub dollar_min: Option<String>,
    #[serde(default)]
    pub dollar_max: Option<String>,
    #[serde(default)]
    pub dollar_rate: String,
}

pub struct ZoneForm {
    pub _id: String,
    pub name: String,
    pub mode: String,
    pub country_codes: Vec<String>,
    pub country_names: Vec<String>,
    pub rate_names: Vec<String>,
    pub rate_mins: Vec<String>,
    pub rate_maxes: Vec<String>,
    pub rate_values: Vec<String>,
}

impl ZoneForm {
    pub fn from_params(params: Vec<(String, String)>) -> Self {
        let mut _id = String::new();
        let mut name = String::new();
        let mut mode = String::new();
        let mut country_codes = Vec::new();
        let mut country_names = Vec::new();
        let mut rate_names = Vec::new();
        let mut rate_mins = Vec::new();
        let mut rate_maxes = Vec::new();
        let mut rate_values = Vec::new();

        for (k, v) in params {
            match k.as_str() {
                "id" => _id = v,
                "name" => name = v,
                "mode" => mode = v,
                "country_codes" | "country_codes[]" => country_codes.push(v),
                "country_names" | "country_names[]" => country_names.push(v),
                "rate_names" | "rate_names[]" => rate_names.push(v),
                "rate_mins" | "rate_mins[]" => rate_mins.push(v),
                "rate_maxes" | "rate_maxes[]" => rate_maxes.push(v),
                "rate_values" | "rate_values[]" => rate_values.push(v),
                _ => {}
            }
        }

        Self {
            _id,
            name,
            mode,
            country_codes,
            country_names,
            rate_names,
            rate_mins,
            rate_maxes,
            rate_values,
        }
    }
}

pub async fn get_shipping(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let zones = get_all_zones(&state).await;
    let zone_count = zones.len();

    let data = json!({
        "zones": zones,
        "zone_count": zone_count,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/shipping/list"
    } else {
        "admin/templates/commerce/shipping/index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn edit_zone(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let zones = get_all_zones(&state).await;
    let zone = zones.iter().find(|z| z.id == id).cloned();

    let data = json!({
        "zone": zone,
        "is_new": false,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/shipping/edit"
    } else {
        "admin/templates/commerce/shipping/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn new_zone(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let data = json!({
        "zone": {
            "id": "new",
            "name": "",
            "countries": [],
            "mode": "Ship",
            "rates": []
        },
        "is_new": true,
    });

    let is_htmx = headers.contains_key("hx-request");
    let template = if is_htmx {
        "admin/templates/commerce/shipping/edit"
    } else {
        "admin/templates/commerce/shipping/edit_index"
    };

    let rendered = render_template(&state, template, data, None, None, None).await;
    Html(rendered)
}

pub async fn create_zone(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(params): Form<Vec<(String, String)>>,
) -> impl IntoResponse {
    let form = ZoneForm::from_params(params);
    process_zone_update(state, headers, "new".to_string(), form).await
}

pub async fn update_zone(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(params): Form<Vec<(String, String)>>,
) -> impl IntoResponse {
    let form = ZoneForm::from_params(params);
    process_zone_update(state, headers, id, form).await
}

async fn process_zone_update(
    state: Arc<AppState>,
    _headers: HeaderMap,
    id: String,
    form: ZoneForm,
) -> impl IntoResponse {
    let mut zones = get_all_zones(&state).await;
    
    let mut countries = Vec::new();
    for (i, code) in form.country_codes.iter().enumerate() {
        countries.push(Country {
            code: code.clone(),
            name: form.country_names.get(i).cloned().unwrap_or_default(),
        });
    }

    let mut rates = Vec::new();
    for (i, name) in form.rate_names.iter().enumerate() {
        rates.push(Rate {
            name: name.clone(),
            dollar_min: form.rate_mins.get(i).filter(|s| !s.is_empty()).cloned(),
            dollar_max: form.rate_maxes.get(i).filter(|s| !s.is_empty()).cloned(),
            dollar_rate: form.rate_values.get(i).cloned().unwrap_or_else(|| "0.00".to_string()),
        });
    }

    let zone_id = if id == "new" { Uuid::new_v4().to_string() } else { id.clone() };
    
    let new_zone = Zone {
        id: zone_id.clone(),
        name: form.name,
        mode: form.mode,
        countries,
        rates,
    };

    if id == "new" {
        zones.push(new_zone);
    } else if let Some(idx) = zones.iter().position(|z| z.id == id) {
        zones[idx] = new_zone;
    }

    save_zones(&state, &zones).await;

    // Return to list
    let zone_count = zones.len();
    let data = json!({
        "zones": zones,
        "zone_count": zone_count,
    });
    
    let rendered = render_template(&state, "admin/templates/commerce/shipping/list", data, None, None, None).await;
    Html(rendered)
}

pub async fn delete_zone(
    State(state): State<Arc<AppState>>,
    _headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let mut zones = get_all_zones(&state).await;
    zones.retain(|z| z.id != id);
    save_zones(&state, &zones).await;

    let data = json!({
        "zones": zones,
        "zone_count": zones.len(),
    });
    let rendered = render_template(&state, "admin/templates/commerce/shipping/list", data, None, None, None).await;
    Html(rendered)
}

async fn get_all_zones(state: &AppState) -> Vec<Zone> {
    let setting = sqlx::query_as!(
        CartanzaSetting,
        r#"SELECT value FROM cartanza_settings WHERE `key` = 'zones'"#
    )
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let raw_val = setting.and_then(|s| s.value).unwrap_or_else(|| "[]".to_string());
    
    let mut zones: Vec<Zone> = match serde_json::from_str(&raw_val) {
        Ok(z) => z,
        Err(e) => {
            println!("DEBUG: failed to deserialize zones: {}. Raw: {}", e, raw_val);
            Vec::new()
        }
    };

    // Ensure IDs exist for all zones (critical for editing) and normalize modes
    let mut updated = false;
    for zone in &mut zones {
        if zone.id.is_empty() {
            zone.id = Uuid::new_v4().to_string();
            updated = true;
        }
        // Normalize old "price" mode to "Ship"
        if zone.mode == "price" {
            zone.mode = "Ship".to_string();
            updated = true;
        }
    }

    if updated {
        save_zones(state, &zones).await;
    }

    zones
}

async fn save_zones(state: &AppState, zones: &Vec<Zone>) {
    let json_val = serde_json::to_string(zones).unwrap_or_else(|_| "[]".to_string());
    
    // Attempt explicit update first to avoid primary key/unique issues with INSERT
    let res = sqlx::query!(
        r#"UPDATE cartanza_settings SET value = ? WHERE `key` = 'zones'"#,
        json_val
    )
    .execute(&state.db)
    .await;

    match res {
        Ok(r) if r.rows_affected() == 0 => {
            // Record doesn't exist, insert it
            let ins_res = sqlx::query!(
                r#"INSERT INTO cartanza_settings (`key`, value) VALUES ('zones', ?)"#,
                json_val
            )
            .execute(&state.db)
            .await;
            if let Err(e) = ins_res {
                println!("DEBUG: Failed to insert zones: {}", e);
            }
        },
        Ok(_) => {
            println!("DEBUG: Successfully updated zones in db");
        },
        Err(e) => {
            println!("DEBUG: Failed to update zones: {}", e);
        }
    }
}
