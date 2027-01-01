//! Multi-currency detection and integer minor-unit amount extraction.
//!
//! Pure, panic-free, rule-based (`LazyLock<Regex>` + checked integer math).
//! Defaults to `"INR"` when no currency marker is found.

use std::sync::LazyLock;

use regex::Regex;

/// Recognizes currency symbols, regional abbreviations, and ISO-4217 codes
/// at word boundaries (case-insensitive for unambiguous codes; uppercase-only
/// for English-word ISO codes to avoid false positives).
///
/// Prefixed dollar variants (`US$`, `S$`, `C$`, `A$`) appear at an earlier byte
/// offset than bare `$`, so leftmost-first matching selects them ahead of `$`.
static CURRENCY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i:₹|€|£|¥|\bUS\$|\bS\$|\bC\$|\bA\$|\$|\bRs(?:\.|[0-9]|\b)|\bDhs(?:\.|\b)|\b(?:INR|USD|EUR|GBP|AED|SGD|SAR|QAR|OMR|KWD|BHD|JOD|JPY|CAD|AUD|THB|NPR|BDT|LKR|MYR|CHF|IDR|VND|CLP|BRL|ZAR|SEK|NOK|DKK|CNY|HKD|NZD|PKR|TZS|KES|NGN)\b)|(?-i:\b(?:ALL|TRY|TOP|CUP|NAD|PEN|SOS|GEL|MAD|BOB|BAM)\b)",
    )
    .expect("static currency regex")
});

