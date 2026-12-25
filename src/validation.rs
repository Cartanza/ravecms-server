use regex::Regex;
use std::sync::LazyLock;

static RE_NAME_CITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9\s\-\.,']+$").unwrap());
static RE_ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9\s\-\.,'#]+$").unwrap());
static RE_ZIP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9\s\-]+$").unwrap());
static RE_PHONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9\-\+\s\(\)\.]+$").unwrap());
static RE_EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\w!#$%&'*+/=?`{|}~^-]+(?:\.[\w!#$%&'*+/=?`{|}~^-]+)*@(?:[a-zA-Z0-9-]+\.)+[a-zA-Z]{2,6}$").unwrap()
});
static RE_SLUG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9-]+$").unwrap());
static RE_UUID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9-]{32,36}$").unwrap());
static RE_INTEGRITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{13}:[a-f0-9]{32}:[a-f0-9]{64}$").unwrap());
static RE_JWT_PART: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").unwrap());
static RE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9_-]+$").unwrap());
static RE_ALNUM_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9\s]+$").unwrap());
static RE_HTML_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());

/// Validates that the input contains only alphanumeric characters, spaces, and basic punctuation (.,-').
/// Used for Names and Cities.
pub fn validate_name_city(input: &str) -> bool {
    RE_NAME_CITY.is_match(input)
}

/// Validates that the input contains only alphanumeric characters, spaces, and basic punctuation (.,-'#).
/// Used for Street Addresses.
pub fn validate_address(input: &str) -> bool {
    RE_ADDRESS.is_match(input)
}

/// Validates Zip/Postal codes: Alphanumeric, spaces, and dashes.
pub fn validate_zip(input: &str) -> bool {
    RE_ZIP.is_match(input)
}

/// Validates Phone numbers: Numeric, spaces, +, -, (), .
pub fn validate_phone(input: &str) -> bool {
    RE_PHONE.is_match(input)
}

/// Validates Email addresses using a standard regex pattern.
pub fn validate_email(input: &str) -> bool {
    RE_EMAIL.is_match(input)
}

/// Validates Post Slugs: lowercase alphanumeric and dashes only.
pub fn validate_slug(input: &str) -> bool {
    RE_SLUG.is_match(input)
}

/// Validates UUIDs or simple 32-char hex strings.
pub fn validate_uuid(input: &str) -> bool {
    RE_UUID.is_match(input)
}

/// Validates integrity token format: timestamp:hash:signature
/// Used for Ghost's member authentication fraud prevention.
/// Format: 13-digit-timestamp:32-char-hash:64-char-signature
pub fn validate_integrity_token(input: &str) -> bool {
    RE_INTEGRITY.is_match(input)
}

/// Validates JWT token format: header.payload.signature
/// Each part is base64url encoded.
pub fn validate_jwt(input: &str) -> bool {
    let mut count = 0;
    for part in input.split('.') {
        count += 1;
        if count > 3 || part.is_empty() || !RE_JWT_PART.is_match(part) {
            return false;
        }
    }
    count == 3
}

/// Validates IDs/Codes: alphanumeric, dashes, and underscores.
pub fn validate_code(input: &str) -> bool {
    RE_CODE.is_match(input)
}

/// Validates alphanumeric characters and spaces only.
pub fn validate_alphanumeric_space(input: &str) -> bool {
    RE_ALNUM_SPACE.is_match(input)
}

/// Removes HTML tags from input string to prevents XSS.
/// Note: This is a basic sanitizer. For full protection consider using a dedicated library like `ammonia`.
pub fn sanitize_html(input: &str) -> String {
    RE_HTML_TAG.replace_all(input, "").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_name_city() {
        assert!(validate_name_city("John Doe"));
        assert!(validate_name_city("O'Connor-Smith"));
        assert!(validate_name_city("St. Louis"));
        assert!(!validate_name_city("<script>"));
        assert!(!validate_name_city("User@Name"));
    }

    #[test]
    fn test_address() {
        assert!(validate_address("123 Main St."));
        assert!(validate_address("Apt #42"));
        assert!(!validate_address("<script>"));
    }

    #[test]
    fn test_zip() {
        assert!(validate_zip("90210"));
        assert!(validate_zip("M5V 2H1"));
        assert!(validate_zip("12345-6789"));
        assert!(!validate_zip("123$45"));
    }

    #[test]
    fn test_phone() {
        assert!(validate_phone("555-1234"));
        assert!(validate_phone("+1 (555) 123-4567"));
        assert!(!validate_phone("abc"));
    }

    #[test]
    fn test_email() {
        assert!(validate_email("test@example.com"));
        assert!(validate_email("user.name+tag@sub.domain.co.uk"));
        assert!(!validate_email("plainaddress"));
        assert!(!validate_email("@missinguser.com"));
        assert!(!validate_email("missingat.com"));
    }

    #[test]
    fn test_slug() {
        assert!(validate_slug("hello-world"));
        assert!(validate_slug("post-123"));
        assert!(!validate_slug("Hello World!")); // Spaces and caps
    }

    #[test]
    fn test_uuid() {
        assert!(validate_uuid("550e8400-e29b-41d4-a716-446655440000")); // Standard UUID
        assert!(validate_uuid("550e8400e29b41d4a716446655440000")); // Hex
        assert!(!validate_uuid("short"));
        assert!(!validate_uuid("!@#$"));
    }

    #[test]
    fn test_sanitize() {
        assert_eq!(sanitize_html("<p>Hello</p>"), "Hello");
        assert_eq!(
            sanitize_html("<script>alert('xss')</script>"),
            "alert('xss')"
        );
        assert_eq!(sanitize_html("Normal text"), "Normal text");
    }
}
