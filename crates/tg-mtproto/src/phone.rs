//! Country dial-code database, automatic country detection, and smart E.164 phone normalization
//! matching official Telegram Desktop behavior (including Persian/Arabic digits & trunk-zero stripping).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Country {
    pub name: &'static str,
    pub iso: &'static str,
    pub dial_code: &'static str,
}

impl std::fmt::Display for Country {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (+{})", self.name, self.dial_code)
    }
}

pub const COUNTRIES: &[Country] = &[
    Country { name: "Iran", iso: "IR", dial_code: "98" },
    Country { name: "United States", iso: "US", dial_code: "1" },
    Country { name: "Canada", iso: "CA", dial_code: "1" },
    Country { name: "United Kingdom", iso: "GB", dial_code: "44" },
    Country { name: "Germany", iso: "DE", dial_code: "49" },
    Country { name: "Turkey", iso: "TR", dial_code: "90" },
    Country { name: "United Arab Emirates", iso: "AE", dial_code: "971" },
    Country { name: "France", iso: "FR", dial_code: "33" },
    Country { name: "Netherlands", iso: "NL", dial_code: "31" },
    Country { name: "Sweden", iso: "SE", dial_code: "46" },
    Country { name: "Russia", iso: "RU", dial_code: "7" },
    Country { name: "Spain", iso: "ES", dial_code: "34" },
    Country { name: "Italy", iso: "IT", dial_code: "39" },
    Country { name: "Australia", iso: "AU", dial_code: "61" },
    Country { name: "India", iso: "IN", dial_code: "91" },
    Country { name: "China", iso: "CN", dial_code: "86" },
    Country { name: "Japan", iso: "JP", dial_code: "81" },
    Country { name: "South Korea", iso: "KR", dial_code: "82" },
    Country { name: "Brazil", iso: "BR", dial_code: "55" },
    Country { name: "Ukraine", iso: "UA", dial_code: "380" },
    Country { name: "Poland", iso: "PL", dial_code: "48" },
    Country { name: "Switzerland", iso: "CH", dial_code: "41" },
    Country { name: "Austria", iso: "AT", dial_code: "43" },
    Country { name: "Norway", iso: "NO", dial_code: "47" },
    Country { name: "Finland", iso: "FI", dial_code: "358" },
    Country { name: "Iraq", iso: "IQ", dial_code: "964" },
    Country { name: "Afghanistan", iso: "AF", dial_code: "93" },
    Country { name: "Saudi Arabia", iso: "SA", dial_code: "966" },
    Country { name: "Qatar", iso: "QA", dial_code: "974" },
    Country { name: "Armenia", iso: "AM", dial_code: "374" },
    Country { name: "Georgia", iso: "GE", dial_code: "995" },
    Country { name: "Azerbaijan", iso: "AZ", dial_code: "994" },
    Country { name: "Pakistan", iso: "PK", dial_code: "92" },
    Country { name: "Indonesia", iso: "ID", dial_code: "62" },
    Country { name: "Malaysia", iso: "MY", dial_code: "60" },
];

/// Convert Persian (`۰-۹`) and Eastern Arabic (`٠-٩`) digits to ASCII `0-9`.
pub fn normalize_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '۰' | '٠' => '0',
            '۱' | '١' => '1',
            '۲' | '٢' => '2',
            '۳' | '٣' => '3',
            '۴' | '٤' => '4',
            '۵' | '٥' => '5',
            '۶' | '٦' => '6',
            '۷' | '٧' => '7',
            '۸' | '٨' => '8',
            '۹' | '٩' => '9',
            other => other,
        })
        .collect()
}

/// Find the best matching country by dial code prefix (longest match first).
pub fn find_country_by_code(code: &str) -> Option<Country> {
    let digits: String = normalize_digits(code)
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    COUNTRIES
        .iter()
        .copied()
        .find(|c| c.dial_code == digits)
}