/// `<currency> <amount>` (e.g. `USD 25.00`, `S$15.50`, `₹1,200`, `Rs500`).
static PREFIX_AMOUNT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i:(₹|€|£|¥|\bUS\$|\bS\$|\bC\$|\bA\$|\$|\bRs\.?|\bDhs\.?|\b(?:INR|USD|EUR|GBP|AED|SGD|SAR|QAR|OMR|KWD|BHD|JOD|JPY|CAD|AUD|THB|NPR|BDT|LKR|MYR|CHF|IDR|VND|CLP|BRL|ZAR|SEK|NOK|DKK|CNY|HKD|NZD|PKR|TZS|KES|NGN)|(?-i:\b(?:ALL|TRY|TOP|CUP|NAD|PEN|SOS|GEL|MAD|BOB|BAM)\b)))[ \t\n\x0B\f\r\u{00A0}\u{202F}]*((?:[0-9]+(?:[,'\u{2019}\u{00A0}\u{202F}.][0-9]+)*|\.[0-9]+))",
    )
    .expect("static prefix amount regex")
});

/// `<amount> <currency>` (e.g. `25.00 USD`, `500 INR`, `120 AED`, `500₹`).
static SUFFIX_AMOUNT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i:((?:[0-9]+(?:[,'\u{2019}\u{00A0}\u{202F}.][0-9]+)*|\.[0-9]+))[ \t\n\x0B\f\r\u{00A0}\u{202F}]*(₹|€|£|¥|\bUS\$|\bS\$|\bC\$|\bA\$|\$|\bRs(?:\.|\b)|\bDhs(?:\.|\b)|\b(?:INR|USD|EUR|GBP|AED|SGD|SAR|QAR|OMR|KWD|BHD|JOD|JPY|CAD|AUD|THB|NPR|BDT|LKR|MYR|CHF|IDR|VND|CLP|BRL|ZAR|SEK|NOK|DKK|CNY|HKD|NZD|PKR|TZS|KES|NGN)\b|(?-i:\b(?:ALL|TRY|TOP|CUP|NAD|PEN|SOS|GEL|MAD|BOB|BAM)\b)))",
    )
    .expect("static suffix amount regex")
});

fn is_collision_iso(upper: &str) -> bool {
    matches!(
        upper,
        "ALL" | "TRY" | "TOP" | "CUP" | "NAD" | "PEN" | "SOS" | "GEL" | "MAD" | "BOB" | "BAM"
    )
}

fn normalize_iso_code(code: &str) -> Option<&'static str> {
    match code.trim().to_ascii_uppercase().as_str() {
        "INR" => Some("INR"),
        "USD" => Some("USD"),
        "EUR" => Some("EUR"),
        "GBP" => Some("GBP"),
        "AED" => Some("AED"),
        "SGD" => Some("SGD"),
        "SAR" => Some("SAR"),
        "QAR" => Some("QAR"),
        "OMR" => Some("OMR"),
        "KWD" => Some("KWD"),
        "BHD" => Some("BHD"),
        "JOD" => Some("JOD"),
        "JPY" => Some("JPY"),
        "CAD" => Some("CAD"),
        "AUD" => Some("AUD"),
        "THB" => Some("THB"),
        "NPR" => Some("NPR"),
        "BDT" => Some("BDT"),
        "LKR" => Some("LKR"),
        "MYR" => Some("MYR"),
        "CHF" => Some("CHF"),
        "IDR" => Some("IDR"),
        "VND" => Some("VND"),
        "CLP" => Some("CLP"),
        "BRL" => Some("BRL"),
        "ZAR" => Some("ZAR"),
        "SEK" => Some("SEK"),
        "NOK" => Some("NOK"),
        "DKK" => Some("DKK"),
        "CNY" => Some("CNY"),
        "HKD" => Some("HKD"),
        "NZD" => Some("NZD"),
        "PKR" => Some("PKR"),
        "TZS" => Some("TZS"),
        "KES" => Some("KES"),
        "NGN" => Some("NGN"),
        "ALL" => Some("ALL"),
        "TRY" => Some("TRY"),
        "TOP" => Some("TOP"),
        "CUP" => Some("CUP"),
        "NAD" => Some("NAD"),
        "PEN" => Some("PEN"),
        "SOS" => Some("SOS"),
        "GEL" => Some("GEL"),
        "MAD" => Some("MAD"),
        "BOB" => Some("BOB"),
        "BAM" => Some("BAM"),
        _ => None,
    }
}

fn is_bare_rs(raw: &str) -> bool {
    let trimmed = raw.trim().trim_end_matches('.');
    let bytes = trimmed.as_bytes();
    trimmed.eq_ignore_ascii_case("rs")
        || (bytes.len() == 3 && bytes[..2].eq_ignore_ascii_case(b"rs") && bytes[2].is_ascii_digit())
}

fn map_currency_token(raw: &str) -> &'static str {
    let trimmed = raw.trim().trim_end_matches('.');
    match trimmed {
        "₹" => return "INR",
        "€" => return "EUR",
        "£" => return "GBP",
        "¥" => return "JPY",
        "$" => return "USD",
        "ALL" => return "ALL",
        "TRY" => return "TRY",
        "TOP" => return "TOP",
        "CUP" => return "CUP",
        "NAD" => return "NAD",
        "PEN" => return "PEN",
        "SOS" => return "SOS",
        "GEL" => return "GEL",
        "MAD" => return "MAD",
        "BOB" => return "BOB",
        "BAM" => return "BAM",
        _ => {}
    }

    if is_bare_rs(trimmed) {
        return "INR";
    }

    let upper = trimmed.to_ascii_uppercase();
    match upper.as_str() {
        "US$" => "USD",
        "DHS" => "AED",
        "S$" => "SGD",
        "C$" => "CAD",
        "A$" => "AUD",
        _ if !is_collision_iso(&upper) => normalize_iso_code(&upper).unwrap_or("INR"),
        _ => "INR",
    }
}

/// Detects the primary ISO-4217 currency code referenced in `text`.
///
/// Recognizes standard ISO-4217 codes (word-boundary, case-insensitive except
/// English-word collision codes which require uppercase) and unambiguous currency
/// symbols (`₹`, `Rs`/`Rs.`, `€`, `£`, `¥`, `US$`/`$`, `DHS`, `S$`, `C$`, `A$`).
/// Defaults to `"INR"` if no marker is found.
pub fn detect_currency(text: &str) -> &'static str {
    detect_currency_with_hint(text, "INR")
}

