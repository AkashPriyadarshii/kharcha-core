//! Standalone SMS parser for Indian small finance banks, regional/co-op
//! banks, and foreign/global banks operating in India.
//!
//! Covers public Indian SMS formats for:
//! - Small Finance: Equitas, Jana SFB, Suryoday, Utkarsh, Ujjivan, AU SFB, ESAF SFB
//! - Regional / Co-op / Private: Saraswat, SVC, Dhanlaxmi, J&K Bank, Karnataka Bank,
//!   South Indian Bank, Tamilnad Mercantile (TMB), City Union Bank, Kerala Gramin,
//!   RBL Bank, Punjab & Sind Bank
//! - Foreign / Global in India: DBS, HSBC, Standard Chartered, Citibank, American Express

use std::sync::LazyLock;

use regex::Regex;

use crate::dlt::is_promotional_sender;
use crate::money::parse_amount_paise;
use crate::non_transaction::{ASCII_CI, is_non_transaction};
use crate::parser::{MAX_INPUT_BYTES, ParsedPayment};

macro_rules! static_re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(&format!("{ASCII_CI}{})", $pat)).expect("static regional bank regex")
        });
    };
}

/// Canonical `(sender_code, display_name)` table for small finance, regional/co-op,
/// and foreign banks operating in India.
const REGIONAL_BANK_SENDERS: &[(&str, &str)] = &[
    // Small Finance Banks
    ("EQUITA", "Equitas Small Finance Bank"),
    ("EQUITS", "Equitas Small Finance Bank"),
    ("EQUTAS", "Equitas Small Finance Bank"),
    ("EQUSFB", "Equitas Small Finance Bank"),
    ("EQUITAS", "Equitas Small Finance Bank"),
    ("EQUTSB", "Equitas Small Finance Bank"),
    ("JANABK", "Jana Small Finance Bank"),
    ("JANASFB", "Jana Small Finance Bank"),
    ("JANABN", "Jana Small Finance Bank"),
    ("JSFB", "Jana Small Finance Bank"),
    ("JSFBNK", "Jana Small Finance Bank"),
    ("SURYODAY", "Suryoday Small Finance Bank"),
    ("SURYOD", "Suryoday Small Finance Bank"),
    ("SSFBNK", "Suryoday Small Finance Bank"),
    ("SURYOB", "Suryoday Small Finance Bank"),
    ("SRYBNK", "Suryoday Small Finance Bank"),
    ("UTKARSH", "Utkarsh Small Finance Bank"),
    ("UTKSFB", "Utkarsh Small Finance Bank"),
    ("UTKSPR", "Utkarsh Small Finance Bank"),
    ("UTKBNK", "Utkarsh Small Finance Bank"),
    ("USFBNK", "Utkarsh Small Finance Bank"),
    ("UJJIVN", "Ujjivan Small Finance Bank"),
    ("UJJIVAN", "Ujjivan Small Finance Bank"),
    ("UJJIVB", "Ujjivan Small Finance Bank"),
    ("UJSFB", "Ujjivan Small Finance Bank"),
    ("AUBANK", "AU Small Finance Bank"),
    ("AUSFB", "AU Small Finance Bank"),
    ("AUBNK", "AU Small Finance Bank"),
    ("AUFIN", "AU Small Finance Bank"),
    ("AUCC", "AU Small Finance Bank"),
    ("AUSFBL", "AU Small Finance Bank"),
    ("ESAF", "ESAF Small Finance Bank"),
    ("ESAFBK", "ESAF Small Finance Bank"),
    ("ESAFSF", "ESAF Small Finance Bank"),
    ("ESAFSFB", "ESAF Small Finance Bank"),
    ("ESFB", "ESAF Small Finance Bank"),
    ("ESFBNK", "ESAF Small Finance Bank"),
    // Regional / Co-op / Private Banks
    ("SARASWAT", "Saraswat Bank"),
    ("SARASWATBANK", "Saraswat Bank"),
    ("SARBNK", "Saraswat Bank"),
    ("SRSWAT", "Saraswat Bank"),
    ("SARASW", "Saraswat Bank"),
    ("SVCB", "SVC Bank"),
    ("SVCBANK", "SVC Bank"),
    ("SVCBK", "SVC Bank"),
    ("SVCCOB", "SVC Bank"),
    ("SVCBNK", "SVC Bank"),
    ("DHANBK", "Dhanlaxmi Bank"),
    ("DHANLAXMI", "Dhanlaxmi Bank"),
    ("DHANLX", "Dhanlaxmi Bank"),
    ("DLXBNK", "Dhanlaxmi Bank"),
    ("DHNLXM", "Dhanlaxmi Bank"),
    ("JKBANK", "J&K Bank"),
    ("JKBANKL", "J&K Bank"),
    ("JKBNK", "J&K Bank"),
    ("JKB", "J&K Bank"),
    ("JKBANKM", "J&K Bank"),
    ("KARBANK", "Karnataka Bank"),
    ("KBLBNK", "Karnataka Bank"),
    ("KTKBANK", "Karnataka Bank"),
    ("KBLSMS", "Karnataka Bank"),
    ("KBLCRD", "Karnataka Bank"),
    ("KARBNK", "Karnataka Bank"),
    ("KTKBNK", "Karnataka Bank"),
    ("SIBBANK", "South Indian Bank"),
    ("SIBSMS", "South Indian Bank"),
    ("SIBBNK", "South Indian Bank"),
    ("SIB", "South Indian Bank"),
    ("SIBL", "South Indian Bank"),
    ("SIBCRD", "South Indian Bank"),
    ("TMBANK", "Tamilnad Mercantile Bank"),
    ("TMBBNK", "Tamilnad Mercantile Bank"),
    ("TMBLTD", "Tamilnad Mercantile Bank"),
    ("TMB", "Tamilnad Mercantile Bank"),
    ("TMBSMS", "Tamilnad Mercantile Bank"),
    ("CUBANK", "City Union Bank"),
    ("CUBLTD", "City Union Bank"),
    ("CUBSMS", "City Union Bank"),
    ("CUBBNK", "City Union Bank"),
    ("CUB", "City Union Bank"),
    ("CUBCRD", "City Union Bank"),
    ("KERALAGR", "Kerala Gramin Bank"),
    ("KGBANK", "Kerala Gramin Bank"),
    ("KGB", "Kerala Gramin Bank"),
    ("KLGBNK", "Kerala Gramin Bank"),
    ("KRGBNK", "Kerala Gramin Bank"),
    ("KERALG", "Kerala Gramin Bank"),
    ("RBLBNK", "RBL Bank"),
    ("RBLBK", "RBL Bank"),
    ("RBLCRD", "RBL Bank"),
    ("RBL", "RBL Bank"),
    ("RBLBANK", "RBL Bank"),
    ("RATNAK", "RBL Bank"),
    ("RBLCC", "RBL Bank"),
    ("PSBANK", "Punjab & Sind Bank"),
    ("PSBBNK", "Punjab & Sind Bank"),
    ("PSBSMS", "Punjab & Sind Bank"),
    ("PSB", "Punjab & Sind Bank"),
    ("PSBLTD", "Punjab & Sind Bank"),
    ("PNSBNK", "Punjab & Sind Bank"),
    // Foreign / Global Banks operating in India
    ("DBSBNK", "DBS Bank"),
    ("DBSSMS", "DBS Bank"),
    ("DBSIN", "DBS Bank"),
    ("DBS", "DBS Bank"),
    ("DBSBK", "DBS Bank"),
    ("DIGIBK", "DBS Bank"),
    ("DBSLTD", "DBS Bank"),
    ("HSBCIN", "HSBC"),
    ("HSBCBK", "HSBC"),
    ("HSBC", "HSBC"),
    ("HSBCC", "HSBC"),
    ("HSBCSG", "HSBC"),
    ("HSBCBN", "HSBC"),
    ("SCBANK", "Standard Chartered"),
    ("STANCHART", "Standard Chartered"),
    ("STANCH", "Standard Chartered"),
    ("SCB", "Standard Chartered"),
    ("SCBIN", "Standard Chartered"),
    ("SCBCRD", "Standard Chartered"),
    ("SCBL", "Standard Chartered"),
    ("CITIBK", "Citibank"),
    ("CITIBANK", "Citibank"),
    ("CITI", "Citibank"),
    ("CITICRD", "Citibank"),
    ("CITICARD", "Citibank"),
    ("CITIN", "Citibank"),
    ("AMEX", "American Express"),
    ("AMEXIN", "American Express"),
    ("AMEXCR", "American Express"),
    ("AMEXCC", "American Express"),
    ("AXPIN", "American Express"),
];