/// Detect a country from a full international phone number (e.g. `+98912...` or `0098912...`).
/// Returns `(Country, local_remainder)`.
pub fn detect_country_from_international(raw: &str) -> Option<(Country, String)> {
    let norm = normalize_digits(raw);
    let trimmed = norm.trim();
    let digits_after_prefix: String = if let Some(rest) = trimmed.strip_prefix('+') {
        rest.chars().filter(|c| c.is_ascii_digit()).collect()
    } else if let Some(rest) = trimmed.strip_prefix("00") {
        rest.chars().filter(|c| c.is_ascii_digit()).collect()
    } else {
        return None;
    };

    // Longest dial-code match first (3-digit codes before 2-digit before 1-digit)
    let mut best: Option<Country> = None;
    for &c in COUNTRIES {
        if digits_after_prefix.starts_with(c.dial_code) {
            match best {
                None => best = Some(c),
                Some(prev) if c.dial_code.len() > prev.dial_code.len() => best = Some(c),
                _ => {}
            }
        }
    }

    best.map(|c| {
        let local = digits_after_prefix[c.dial_code.len()..].to_string();
        (c, local)
    })
}

/// Normalize `(country_code, phone_number)` into a clean E.164 international phone string (`+<digits>`).
///
/// Handles:
/// - Persian/Arabic numerals (`۰۹۱۲...` -> `+98912...`)
/// - Spaces, hyphens, parentheses (`(415) 555-0194` -> `+14155550194`)
/// - Leading trunk `0` (`09123456789` with `+98` -> `+989123456789`)
/// - Full international numbers with `+` or `00` (`+44 7700 900123` -> `+447700900123`)
/// - Avoids duplicating the dial code if user already pasted `989123456789` with `+98` selected
pub fn normalize_phone_number(country_code: &str, raw_phone: &str) -> Result<String, &'static str> {
    let norm_phone = normalize_digits(raw_phone);
    let trimmed = norm_phone.trim();

    if trimmed.is_empty() {
        return Err("Please enter your phone number");
    }

    // 1. Explicit international format (`+...` or `00...`)
    if let Some(rest) = trimmed.strip_prefix('+') {
        let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
        return validate_e164(digits);
    }
    if let Some(rest) = trimmed.strip_prefix("00") {
        let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
        return validate_e164(digits);
    }

    // 2. Combine selected country dial code + local phone digits
    let cc_digits: String = normalize_digits(country_code)
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    let local_digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();

    if cc_digits.is_empty() {
        // User cleared country code — treat local digits as full international if long enough
        return validate_e164(local_digits);
    }

    // Strip leading trunk '0' (e.g. Iran 0912..., UK 07700..., Germany 0170...)
    let stripped_local = local_digits.trim_start_matches('0');

    // Avoid double dial code if user pasted e.g. `989123456789` while `+98` is already selected
    let combined = if stripped_local.starts_with(&cc_digits)
        && stripped_local.len() >= cc_digits.len() + 9
    {
        stripped_local.to_string()
    } else {
        format!("{cc_digits}{stripped_local}")
    };

    validate_e164(combined)
}

fn validate_e164(digits: String) -> Result<String, &'static str> {
    if digits.len() < 7 || digits.len() > 15 {
        return Err("Phone number must be 7–15 digits including country code");
    }
    Ok(format!("+{digits}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_iran_local_and_persian_digits() {
        assert_eq!(
            normalize_phone_number("98", "09123456789").unwrap(),
            "+989123456789"
        );
        assert_eq!(
            normalize_phone_number("+98", "912 345 6789").unwrap(),
            "+989123456789"
        );
        assert_eq!(
            normalize_phone_number("98", "۰۹۱۲ ۳۴۵ ۶۷۸۹").unwrap(),
            "+989123456789"
        );
        assert_eq!(
            normalize_phone_number("98", "989123456789").unwrap(),
            "+989123456789"
        );
        assert_eq!(
            normalize_phone_number("1", "00989123456789").unwrap(),
            "+989123456789"
        );
    }

    #[test]
    fn test_us_uk_and_international_override() {
        assert_eq!(
            normalize_phone_number("1", "(415) 555-0194").unwrap(),
            "+14155550194"
        );
        assert_eq!(
            normalize_phone_number("44", "07700 900123").unwrap(),
            "+447700900123"
        );
        assert_eq!(
            normalize_phone_number("98", "+1 415 555 0194").unwrap(),
            "+14155550194"
        );
    }

    #[test]
    fn test_detect_country() {
        let (c, rem) = detect_country_from_international("+989123456789").unwrap();
        assert_eq!(c.iso, "IR");
        assert_eq!(rem, "9123456789");

        let (c2, rem2) = detect_country_from_international("+971501234567").unwrap();
        assert_eq!(c2.iso, "AE");
        assert_eq!(rem2, "501234567");
    }
}