/// Detects the primary ISO-4217 currency code referenced in `text`, using
/// `default_iso` to disambiguate bare `Rs`/`$` markers (and as the fallback when
/// no marker is present) when `default_iso` is recognized.
pub fn detect_currency_with_hint(text: &str, default_iso: &str) -> &'static str {
    let hint = normalize_iso_code(default_iso);
    let Some(m) = CURRENCY_RE.find(text) else {
        return hint.unwrap_or("INR");
    };

    let token = m.as_str();
    if is_bare_rs(token) {
        return match hint {
            Some(code @ ("INR" | "PKR" | "NPR" | "LKR")) => code,
            _ => "INR",
        };
    }

    if token.trim() == "$" {
        return match hint {
            Some(
                code @ ("USD" | "CAD" | "AUD" | "SGD" | "HKD" | "NZD" | "CLP" | "NAD" | "CUP"),
            ) => code,
            _ => "USD",
        };
    }

    map_currency_token(token)
}

/// Detects an FX currency pair `(tx_currency, account_currency)` when multiple
/// distinct currencies appear in the same message (e.g. a foreign card spend
/// alongside an `INR` account balance or credit limit).
///
/// Returns `None` when fewer than two distinct currencies are present.
pub fn detect_fx_pair(text: &str) -> Option<(&'static str, &'static str)> {
    let mut distinct: Vec<&'static str> = Vec::new();
    for m in CURRENCY_RE.find_iter(text) {
        let code = map_currency_token(m.as_str());
        if !distinct.contains(&code) {
            distinct.push(code);
        }
    }

    if distinct.len() < 2 {
        return None;
    }

    if distinct.contains(&"INR")
        && let Some(&foreign) = distinct.iter().find(|&&c| c != "INR")
    {
        return Some((foreign, "INR"));
    }

    Some((distinct[0], distinct[1]))
}

/// Number of fractional minor-unit digits for an ISO-4217 currency code.
pub fn minor_unit_decimals(currency: &str) -> u8 {
    match currency.to_ascii_uppercase().as_str() {
        "JPY" | "IDR" | "VND" | "CLP" => 0,
        "OMR" | "KWD" | "BHD" | "JOD" => 3,
        _ => 2,
    }
}

fn is_group_sep(c: char) -> bool {
    matches!(c, ',' | '\'' | '\u{2019}' | '\u{00A0}' | '\u{202F}')
}

fn strip_group_seps(part: &str) -> Option<String> {
    if part.is_empty()
        || part.starts_with(is_group_sep)
        || part.ends_with(is_group_sep)
        || !part.chars().all(|c| c.is_ascii_digit() || is_group_sep(c))
    {
        return None;
    }
    let clean: String = part.chars().filter(|&c| !is_group_sep(c)).collect();
    if clean.is_empty() { None } else { Some(clean) }
}