static_re!(
    AMOUNT_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t\r\n]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    AMOUNT_TRAILING_RE,
    r"([0-9,]+(?:\.[0-9]{1,2})?)[ \t\r\n]*(?:₹|Rs\.?|INR\.?)"
);
static_re!(
    CONTEXTUAL_AMOUNT_RE,
    r"(?:debited (?:by|for|with)|credited (?:with|by)|spent|charged|paid|withdrawn|transaction of|txn of|amount of|credit of)[ \t\r\n]+(?:(?:INR|Rs\.?|₹)[ \t\r\n]*)?([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    BALANCE_PREFIX_RE,
    r"\b(?:bal|balance|avl[ \t\r\n]*(?:bal|balance|lmt|limit)|avail[ \t\r\n]*(?:bal|lmt|limit)|available[ \t\r\n]*(?:credit[ \t\r\n]*limit|bal|balance|limit)|clear[ \t\r\n]*bal(?:ance)?|clr[ \t\r\n]*bal|closing[ \t\r\n]*bal(?:ance)?|ledger[ \t\r\n]*bal(?:ance)?|curr[ \t\r\n]*bal|net[ \t\r\n]*bal|credit[ \t\r\n]*limit|limit|outstanding|total[ \t\r\n]*due|min(?:imum)?[ \t\r\n]*due)(?:[ \t\r\n]+(?:is|was|remaining|available|as[ \t\r\n]+(?:on|of)(?:[ \t\r\n]+(?:date|[0-9]{1,2}[-/][A-Za-z0-9]{2,9}[-/][0-9]{2,4}))?))*[ \t\r\n:=(-]*$"
);
static_re!(
    BAL_AS_ON_RE,
    r"(?:bal|balance|clear[ \t\r\n]*bal(?:ance)?|closing[ \t\r\n]*bal(?:ance)?|available[ \t\r\n]*bal(?:ance)?)[ \t\r\n]+as[ \t\r\n]+(?:on|of)[ \t\r\n]+(?:date|[0-9]{1,2}[-/][A-Za-z0-9]{2,9}[-/][0-9]{2,4})[ \t\r\n]+(?:is|was)?[ \t\r\n:=-]*(?:₹|Rs\.?|INR\.?)?[ \t\r\n]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    BAL_RE,
    r"(?:avl[ \t\r\n]*(?:bal|balance|lmt|limit)|avail[ \t\r\n]*(?:bal|lmt|limit)|available[ \t\r\n]*(?:credit[ \t\r\n]*limit|bal|balance|limit)|clear[ \t\r\n]*bal(?:ance)?|clr[ \t\r\n]*bal|closing[ \t\r\n]*bal(?:ance)?|ledger[ \t\r\n]*bal(?:ance)?|curr[ \t\r\n]*bal|bal(?:ance)?)[ \t\r\n]*(?:is|was|available)?[ \t\r\n:=-]*(?:₹|Rs\.?|INR\.?)?[ \t\r\n]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    SPEND_RE,
    r"\b(?:debited|spent|charged|paid|withdrawn|drawn|deducted|purchase|dr\.?|thank[ \t\r\n]+you[ \t\r\n]+for[ \t\r\n]+using|has[ \t\r\n]+been[ \t\r\n]+used[ \t\r\n]+for|was[ \t\r\n]+used[ \t\r\n]+for)\b"
);
static_re!(
    RECEIVE_RE,
    r"\b(?:credited|received|refund|refunded|reversed|reversal|cashback|deposited|inward|credit[ \t\r\n]+of[ \t\r\n]+(?:(?:₹|Rs\.?|INR\.?)[ \t\r\n]*)?[0-9,]+(?:\.[0-9]{1,2})?[ \t\r\n]+(?:has[ \t\r\n]+been[ \t\r\n]+)?posted)\b"
);
static_re!(
    UPI_NARRATION_RE,
    r"UPI/(?:(?:DR|CR|P2A|P2M|P2P|REV)/)?([0-9]{6,20})/([A-Za-z0-9][A-Za-z0-9 &.\-_@]{1,60}?)(?:[ \t\r\n]*\.[ \t\r\n]+|[ \t\r\n]*\.$|[ \t\r\n]+(?:Avl|Avail|Available|Clear|Clr|Closing|Bal|Balance|Limit|Ref|UPI|UTR|-)|/|$)"
);
static_re!(
    CARD_AT_MERCHANT_RE,
    r"(?:at|@)[ \t\r\n]+([A-Za-z0-9][A-Za-z0-9 &.\-_@]{1,60}?)(?:[ \t\r\n]+(?:on[ \t\r\n]+[0-9]|from[ \t\r\n]+|for[ \t\r\n]+|via[ \t\r\n]+|using[ \t\r\n]+|Avl|Avail|Available|Bal|Limit|Ref|UPI)|[ \t\r\n]*[.,]|$)"
);
static_re!(
    TO_RECIPIENT_RE,
    r"(?:transferred|paid|sent|debited[^.\r\n]{0,40}?)[ \t\r\n]+(?:to|towards)[ \t\r\n]+([+A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:[ \t\r\n]+(?:via|using|on[ \t\r\n]+[0-9]|Ref|UPI|UTR|Avl|Avail|Available|Bal|Limit)|[ \t\r\n]*[.,]|$)"
);
static_re!(
    FROM_SENDER_RE,
    r"(?:credited|received|refund(?:ed)?|credit[ \t\r\n]+of)(?:[^.\r\n]|\.[0-9]){0,120}?[ \t\r\n]+(?:from|by)[ \t\r\n]+([A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:[ \t\r\n]+(?:on[ \t\r\n]+[0-9]|via|Ref|UPI|UTR|Avl|Avail|Available|Bal|Limit)|[ \t\r\n]*[.,]|$)"
);
static_re!(
    ATM_WITHDRAWAL_RE,
    r"\b(?:atm[ \t\r\n]*(?:wdl|withdrawal|cash|txn)|cash[ \t\r\n]*withdrawal|withdrawn[ \t\r\n]*(?:at|from)[ \t\r\n]*atm|cash[ \t\r\n]*dispensed)\b"
);
static_re!(
    ACCOUNT_MASK_RE,
    r"(?:a/c|acct|account|ac|credit[ \t\r\n]+card|debit[ \t\r\n]+card|card)[ \t\r\n]*(?:no\.?|number)?[ \t\r\n]*(?:ending[ \t\r\n]*(?:with|in)?[ \t\r\n]*)?(?:[0-9]{0,6}[xX*•●\-]+)?[ \t\r\n]*([0-9]{3,18})\b"
);
static_re!(
    UPI_REF_RE,
    r"(?:upi[ \t\r\n]*ref(?:erence)?(?:[ \t\r\n]*no\.?)?|utr(?:[ \t\r\n]*no\.?)?|rrn|ref(?:erence)?[ \t\r\n]*(?:id|no\.?)?|txn[ \t\r\n]*(?:id|no\.?))[ \t\r\n]*[:#-]?[ \t\r\n]*([A-Za-z0-9]{8,32})"
);
static_re!(UPI_REF_BARE_RE, r"\b([0-9]{12})\b");
static_re!(
    FOREIGN_CURRENCY_RE,
    r"\b(USD|EUR|GBP|SGD|AED|AUD|CAD|JPY|THB|CHF)[ \t\r\n]*([0-9,]+(?:\.[0-9]{1,2})?)\b"
);
static_re!(
    TRAILING_NOISE_RE,
    r"[ \t\r\n]+(?:on|via|using|through|ref|upi|utr|is|was|successfully|successful)$"
);
static_re!(TRAILING_PUNCT_RE, r"[ \t\r\n.,:;/\-]+$");
static_re!(
    GENERIC_NAME_RE,
    r"^(?:your|your[ \t]+a/c|your[ \t]+account|a/c|acct|account|bank|upi|neft|imps|rtgs|atm|self|vpa|unknown|card|credit[ \t]+card|debit[ \t]+card)$"
);

