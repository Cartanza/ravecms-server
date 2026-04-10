//! Checkout validation.
//!
//! Validates checkout input data.

use crate::models::*;
use serde_json::json;

pub fn validate_address(addr: &CartanzaAddress) -> Vec<serde_json::Value> {
    let mut errors = Vec::new();

    if addr
        .first_name
        .as_ref()
        .map(|s| s.is_empty())
        .unwrap_or(true)
    {
        errors.push(json!({"name": "first_name", "message": "First name is required."}));
    }
    if addr
        .last_name
        .as_ref()
        .map(|s| s.is_empty())
        .unwrap_or(true)
    {
        errors.push(json!({"name": "last_name", "message": "Last name is required."}));
    }
    if addr.address1.as_ref().map(|s| s.is_empty()).unwrap_or(true) {
        errors.push(json!({"name": "address1", "message": "Address is required."}));
    }
    if addr.city.as_ref().map(|s| s.is_empty()).unwrap_or(true) {
        errors.push(json!({"name": "city", "message": "City is required."}));
    }
    if addr.zip.as_ref().map(|s| s.is_empty()).unwrap_or(true) {
        errors.push(json!({"name": "zip", "message": "Zip/Postal code is required."}));
    }
    if addr.country.as_ref().map(|s| s.is_empty()).unwrap_or(true) {
        errors.push(json!({"name": "country", "message": "Country is required."}));
    }

    if addr
        .first_name
        .as_ref()
        .map(|s| !crate::validation::validate_name_city(s))
        .unwrap_or(false)
    {
        errors.push(
            json!({"name": "first_name", "message": "First name contains invalid characters."}),
        );
    }
    if addr
        .last_name
        .as_ref()
        .map(|s| !crate::validation::validate_name_city(s))
        .unwrap_or(false)
    {
        errors.push(
            json!({"name": "last_name", "message": "Last name contains invalid characters."}),
        );
    }
    if addr
        .address1
        .as_ref()
        .map(|s| !crate::validation::validate_address(s))
        .unwrap_or(false)
    {
        errors.push(json!({"name": "address1", "message": "Address contains invalid characters."}));
    }
    if addr
        .address2
        .as_ref()
        .map(|s| !s.is_empty() && !crate::validation::validate_address(s))
        .unwrap_or(false)
    {
        errors
            .push(json!({"name": "address2", "message": "Apt/Suite contains invalid characters."}));
    }
    if addr
        .city
        .as_ref()
        .map(|s| !crate::validation::validate_name_city(s))
        .unwrap_or(false)
    {
        errors.push(json!({"name": "city", "message": "City contains invalid characters."}));
    }
    if addr
        .zip
        .as_ref()
        .map(|s| !crate::validation::validate_zip(s))
        .unwrap_or(false)
    {
        errors.push(json!({"name": "zip", "message": "Zip contains invalid characters."}));
    }
    if addr
        .phone
        .as_ref()
        .map(|s| !s.is_empty() && !crate::validation::validate_phone(s))
        .unwrap_or(false)
    {
        errors.push(json!({"name": "phone", "message": "Phone number invalid."}));
    }

    if addr
        .first_name
        .as_ref()
        .map(|s| s.len() > 100)
        .unwrap_or(false)
    {
        errors.push(json!({"name": "first_name", "message": "First name too long."}));
    }
    if addr
        .last_name
        .as_ref()
        .map(|s| s.len() > 100)
        .unwrap_or(false)
    {
        errors.push(json!({"name": "last_name", "message": "Last name too long."}));
    }
    if addr
        .address1
        .as_ref()
        .map(|s| s.len() > 200)
        .unwrap_or(false)
    {
        errors.push(json!({"name": "address1", "message": "Address too long."}));
    }
    if addr.city.as_ref().map(|s| s.len() > 100).unwrap_or(false) {
        errors.push(json!({"name": "city", "message": "City too long."}));
    }

    if let Some(country) = &addr.country {
        if country == "United States" {
            if let Some(z) = &addr.zip {
                if z.len() != 5 || !z.chars().all(char::is_numeric) {
                    errors.push(
                        json!({"name": "zip", "message": "Invalid Zip Code (5 digits required)."}),
                    );
                }
            }
        }
    }

    errors
}