/// Parses a non-negative decimal amount string (with optional grouping separators:
/// `,`, Swiss `'`/`\u{2019}`, NBSP `\u{00A0}`, narrow NBSP `\u{202F}`) into integer
/// minor units for `currency` without floating-point math.
///
/// Supports leading-dot decimals (`".28"` -> `28`) and resolves the `.000`
/// thousands-vs-decimal ambiguity via `minor_unit_decimals(currency)`: 0-decimal
/// currencies (`IDR`/`VND`/`CLP`/`JPY`) treat `"1.549.000"` and `"150.000"` as
/// thousands-grouped integers, while 3-decimal currencies (`KWD`/`BHD`/`OMR`/`JOD`)
/// treat `"1.250"` as a fractional amount (`1_250`).
///
/// Rounds half-up at the `(minor_unit_decimals + 1)`-th fractional digit and
/// returns `None` on invalid input or integer overflow.
pub fn parse_amount_minor_units(raw: &str, currency: &str) -> Option<i64> {
    let s = raw.trim();
    if s.is_empty() || s.starts_with('-') {
        return None;
    }

    let decimals = usize::from(minor_unit_decimals(currency));
    let dot_count = s.bytes().filter(|&b| b == b'.').count();

    if dot_count >= 2 {
        if decimals != 0 {
            return None;
        }
        let mut parts = s.split('.');
        let mut digits = strip_group_seps(parts.next()?)?;
        for part in parts {
            if part.len() != 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            digits.push_str(part);
        }
        return digits.parse().ok();
    }

    let (int_part, frac_part) = match s.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };

    if decimals == 0
        && !int_part.is_empty()
        && let Some(f) = frac_part
        && f.len() == 3
        && f.bytes().all(|b| b.is_ascii_digit())
    {
        let clean_int = strip_group_seps(int_part)?;
        if clean_int.bytes().any(|b| b != b'0') {
            let mut combined = clean_int;
            combined.push_str(f);
            return combined.parse().ok();
        }
    }

    let int_val: i64 = if int_part.is_empty() {
        if frac_part.is_none_or(str::is_empty) {
            return None;
        }
        0
    } else {
        strip_group_seps(int_part)?.parse().ok()?
    };

    let (frac_val, round_up) = match frac_part {
        None | Some("") => (0_i64, false),
        Some(f) => {
            if !f.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let bytes = f.as_bytes();
            let mut val: i64 = 0;
            for i in 0..decimals {
                let digit = bytes.get(i).map_or(0, |&b| i64::from(b - b'0'));
                val = val * 10 + digit;
            }
            let round = bytes.get(decimals).is_some_and(|&b| b >= b'5');
            (val, round)
        }
    };

    let scale = 10_i64.checked_pow(decimals as u32)?;
    let base = int_val.checked_mul(scale)?.checked_add(frac_val)?;
    if round_up {
        base.checked_add(1)
    } else {
        Some(base)
    }
}