fn lookup_sender_code(code: &str) -> Option<&'static str> {
    REGIONAL_BANK_SENDERS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(code))
        .map(|(_, name)| *name)
}

/// Maps a canonical SMS sender ID (or DLT header) to a supported small finance,
/// regional/co-op, or foreign bank display name. Returns `None` for non-matching
/// or mainstream/unrecognized senders.
pub fn regional_bank_name(canonical_sender: &str) -> Option<&'static str> {
    let s = canonical_sender.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(name) = lookup_sender_code(s) {
        return Some(name);
    }
    let parts: Vec<&str> = s.split('-').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [first, second] => lookup_sender_code(first).or_else(|| lookup_sender_code(second)),
        [_, middle, ..] => lookup_sender_code(middle),
        _ => None,
    }
}

/// Parses an SMS from a supported small finance, regional/co-op, or foreign
/// bank in India into a `ParsedPayment`. Returns `None` for unknown senders,
/// promotional DLT headers, non-transaction alerts (OTPs, promos, failed txns,
/// bill reminders, balance enquiries), or unparseable texts.
pub fn parse_regional_bank_sms(canonical_sender: &str, body: &str) -> Option<ParsedPayment> {
    if body.len() > MAX_INPUT_BYTES {
        return None;
    }
    if is_promotional_sender(canonical_sender) {
        return None;
    }
    let bank_name = regional_bank_name(canonical_sender)?;
    let clean = body.trim();
    if clean.is_empty() || is_non_transaction(clean) {
        return None;
    }

    let amount_paise = extract_amount_paise(clean)?;
    if amount_paise <= 0 {
        return None;
    }

    let lower = clean.to_ascii_lowercase();
    let has_spend = SPEND_RE.is_match(clean);
    let has_receive = RECEIVE_RE.is_match(clean);
    if !has_spend && !has_receive {
        return None;
    }

    let is_income = resolve_is_income(&lower, has_spend, has_receive);
    let (mut merchant, narration_ref, used_fallback) = extract_merchant(clean, &lower, is_income);

    if !is_income
        && ATM_WITHDRAWAL_RE.is_match(clean)
        && (merchant == "Unknown" || merchant.to_ascii_lowercase().contains("atm"))
    {
        merchant = "ATM Cash Withdrawal".to_string();
    }

    let upi_ref = narration_ref.or_else(|| extract_upi_ref(clean, &lower));
    let balance_paise = extract_balance_paise(clean);
    let account_mask = extract_account_mask(clean);
    let payment_method = classify_payment_method(&lower, is_income);
    let note = extract_foreign_currency_note(clean, &lower);

    let needs_review = used_fallback
        || (merchant == "Unknown" && account_mask.is_none() && balance_paise.is_none());

    Some(ParsedPayment {
        amount_paise,
        merchant,
        is_income,
        upi_ref,
        balance_paise,
        account_mask,
        bank_name: Some(bank_name.to_string()),
        needs_review,
        payment_method,
        note,
    })
}

