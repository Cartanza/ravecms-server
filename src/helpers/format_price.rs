//! Handlebars helper for formatting prices.
//! Converts integer values (in cents) to formatted currency.
//!
//! Usage: `{{format_price 1234}}` outputs `$12.34`
//!        `{{format_price 1234 "EUR"}}` outputs `€12.34`
//!        `{{format_price 1234 "JPY"}}` outputs `¥123`

use handlebars::{Context, Helper, HelperResult, Output, RenderContext};

struct CurrencyInfo {
    symbol: &'static str,
    decimals: u32,
    symbol_first: bool,
    divisor: u32, // Divisor to convert from stored cents to display units
}

fn get_currency_info(code: &str) -> CurrencyInfo {
    match code.to_uppercase().as_str() {
        "USD" | "CAD" | "AUD" | "NZD" | "MXN" | "SGD" | "HKD" | "KRW" => CurrencyInfo {
            symbol: "$",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
        "EUR" => CurrencyInfo {
            symbol: "€",
            decimals: 2,
            symbol_first: false,
            divisor: 100,
        },
        "GBP" => CurrencyInfo {
            symbol: "£",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
        "JPY" | "CNY" => CurrencyInfo {
            symbol: "¥",
            decimals: 0,
            symbol_first: true,
            divisor: 100,
        },
        "INR" => CurrencyInfo {
            symbol: "₹",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
        "BRL" => CurrencyInfo {
            symbol: "R$",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
        "CHF" => CurrencyInfo {
            symbol: "CHF",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
        "SEK" | "NOK" | "DKK" => CurrencyInfo {
            symbol: "kr",
            decimals: 2,
            symbol_first: false,
            divisor: 100,
        },
        "PLN" => CurrencyInfo {
            symbol: "zł",
            decimals: 2,
            symbol_first: false,
            divisor: 100,
        },
        "THB" => CurrencyInfo {
            symbol: "฿",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
        "ZAR" => CurrencyInfo {
            symbol: "R",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
        _ => CurrencyInfo {
            symbol: "$",
            decimals: 2,
            symbol_first: true,
            divisor: 100,
        },
    }
}

pub fn format_price_helper<'reg, 'rc>(
    h: &Helper<'rc>,
    _: &'reg handlebars::Handlebars<'reg>,
    _: &'rc Context,
    _: &mut RenderContext<'reg, 'rc>,
    out: &mut dyn Output,
) -> HelperResult {
    let price_raw = h.param(0).and_then(|v| v.value().as_i64()).unwrap_or(0);
    let currency = h.param(1).and_then(|v| v.value().as_str()).unwrap_or("USD");

    let currency_info = get_currency_info(currency);
    let price_float = price_raw as f64 / currency_info.divisor as f64;

    let formatted = match currency_info.symbol_first {
        true => format!(
            "{}{:.width$}",
            currency_info.symbol,
            price_float,
            width = currency_info.decimals as usize
        ),
        false => format!(
            "{:.width$}{}",
            price_float,
            currency_info.symbol,
            width = currency_info.decimals as usize
        ),
    };

    out.write(&formatted)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use handlebars::Handlebars;
    use serde_json::json;

    #[test]
    fn test_format_price_helper_default() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("format_price", Box::new(format_price_helper));

        assert_eq!(
            hbs.render_template("{{format_price 100}}", &json!({}))
                .unwrap(), "$1.00"
        );
        assert_eq!(
            hbs.render_template("{{format_price 1234}}", &json!({}))
                .unwrap(), "$12.34"
        );
        assert_eq!(
            hbs.render_template("{{format_price 0}}", &json!({}))
                .unwrap(), "$0.00"
        );
    }

    #[test]
    fn test_format_price_helper_usd() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("format_price", Box::new(format_price_helper));

        assert_eq!(
            hbs.render_template("{{format_price 1234 \"USD\"}}", &json!({}))
                .unwrap(),
            "$12.34"
        );
    }

    #[test]
    fn test_format_price_helper_eur() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("format_price", Box::new(format_price_helper));

        assert_eq!(
            hbs.render_template("{{format_price 1234 \"EUR\"}}", &json!({}))
                .unwrap(), "12.34€"
        );
    }

    #[test]
    fn test_format_price_helper_gbp() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("format_price", Box::new(format_price_helper));

        assert_eq!(
            hbs.render_template("{{format_price 1234 \"GBP\"}}", &json!({}))
                .unwrap(),
            "£12.34"
        );
    }

    #[test]
    fn test_format_price_helper_jpy() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("format_price", Box::new(format_price_helper));

        // JPY stored in same "cents" format, displayed without decimals
        // 1234 stored = 12.34 units = ¥12
        assert_eq!(
            hbs.render_template("{{format_price 1234 \"JPY\"}}", &json!({}))
                .unwrap(), "¥12"
        );
        assert_eq!(
            hbs.render_template("{{format_price 100 \"JPY\"}}", &json!({}))
                .unwrap(), "¥1"
        );
    }

    #[test]
    fn test_format_price_helper_cad() {
        let mut hbs = Handlebars::new();
        hbs.register_helper("format_price", Box::new(format_price_helper));

        assert_eq!(
            hbs.render_template("{{format_price 1234 \"CAD\"}}", &json!({}))
                .unwrap(),
            "$12.34"
        );
    }
}