/// Extracts the first currency-tagged amount in `text` as `(currency, minor_units)`.
///
/// Prefers `<currency> <amount>` over `<amount> <currency>` when they overlap
/// (e.g. `"Card 1234 INR 500"` resolves to `("INR", 50000)` rather than `1234`).
pub fn extract_currency_amount(text: &str) -> Option<(&'static str, i64)> {
    let prefix = PREFIX_AMOUNT_RE.captures(text);
    let suffix = SUFFIX_AMOUNT_RE.captures(text);

    let chosen = match (prefix, suffix) {
        (Some(p), Some(s)) => {
            let p_match = p.get(0)?;
            let s_match = s.get(0)?;
            if s_match.end() <= p_match.start() {
                (s.get(2)?.as_str(), s.get(1)?.as_str())
            } else {
                (p.get(1)?.as_str(), p.get(2)?.as_str())
            }
        }
        (Some(p), None) => (p.get(1)?.as_str(), p.get(2)?.as_str()),
        (None, Some(s)) => (s.get(2)?.as_str(), s.get(1)?.as_str()),
        (None, None) => return None,
    };

    let currency = map_currency_token(chosen.0);
    let minor = parse_amount_minor_units(chosen.1, currency)?;
    Some((currency, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_inr_markers() {
        assert_eq!(detect_currency("Paid ₹500 to Swiggy"), "INR");
        assert_eq!(detect_currency("Debited Rs 1,200 from A/c"), "INR");
        assert_eq!(detect_currency("Spent Rs. 450.00 at Metro"), "INR");
        assert_eq!(detect_currency("Rs500 transferred via UPI"), "INR");
        assert_eq!(detect_currency("Amount of INR 2,500.00 credited"), "INR");
        assert_eq!(detect_currency("inr 99 debited"), "INR");
    }

    #[test]
    fn detects_usd_and_dollar_variants() {
        assert_eq!(detect_currency("Charged USD 19.99 at Netflix"), "USD");
        assert_eq!(detect_currency("Paid usd 5.00"), "USD");
        assert_eq!(detect_currency("Paid US$ 12.50 via card"), "USD");
        assert_eq!(detect_currency("Spent $45.00 at Amazon"), "USD");
        assert_eq!(detect_currency("Charged S$ 24.50 at Grab"), "SGD");
        assert_eq!(detect_currency("Paid s$10.00"), "SGD");
        assert_eq!(detect_currency("Charged C$ 30.00 in Toronto"), "CAD");
        assert_eq!(detect_currency("Charged A$ 40.00 in Sydney"), "AUD");
    }

    #[test]
    fn detects_major_and_regional_iso_currencies() {
        assert_eq!(detect_currency("Spent EUR 29.99 on Steam"), "EUR");
        assert_eq!(detect_currency("Paid €15.00 in Berlin"), "EUR");
        assert_eq!(detect_currency("Spent GBP 12.40 at Boots"), "GBP");
        assert_eq!(detect_currency("Paid £9.99 in London"), "GBP");
        assert_eq!(detect_currency("Paid AED 120.00 in Dubai"), "AED");
        assert_eq!(detect_currency("Charged DHS 85.50 at Mall"), "AED");
        assert_eq!(detect_currency("Spent SGD 18.00 at Changi"), "SGD");
        assert_eq!(detect_currency("Paid SAR 75.00 in Riyadh"), "SAR");
        assert_eq!(detect_currency("Paid JPY 1500 in Tokyo"), "JPY");
        assert_eq!(detect_currency("Spent ¥2,400 at Shibuya"), "JPY");
    }

    #[test]
    fn detects_remaining_iso_codes_and_respects_boundaries() {
        for code in [
            "QAR", "OMR", "KWD", "BHD", "THB", "NPR", "BDT", "LKR", "MYR", "CHF",
        ] {
            let msg = format!("Card used for {code} 10.00");
            assert_eq!(detect_currency(&msg), code);
            let lower = format!("Card used for {} 10.00", code.to_lowercase());
            assert_eq!(detect_currency(&lower), code);
        }

        // Words containing ISO codes as substrings must not falsely match.
        assert_eq!(detect_currency("Ordered audio gear and sarees"), "INR");
        assert_eq!(detect_currency("Cars and transfers"), "INR");
        assert_eq!(detect_currency("PLUS$ bonus points"), "USD");
    }

    #[test]
    fn defaults_to_inr_when_no_marker_present() {
        assert_eq!(detect_currency("Paid 500 to merchant"), "INR");
        assert_eq!(detect_currency(""), "INR");
    }

    #[test]
    fn detects_fx_pair_for_foreign_spend_with_inr_context() {
        assert_eq!(
            detect_fx_pair("Spent USD 20.00 at OpenAI. Avl limit INR 1,50,000"),
            Some(("USD", "INR"))
        );
        assert_eq!(
            detect_fx_pair("Debited Rs. 1,680.00 (USD 20.00) on HDFC Card"),
            Some(("USD", "INR"))
        );
        assert_eq!(
            detect_fx_pair("Charged S$ 18.00 at Grab. Avl bal ₹50,000"),
            Some(("SGD", "INR"))
        );
        assert_eq!(
            detect_fx_pair("Spent EUR 50.00 from USD wallet"),
            Some(("EUR", "USD"))
        );
        assert_eq!(detect_fx_pair("Paid ₹500. Avl bal Rs. 10,000"), None);
        assert_eq!(detect_fx_pair("Spent USD 20.00 at OpenAI"), None);
        assert_eq!(detect_fx_pair("No currency markers"), None);
    }

    #[test]
    fn extracts_minor_unit_amounts_across_precisions() {
        assert_eq!(
            extract_currency_amount("Spent USD 25.00 at OpenAI. Avl limit INR 1,50,000"),
            Some(("USD", 2500))
        );
        assert_eq!(
            extract_currency_amount("Card 1234 INR 500 debited"),
            Some(("INR", 50000))
        );
        assert_eq!(
            extract_currency_amount("25.50 EUR paid at merchant"),
            Some(("EUR", 2550))
        );
        assert_eq!(extract_currency_amount("Paid ¥1,500"), Some(("JPY", 1500)));
        assert_eq!(
            extract_currency_amount("Spent KWD 12.345 in Kuwait"),
            Some(("KWD", 12345))
        );
        assert_eq!(
            extract_currency_amount("Spent OMR 1.5 at Muscat"),
            Some(("OMR", 1500))
        );
        assert_eq!(
            extract_currency_amount("Charged S$ 19.99"),
            Some(("SGD", 1999))
        );
        assert_eq!(
            extract_currency_amount("Paid Rs500 to store"),
            Some(("INR", 50000))
        );
        assert_eq!(extract_currency_amount("No amount here"), None);
    }

    #[test]
    fn detects_new_iso_codes_and_minor_unit_decimals() {
        for zero in ["JPY", "IDR", "VND", "CLP"] {
            assert_eq!(minor_unit_decimals(zero), 0);
            assert_eq!(minor_unit_decimals(&zero.to_lowercase()), 0);
        }
        for three in ["OMR", "KWD", "BHD", "JOD"] {
            assert_eq!(minor_unit_decimals(three), 3);
            assert_eq!(minor_unit_decimals(&three.to_lowercase()), 3);
        }
        for two in [
            "INR", "USD", "BRL", "ZAR", "SEK", "NOK", "DKK", "CNY", "HKD", "NZD", "PKR", "TZS",
            "KES", "NGN", "TRY", "MAD",
        ] {
            assert_eq!(minor_unit_decimals(two), 2);
        }

        for code in [
            "IDR", "VND", "CLP", "BRL", "ZAR", "SEK", "NOK", "DKK", "CNY", "HKD", "NZD", "PKR",
            "TZS", "KES", "NGN", "JOD",
        ] {
            let msg = format!("Card charged {code} 100");
            assert_eq!(detect_currency(&msg), code);
            let lower = format!("Card charged {} 100", code.to_lowercase());
            assert_eq!(detect_currency(&lower), code);
        }
    }

    #[test]
    fn collision_guarded_iso_codes_require_uppercase_word_boundary() {
        for code in [
            "ALL", "TRY", "TOP", "CUP", "NAD", "PEN", "SOS", "GEL", "MAD", "BOB", "BAM",
        ] {
            let upper = format!("Charged {code} 25.00 at merchant");
            assert_eq!(detect_currency(&upper), code);
            assert_eq!(extract_currency_amount(&upper), Some((code, 2500)));

            let lower = format!("Please {} 25.00 items", code.to_lowercase());
            assert_eq!(detect_currency(&lower), "INR");
            assert_eq!(extract_currency_amount(&lower), None);
        }

        // Mixed case and missing trailing word boundary must not match.
        assert_eq!(detect_currency("Try 500 or All 100"), "INR");
        assert_eq!(extract_currency_amount("Try 500"), None);
        assert_eq!(extract_currency_amount("TRY500 debited"), None);
        assert_eq!(detect_currency("try our top cup of gel and pen"), "INR");
    }

    #[test]
    fn detect_currency_with_hint_disambiguates_rs_and_dollar() {
        // Bare Rs resolves to recognized rupee currencies.
        assert_eq!(detect_currency_with_hint("Debited Rs 500", "PKR"), "PKR");
        assert_eq!(detect_currency_with_hint("Debited Rs. 500", "npr"), "NPR");
        assert_eq!(detect_currency_with_hint("Rs500 paid", "LKR"), "LKR");
        assert_eq!(detect_currency_with_hint("Debited Rs 500", "INR"), "INR");
        // Non-rupee or unknown hint falls back to INR for bare Rs.
        assert_eq!(detect_currency_with_hint("Debited Rs 500", "USD"), "INR");
        assert_eq!(detect_currency_with_hint("Debited Rs 500", "XYZ"), "INR");

        // Bare $ resolves to recognized dollar/peso currencies.
        assert_eq!(detect_currency_with_hint("Spent $45.00", "CAD"), "CAD");
        assert_eq!(detect_currency_with_hint("Spent $45.00", "aud"), "AUD");
        assert_eq!(detect_currency_with_hint("Spent $45.00", "SGD"), "SGD");
        assert_eq!(detect_currency_with_hint("Spent $45.00", "NZD"), "NZD");
        assert_eq!(detect_currency_with_hint("Spent $45.00", "HKD"), "HKD");
        assert_eq!(detect_currency_with_hint("Spent $15.000", "CLP"), "CLP");
        // Non-dollar or unknown hint falls back to USD for bare $.
        assert_eq!(detect_currency_with_hint("Spent $45.00", "INR"), "USD");
        assert_eq!(detect_currency_with_hint("Spent $45.00", ""), "USD");

        // Unambiguous markers ignore default_iso.
        assert_eq!(detect_currency_with_hint("Paid US$ 12.50", "CAD"), "USD");
        assert_eq!(detect_currency_with_hint("Paid S$ 10.00", "CAD"), "SGD");
        assert_eq!(detect_currency_with_hint("Paid ₹500", "PKR"), "INR");
        assert_eq!(detect_currency_with_hint("Paid EUR 20.00", "CAD"), "EUR");

        // No marker falls back to recognized default_iso, else INR.
        assert_eq!(detect_currency_with_hint("Paid 500", "PKR"), "PKR");
        assert_eq!(detect_currency_with_hint("Paid 500", "UNKNOWN"), "INR");
    }

    #[test]
    fn parse_amount_handles_swiss_nbsp_leading_dot_and_000_trap() {
        // Swiss apostrophes, NBSP, and narrow NBSP.
        assert_eq!(parse_amount_minor_units("1'234.50", "CHF"), Some(123_450));
        assert_eq!(
            parse_amount_minor_units("1\u{2019}234.50", "CHF"),
            Some(123_450)
        );
        assert_eq!(
            parse_amount_minor_units("1\u{00A0}234.50", "EUR"),
            Some(123_450)
        );
        assert_eq!(
            parse_amount_minor_units("1\u{202F}234.50", "EUR"),
            Some(123_450)
        );
        assert_eq!(parse_amount_minor_units("'234", "CHF"), None);
        assert_eq!(parse_amount_minor_units("234'", "CHF"), None);

        // Leading-dot decimals.
        assert_eq!(parse_amount_minor_units(".28", "USD"), Some(28));
        assert_eq!(parse_amount_minor_units(".5", "KWD"), Some(500));
        assert_eq!(parse_amount_minor_units(".28", "JPY"), Some(0));
        assert_eq!(parse_amount_minor_units(".", "USD"), None);

        // `.000` trap: 0-decimal vs 3-decimal vs 2-decimal.
        for zero in ["IDR", "VND", "CLP", "JPY"] {
            assert_eq!(parse_amount_minor_units("1.549.000", zero), Some(1_549_000));
            assert_eq!(parse_amount_minor_units("150.000", zero), Some(150_000));
            assert_eq!(parse_amount_minor_units("1.250", zero), Some(1_250));
            assert_eq!(parse_amount_minor_units("0.500", zero), Some(1));
            assert_eq!(parse_amount_minor_units("150.50", zero), Some(151));
            assert_eq!(parse_amount_minor_units("1.2.3", zero), None);
        }
        for three in ["KWD", "BHD", "OMR", "JOD"] {
            assert_eq!(parse_amount_minor_units("1.250", three), Some(1_250));
            assert_eq!(parse_amount_minor_units("1.000", three), Some(1_000));
            assert_eq!(parse_amount_minor_units("1.549.000", three), None);
        }
        assert_eq!(parse_amount_minor_units("1.250", "USD"), Some(125));
        assert_eq!(parse_amount_minor_units("1.549.000", "USD"), None);

        // End-to-end extraction with hardened formats.
        assert_eq!(
            extract_currency_amount("Spent IDR 1.549.000 at Tokopedia"),
            Some(("IDR", 1_549_000))
        );
        assert_eq!(
            extract_currency_amount("150.000 VND paid"),
            Some(("VND", 150_000))
        );
        assert_eq!(
            extract_currency_amount("Charged KWD 1.250"),
            Some(("KWD", 1_250))
        );
        assert_eq!(
            extract_currency_amount("Paid CHF 1'234.50"),
            Some(("CHF", 123_450))
        );
        assert_eq!(
            extract_currency_amount("Paid EUR 1\u{202F}234.50"),
            Some(("EUR", 123_450))
        );
        assert_eq!(
            extract_currency_amount("Charged USD .28 fee"),
            Some(("USD", 28))
        );
    }
}