fn extract_amount_paise(text: &str) -> Option<i64> {
    let mut raw: Option<String> = None;

    for caps in AMOUNT_RE.captures_iter(text) {
        let Some(whole) = caps.get(0) else {
            continue;
        };
        let prefix = text.get(..whole.start()).unwrap_or("");
        if !BALANCE_PREFIX_RE.is_match(prefix)
            && let Some(val) = caps.get(1)
        {
            raw = Some(val.as_str().to_string());
            break;
        }
    }

    if raw.is_none() {
        for caps in AMOUNT_TRAILING_RE.captures_iter(text) {
            let Some(whole) = caps.get(0) else {
                continue;
            };
            let prefix = text.get(..whole.start()).unwrap_or("");
            if !BALANCE_PREFIX_RE.is_match(prefix)
                && let Some(val) = caps.get(1)
            {
                raw = Some(val.as_str().to_string());
                break;
            }
        }
    }

    if raw.is_none() {
        for caps in CONTEXTUAL_AMOUNT_RE.captures_iter(text) {
            let Some(val) = caps.get(1) else {
                continue;
            };
            let prefix = text.get(..val.start()).unwrap_or("");
            if !BALANCE_PREFIX_RE.is_match(prefix) {
                raw = Some(val.as_str().to_string());
                break;
            }
        }
    }

    let cleaned = raw?.replace(',', "");
    parse_amount_paise(Some(&cleaned))
}

