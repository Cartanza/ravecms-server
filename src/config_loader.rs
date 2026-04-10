use serde_json::Value;
use std::fs;

pub fn load_default_config() -> Value {
    let paths = [
        "src/shared/config/default.json",
        "/app/config/default.json",
        "config/default.json",
    ];

    for path in paths {
        if let Ok(content) = fs::read_to_string(path) {
            return serde_json::from_str(&content).unwrap_or(Value::Null);
        }
    }
    Value::Null
}

pub fn load_config(theme_name: &str) -> Value {
    let config_path = format!("content/themes/{}/package.json", theme_name);
    match fs::read_to_string(config_path) {
        Ok(content) => {
            let json: Value = serde_json::from_str(&content).unwrap_or(Value::Null);
            json.get("config").cloned().unwrap_or(Value::Null)
        }
        Err(_) => Value::Null,
    }
}