fn resolve_is_income(lower: &str, has_spend: bool, has_receive: bool) -> bool {
    if !has_receive {
        return false;
    }
    if !has_spend {
        return true;
    }
    // Both families present: explicit credit/refund/reversal to account wins
    // unless a spend verb unambiguously governs the primary transaction.
    let explicit_credit = lower.contains("credited to")
        || lower.contains("credited with")
        || lower.contains("is credited")
        || lower.contains("has been credited")
        || lower.contains("refund")
        || lower.contains("reversed to")
        || lower.contains("cashback credited");
    let explicit_spend = lower.contains("debited")
        || lower.contains("spent")
        || lower.contains("charged")
        || lower.contains("withdrawn");
    explicit_credit && !explicit_spend
}

fn extract_merchant(text: &str, lower: &str, is_income: bool) -> (String, Option<String>, bool) {
    if let Some(caps) = UPI_NARRATION_RE.captures(text) {
        let ref_part = caps.get(1).map(|m| m.as_str().to_string());
        if let Some(raw_m) = caps.get(2) {
            let cleaned = clean_merchant(raw_m.as_str());
            if cleaned != "Unknown" {
                return (cleaned, ref_part, false);
            }
        }
    }

    if !is_income
        && let Some(caps) = CARD_AT_MERCHANT_RE.captures(text)
        && let Some(raw_m) = caps.get(1)
    {
        let cleaned = clean_merchant(raw_m.as_str());
        if cleaned != "Unknown" {
            return (cleaned, None, false);
        }
    }

    if !is_income
        && let Some(caps) = TO_RECIPIENT_RE.captures(text)
        && let Some(raw_m) = caps.get(1)
    {
        let cleaned = clean_merchant(raw_m.as_str());
        if cleaned != "Unknown" {
            return (cleaned, None, false);
        }
    }

    if is_income
        && let Some(caps) = FROM_SENDER_RE.captures(text)
        && let Some(raw_m) = caps.get(1)
    {
        let cleaned = clean_merchant(raw_m.as_str());
        if cleaned != "Unknown" {
            return (cleaned, None, true);
        }
    }

    let _ = lower;
    ("Unknown".to_string(), None, false)
}

fn clean_merchant(raw: &str) -> String {
    let mut name = raw.trim().to_string();
    if name.contains('@') {
        let user = name.split('@').next().unwrap_or("").trim();
        let lower_user = user.to_ascii_lowercase();
        if lower_user.starts_with("paytmqr") {
            name = "Paytm Merchant".to_string();
        } else if lower_user.starts_with("bharatpe") {
            name = "BharatPe Merchant".to_string();
        } else if lower_user.starts_with("gpay") || lower_user.starts_with("googlepay") {
            name = "Google Pay Merchant".to_string();
        } else if lower_user.starts_with("phonepe") {
            name = "PhonePe Merchant".to_string();
        } else if user.len() == 10 && user.bytes().all(|b| b.is_ascii_digit()) {
            name = user.to_string();
        } else {
            let base = user.split(['.', '_', '-']).next().unwrap_or("");
            let trimmed = base.trim_end_matches(|c: char| c.is_ascii_digit());
            if trimmed.chars().count() >= 3 {
                name = capitalize_first(&trimmed.to_ascii_lowercase());
            } else {
                name = user.to_string();
            }
        }
    }

    loop {
        let stripped = TRAILING_NOISE_RE.replace(&name, "").into_owned();
        let trimmed = TRAILING_PUNCT_RE.replace(stripped.trim(), "").into_owned();
        if trimmed == name {
            break;
        }
        name = trimmed;
    }

    let final_trim = name.trim();
    if final_trim.is_empty()
        || GENERIC_NAME_RE.is_match(final_trim)
        || (final_trim.len() <= 7 && final_trim.bytes().all(|b| b.is_ascii_digit()))
        || (final_trim.len() >= 11 && final_trim.bytes().all(|b| b.is_ascii_digit()))
    {
        return "Unknown".to_string();
    }

    if final_trim == final_trim.to_ascii_lowercase() {
        capitalize_first(final_trim)
    } else {
        final_trim.to_string()
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn extract_upi_ref(text: &str, lower: &str) -> Option<String> {
    for caps in UPI_REF_RE.captures_iter(text) {
        if let Some(m) = caps.get(1) {
            let val = m.as_str();
            if val.bytes().any(|b| b.is_ascii_digit()) {
                return Some(val.to_string());
            }
        }
    }
    if lower.contains("ref")
        || lower.contains("utr")
        || lower.contains("upi")
        || lower.contains("imps")
    {
        for caps in UPI_REF_BARE_RE.captures_iter(text) {
            if let Some(m) = caps.get(1) {
                return Some(m.as_str().to_string());
            }
        }
    }
    None
}

fn extract_balance_paise(text: &str) -> Option<i64> {
    let raw = BAL_AS_ON_RE
        .captures(text)
        .and_then(|c| c.get(1))
        .or_else(|| BAL_RE.captures(text).and_then(|c| c.get(1)))?
        .as_str();
    parse_amount_paise(Some(&raw.replace(',', "")))
}

fn extract_account_mask(text: &str) -> Option<String> {
    let caps = ACCOUNT_MASK_RE.captures(text)?;
    let digits = caps.get(1)?.as_str();
    let count = digits.chars().count();
    if count > 6 {
        let skip = count - 4;
        Some(digits.chars().skip(skip).collect())
    } else {
        Some(digits.to_string())
    }
}

fn classify_payment_method(lower: &str, is_income: bool) -> Option<String> {
    let is_cc_phrase = lower.contains("credit card")
        || lower.contains("american express card")
        || lower.contains("amex card")
        || lower.contains("stanchart card")
        || lower.contains("hsbc card")
        || lower.contains("rbl card")
        || lower.contains("citi card");

    if (lower.contains("rupay") || is_cc_phrase) && lower.contains("upi") {
        Some("RUPAY_CC".to_string())
    } else if !is_income && is_cc_phrase && !lower.contains("bill") {
        Some("CREDIT_CARD".to_string())
    } else if !is_income && lower.contains("debit card") {
        Some("DEBIT_CARD".to_string())
    } else if is_cc_phrase || lower.contains("debit card") || lower.contains("rupay") {
        Some("CARD".to_string())
    } else if lower.contains("upi") {
        Some("UPI".to_string())
    } else {
        None
    }
}

fn extract_foreign_currency_note(text: &str, lower: &str) -> Option<String> {
    let caps = FOREIGN_CURRENCY_RE.captures(text)?;
    let code = caps.get(1)?.as_str().to_ascii_uppercase();
    let amt = caps.get(2)?.as_str();
    // Avoid emitting a note if there is no INR equivalent (would not match
    // amount_paise, though AMOUNT_RE already restricts to INR/Rs/₹).
    if lower.contains("inr") || lower.contains("rs") || text.contains('₹') {
        Some(format!("{code} {amt}"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_amex_card_spend_and_credit() {
        assert_eq!(regional_bank_name("AMEXIN"), Some("American Express"));
        assert_eq!(regional_bank_name("VM-AMEX-T"), Some("American Express"));

        let spend = parse_regional_bank_sms(
            "AMEXIN",
            "Your American Express Card ending 12345 has been charged INR 2,450.00 at SWIGGY on 15-01-2027. Available credit limit: INR 1,45,000.00.",
        )
        .expect("amex spend should parse");
        assert_eq!(spend.amount_paise, 245_000);
        assert!(!spend.is_income);
        assert_eq!(spend.merchant, "SWIGGY");
        assert_eq!(spend.account_mask.as_deref(), Some("12345"));
        assert_eq!(spend.balance_paise, Some(14_500_000));
        assert_eq!(spend.bank_name.as_deref(), Some("American Express"));
        assert_eq!(spend.payment_method.as_deref(), Some("CREDIT_CARD"));

        let refund = parse_regional_bank_sms(
            "AMEX",
            "A credit of INR 499.00 has been posted to your American Express Card ending 12345 from AMAZON on 15-01-2027.",
        )
        .expect("amex refund should parse");
        assert_eq!(refund.amount_paise, 49_900);
        assert!(refund.is_income);
        assert_eq!(refund.merchant, "AMAZON");
        assert_eq!(refund.account_mask.as_deref(), Some("12345"));
    }

    #[test]
    fn parses_hsbc_card_and_account_sms() {
        assert_eq!(regional_bank_name("HSBCIN"), Some("HSBC"));

        let cc = parse_regional_bank_sms(
            "HSBCIN",
            "Thank you for using HSBC Credit Card 4567XXXX1234 for INR 1,850.00 at BLINKIT on 14-Jan-27. Avl limit is INR 82,000.00.",
        )
        .expect("hsbc credit card should parse");
        assert_eq!(cc.amount_paise, 185_000);
        assert!(!cc.is_income);
        assert_eq!(cc.merchant, "BLINKIT");
        assert_eq!(cc.account_mask.as_deref(), Some("1234"));
        assert_eq!(cc.balance_paise, Some(8_200_000));
        assert_eq!(cc.bank_name.as_deref(), Some("HSBC"));
        assert_eq!(cc.payment_method.as_deref(), Some("CREDIT_CARD"));

        let acct = parse_regional_bank_sms(
            "HSBCIN",
            "Your HSBC A/c XXXXXX1234 is debited with INR 5,000.00 on 15-Jan-27 towards UPI/412345678901/ZOMATO. Avl Bal INR 42,100.50.",
        )
        .expect("hsbc account debit should parse");
        assert_eq!(acct.amount_paise, 500_000);
        assert!(!acct.is_income);
        assert_eq!(acct.merchant, "ZOMATO");
        assert_eq!(acct.upi_ref.as_deref(), Some("412345678901"));
        assert_eq!(acct.balance_paise, Some(4_210_050));
        assert_eq!(acct.payment_method.as_deref(), Some("UPI"));
    }

    #[test]
    fn parses_rbl_credit_card_and_bank_sms() {
        assert_eq!(regional_bank_name("RBLBNK"), Some("RBL Bank"));
        assert_eq!(regional_bank_name("AD-RBLCRD-S"), Some("RBL Bank"));

        let cc = parse_regional_bank_sms(
            "RBLBNK",
            "Your RBL Bank Credit Card ending with 9876 has been used for a transaction of Rs. 1,499.00 at MYNTRA on 14-01-2027. Avl Limit: Rs. 48,500.00.",
        )
        .expect("rbl credit card should parse");
        assert_eq!(cc.amount_paise, 149_900);
        assert!(!cc.is_income);
        assert_eq!(cc.merchant, "MYNTRA");
        assert_eq!(cc.account_mask.as_deref(), Some("9876"));
        assert_eq!(cc.balance_paise, Some(4_850_000));
        assert_eq!(cc.bank_name.as_deref(), Some("RBL Bank"));
        assert_eq!(cc.payment_method.as_deref(), Some("CREDIT_CARD"));

        let upi = parse_regional_bank_sms(
            "RBLBNK",
            "Rs. 850.00 has been debited from your RBL Bank A/c XXXXXX4321 on 14-01-27. Info: UPI/DR/412345678901/SWIGGY. Avl Bal: Rs. 12,340.50.",
        )
        .expect("rbl upi debit should parse");
        assert_eq!(upi.amount_paise, 85_000);
        assert_eq!(upi.merchant, "SWIGGY");
        assert_eq!(upi.upi_ref.as_deref(), Some("412345678901"));
        assert_eq!(upi.account_mask.as_deref(), Some("4321"));
        assert_eq!(upi.balance_paise, Some(1_234_050));
    }

    #[test]
    fn parses_equitas_sfb_sms() {
        assert_eq!(
            regional_bank_name("EQUITA"),
            Some("Equitas Small Finance Bank")
        );
        assert_eq!(
            regional_bank_name("EQUTAS"),
            Some("Equitas Small Finance Bank")
        );

        let debit = parse_regional_bank_sms(
            "EQUITA",
            "Your Equitas A/c XXXXXX1234 is debited with Rs. 500.00 on 15-Jan-27 towards UPI/412345678901/AMAZON. Avl Bal is Rs. 15,200.00.",
        )
        .expect("equitas debit should parse");
        assert_eq!(debit.amount_paise, 50_000);
        assert!(!debit.is_income);
        assert_eq!(debit.merchant, "AMAZON");
        assert_eq!(debit.upi_ref.as_deref(), Some("412345678901"));
        assert_eq!(debit.account_mask.as_deref(), Some("1234"));
        assert_eq!(debit.balance_paise, Some(1_520_000));
        assert_eq!(
            debit.bank_name.as_deref(),
            Some("Equitas Small Finance Bank")
        );

        let credit = parse_regional_bank_sms(
            "EQUITS",
            "INR 2,000.00 credited to your Equitas Bank A/c XX1234 on 15-01-2027. Ref 412345678902. Avl Bal INR 17,200.00.",
        )
        .expect("equitas credit should parse");
        assert_eq!(credit.amount_paise, 200_000);
        assert!(credit.is_income);
        assert_eq!(credit.upi_ref.as_deref(), Some("412345678902"));
        assert_eq!(credit.balance_paise, Some(1_720_000));
    }

    #[test]
    fn parses_jk_bank_sms() {
        assert_eq!(regional_bank_name("JKBANK"), Some("J&K Bank"));
        assert_eq!(regional_bank_name("JKBNK"), Some("J&K Bank"));

        let debit = parse_regional_bank_sms(
            "JKBANK",
            "Your A/c XX1234 has been debited by Rs. 1,500.00 on 15-01-2027 for UPI/412345678901/FLIPKART. Clear Bal: Rs. 24,500.00 - J&K Bank",
        )
        .expect("j&k debit should parse");
        assert_eq!(debit.amount_paise, 150_000);
        assert!(!debit.is_income);
        assert_eq!(debit.merchant, "FLIPKART");
        assert_eq!(debit.upi_ref.as_deref(), Some("412345678901"));
        assert_eq!(debit.account_mask.as_deref(), Some("1234"));
        assert_eq!(debit.balance_paise, Some(2_450_000));
        assert_eq!(debit.bank_name.as_deref(), Some("J&K Bank"));

        let credit = parse_regional_bank_sms(
            "JKBANKL",
            "A/c XX1234 is credited with Rs. 10,000.00 on 15-01-2027 by NEFT. Avl Bal: Rs. 34,500.00 - J&K Bank",
        )
        .expect("j&k credit should parse");
        assert_eq!(credit.amount_paise, 1_000_000);
        assert!(credit.is_income);
        assert_eq!(credit.balance_paise, Some(3_450_000));
    }

    #[test]
    fn covers_remaining_sfb_regional_and_foreign_senders() {
        let cases = [
            ("JANASFB", "Jana Small Finance Bank"),
            ("SURYODAY", "Suryoday Small Finance Bank"),
            ("UTKSFB", "Utkarsh Small Finance Bank"),
            ("UJJIVN", "Ujjivan Small Finance Bank"),
            ("AUBANK", "AU Small Finance Bank"),
            ("ESAFBK", "ESAF Small Finance Bank"),
            ("SARASWAT", "Saraswat Bank"),
            ("SVCB", "SVC Bank"),
            ("DHANBK", "Dhanlaxmi Bank"),
            ("KARBANK", "Karnataka Bank"),
            ("SIBBANK", "South Indian Bank"),
            ("TMBANK", "Tamilnad Mercantile Bank"),
            ("CUBANK", "City Union Bank"),
            ("KERALAGR", "Kerala Gramin Bank"),
            ("PSBANK", "Punjab & Sind Bank"),
            ("DBSBNK", "DBS Bank"),
            ("SCBANK", "Standard Chartered"),
            ("CITIBK", "Citibank"),
        ];
        for (sender, expected) in cases {
            assert_eq!(regional_bank_name(sender), Some(expected), "{sender}");
            let msg = "Your A/c XX4321 is debited with INR 250.00 on 15-01-27 towards UPI/412345678901/SWIGGY. Avl Bal INR 5,000.00.";
            let parsed = parse_regional_bank_sms(sender, msg)
                .unwrap_or_else(|| panic!("expected parse for {sender}"));
            assert_eq!(parsed.amount_paise, 25_000);
            assert_eq!(parsed.bank_name.as_deref(), Some(expected));
        }
    }

    #[test]
    fn rejects_non_matching_senders_promos_and_non_transactions() {
        for sender in [
            "",
            "HDFCBK",
            "SBIBNK",
            "ICICIB",
            "AXISBK",
            "ZOMATO",
            "9876543210",
        ] {
            assert_eq!(regional_bank_name(sender), None, "{sender}");
            assert_eq!(
                parse_regional_bank_sms(
                    sender,
                    "Your A/c XX1234 is debited with Rs. 500.00 on 15-Jan-27. Avl Bal Rs. 5,000.00.",
                ),
                None,
                "{sender}"
            );
        }

        // Promotional DLT suffix rejected even for known regional bank code
        assert_eq!(
            parse_regional_bank_sms(
                "VM-RBLBNK-P",
                "Rs. 500.00 debited from RBL A/c XX1234 at SWIGGY."
            ),
            None
        );

        // OTP / failed / limit-only messages rejected
        assert_eq!(
            parse_regional_bank_sms(
                "AMEXIN",
                "482910 is your OTP for INR 2,450.00 on your American Express Card ending 12345. Do not share."
            ),
            None
        );
        assert_eq!(
            parse_regional_bank_sms(
                "HSBCIN",
                "Transaction of INR 1,200.00 on your HSBC Credit Card ending 1234 failed due to incorrect PIN."
            ),
            None
        );
        assert_eq!(
            parse_regional_bank_sms(
                "RBLBNK",
                "Your RBL Bank Credit Card XX9876 update. Avl Limit: Rs. 50,000.00."
            ),
            None
        );
    }
}
