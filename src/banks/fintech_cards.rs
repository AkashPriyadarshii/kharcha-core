//! Standalone SMS parser for Indian payment banks, credit card apps,
//! wallets, and fintech payment rails.
//!
//! Pure, deterministic, zero-panic regex + rule dispatch keyed by canonical
//! TRAI DLT sender code (`AIRBNK`, `JIOPAY`, `DOPBNK`, `ONECRD`, `SLICE`,
//! `CRED`, `LAZYPAY`, `JUPITR`, `PHONEP`, `PAYTM`, `GPAYIN`, `AMZPAY`, etc.).

use std::sync::LazyLock;

use regex::Regex;

use crate::money::parse_amount_paise;
use crate::non_transaction::is_non_transaction;
use crate::parser::{MAX_INPUT_BYTES, ParsedPayment};

const ASCII_CI: &str = "(?i:";

macro_rules! static_re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(&format!("{ASCII_CI}{})", $pat)).expect("static regex"));
    };
}

// Pre-mask credit-limit clauses (`Avl Limit`, `Avail Lmt`, `Available Limit`, etc.)
// before any amount extraction so card credit limits never become transaction amounts.
static_re!(
    CREDIT_LIMIT_CLAUSE_RE,
    r"\b(?:avl\.?|avail\.?|available|remaining|rem\.?|total)[ \t\n\x0B\f\r]+(?:(?:credit|cr\.?)[ \t\n\x0B\f\r]+)?(?:limit|lmt)\b(?:[ \t\n\x0B\f\r]+(?:is|was|of|remaining|remains?|updated[ \t\n\x0B\f\r]+to|now))?[ \t\n\x0B\f\r:=(-]*(?:(?:₹|Rs\.?|INR\.?)[ \t\n\x0B\f\r]*)?[0-9,]+(?:\.[0-9]{1,2})?(?:[ \t\n\x0B\f\r]*(?:₹|Rs\.?|INR\.?))?"
);

static_re!(
    BALANCE_CLAUSE_RE,
    r"\b(?:avl\.?[ \t]*bal(?:ance)?|avail(?:able)?[ \t]*bal(?:ance)?|total[ \t]*avail\.?[ \t]*bal(?:ance)?|clear[ \t]*bal(?:ance)?|closing[ \t]*bal(?:ance)?|\bbal(?:ance)?)[ \t]*(?:is|was|as[ \t]+on[ \t]+[^:.\r\n]+)?[ \t:=(-]*(?:(?:₹|Rs\.?|INR\.?)[ \t]*)?[0-9,]+(?:\.[0-9]{1,2})?(?:[ \t]*(?:₹|Rs\.?|INR\.?))?"
);

static_re!(
    BALANCE_EXTRACT_RE,
    r"\b(?:avl\.?[ \t]*bal(?:ance)?|avail(?:able)?[ \t]*bal(?:ance)?|total[ \t]*avail\.?[ \t]*bal(?:ance)?|clear[ \t]*bal(?:ance)?|closing[ \t]*bal(?:ance)?|\bbal(?:ance)?)[ \t]*(?:is|was|as[ \t]+on[ \t]+[^:.\r\n]+)?[ \t:=(-]*(?:₹|Rs\.?|INR\.?)?[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)"
);

static_re!(
    LIMIT_EXTRACT_RE,
    r"\b(?:avl\.?|avail\.?|available|remaining|rem\.?)[ \t]+(?:(?:credit|cr\.?)[ \t]+)?(?:limit|lmt)\b(?:[ \t]+(?:is|was|of|remaining|remains?))?[ \t:=(-]*(?:₹|Rs\.?|INR\.?)?[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)"
);

static_re!(
    AMOUNT_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)"
);

static_re!(
    AMOUNT_TRAILING_RE,
    r"\b([0-9,]+(?:\.[0-9]{1,2})?)[ \t]*(?:₹|Rs\.?|INR\.?)"
);

static_re!(
    CONTEXT_AMOUNT_RE,
    r"\b(?:debited|credited|spent|paid|withdrawn|deposited|sent|received|loaded|deducted|charged)(?:[ \t]+(?:by|for|with|of))?[ \t]+(?:(?:₹|Rs\.?|INR\.?)[ \t]*)?([0-9,]+(?:\.[0-9]{1,2})?)\b"
);

static_re!(
    ACCOUNT_MASK_RE,
    r"(?:a/?c|acct|account|ac)[ \t]*(?:no\.?|number)?[ \t]*(?:ending(?:[ \t]+(?:in|with))?)?[ \t]*(?:[xX*•●.\-]+)?([0-9]{3,18})\b"
);

static_re!(
    CARD_MASK_RE,
    r"(?:onecard|slice[ \t]+card|meal[ \t]+card|pluxee[ \t]+card|rupay[ \t]+(?:credit[ \t]+)?card|credit[ \t]+card|debit[ \t]+card|card)[ \t]*(?:no\.?|number)?[ \t]*(?:ending(?:[ \t]+(?:in|with))?)?[ \t]*(?:[xX*•●\-]+)?([0-9]{3,18})\b"
);

static_re!(
    UPI_REF_RE,
    r"(?:upi[ \t]*ref(?:erence)?(?:[ \t]*no\.?)?|utr(?:[ \t]*no\.?)?|rrn|ref(?:erence)?[ \t]*(?:no\.?|id)?|txn[ \t]*id|transaction[ \t]*id)[ \t]*[:#\-]?[ \t]*([A-Za-z0-9]{8,32})\b"
);

static_re!(
    UPI_NARRATION_RE,
    r"(?:Info[:\-]?[ \t]*)?UPI/(?:(?:DR|CR|P2A|P2M|P2P|REV)/)?([0-9]{8,24})/([A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]*\.$|[ \t]+(?:Avl|Avail|Bal|Ref|UPI|Call)\b|/|$)"
);

static_re!(
    UPI_COLON_OR_SLASH_REF_RE,
    r"\bUPI[:/](?:(?:DR|CR|P2A|P2M|P2P|REV)/)?([0-9]{8,24})(?:[/. \t]|$)"
);

// --- Structured fintech & card templates -----------------------------------

static_re!(
    CARD_SPENT_FRONT_RE,
    r"(?:spent|used|charged)[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+(?:on|using)[ \t]+[^.\r\n]*?(?:card|onecard)[ \t]*(?:no\.?[ \t]*)?(?:ending(?:[ \t]+(?:in|with))?[ \t]*)?(?:[xX*•●\-]+)?([0-9]{3,18})?[ \t]+at[ \t]+([A-Za-z0-9_.\-& ]{1,60}?)(?:[ \t]+(?:on|via|avl|avail|available|bal|limit)\b|[ \t]*[.,]|$)"
);

static_re!(
    CARD_AMT_SPENT_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+(?:spent|used)[ \t]+on[ \t]+(?:your[ \t]+)?[^.\r\n]*?(?:card|onecard)[ \t]*(?:no\.?[ \t]*)?(?:ending(?:[ \t]+(?:in|with))?[ \t]*)?(?:[xX*•●\-]+)?([0-9]{3,18})?[ \t]+(?:at|for)[ \t]+([A-Za-z0-9_.\-& ]{1,60}?)(?:[ \t]+(?:on|via|avl|avail|available|bal|limit)\b|[ \t]*[.,]|$)"
);

static_re!(
    REFUND_FROM_RE,
    r"\brefund[ \t]+of[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+from[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]+(?:has|is|was|processed|credited|via|to|into|ref)\b|[ \t]*[.,]|$)"
);

static_re!(
    PAYMENT_TO_MERCHANT_RE,
    r"\b(?:payment[ \t]+of|paid)[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+(?:to|at|towards)[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]+(?:via|using|from|debited|is|was|successful|ref|upi|avl|avail|bal)\b|[ \t]*[.,]|$)"
);

static_re!(
    AMT_PAID_TO_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+(?:paid|transferred|sent|debited|spent|used)[ \t]+(?:at|to|towards)[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]+(?:via|using|from|on|ref|upi|utr|avl|avail|bal|is|was|successful)\b|[ \t]*[.,]|$)"
);

static_re!(
    MERCHANT_USING_FINTECH_RE,
    r"\bspent[ \t]+at[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)[ \t]+(?:using|via|on)\b"
);

static_re!(
    TO_AT_MERCHANT_RE,
    r"\b(?:trf[ \t]+to|transferred[ \t]+to|paid[ \t]+to|upi[ \t]+txn[ \t]+to|payment[ \t]+to|to[ \t]+VPA|towards|to|at)[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]*\.$|[ \t]+(?:on|via|using|from|ref|refno|utr|upi|avl|avail|available|bal|if|call|is|was|successful)\b|[ \t]*[,;]|$)"
);

static_re!(
    FOR_MERCHANT_RE,
    r"\bfor[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]*\.$|[ \t]+(?:on|via|using|ref|utr|upi|avl|avail|available|bal|is|was|successful)\b|[ \t]*[,;]|$)"
);

static_re!(
    FROM_BY_MERCHANT_RE,
    r"\b(?:from|by)[ \t]+([+A-Za-z0-9_.\-@ &/]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]*\.$|[ \t]+(?:on|via|using|ref|refno|utr|upi|avl|avail|available|bal|to|in|into)\b|[ \t]*[,;]|$)"
);

static_re!(
    SPEND_VERB_RE,
    r"\b(?:debited|withdrawn|spent|paid|deducted|charged|used|transferred|sent|dr\.?)\b"
);

static_re!(
    RECEIVE_VERB_RE,
    r"\b(?:credited|deposited|received|loaded|refund(?:ed)?|reversed|reversal|cashback|cr\.?)\b"
);

static_re!(
    FAILED_OR_FUTURE_RE,
    r"\b(?:failed|declined|unsuccessful|not[ \t]+debited|could[ \t]+not[ \t]+be[ \t]+debited|will[ \t]+be[ \t]+debited|is[ \t]+due|payment[ \t]+due|request[ \t]+for|sms[ \t]+alerts?[ \t]+will[ \t]+be[ \t]+sent)\b"
);

static_re!(
    CREDITED_TO_ACCT_OR_WALLET_RE,
    r"\bcredited[ \t]+(?:to|in|into)[ \t]+(?:your[ \t]+)?(?:[A-Za-z0-9 ]{0,30}?)(?:a/?c|acct|account|wallet|card|onecard|balance)\b"
);

static_re!(
    TRAILING_NOISE_RE,
    r"[ \t]+(?:on|dt|via|using|thru|through|ref|refno|utr|upi|bank|a/?c|ac|account|is|was|successful|successfully)$"
);

const KNOWN_FINTECH_SENDERS: &[&str] = &[
    "AIRBNK", "JIOPAY", "JIOBNK", "JIOPBS", "DOPBNK", "IPPB", "NSDLPB", "FINOPB", "ONECRD",
    "ONECAR", "ONECARD", "FPLONE", "SLICE", "SLICEI", "SLICEIT", "SLCEIT", "SLCBNK", "CRED",
    "CREDIN", "LAZYPAY", "LZYPAY", "JUPITR", "PHONEP", "PHONEPE", "PHONPE", "PAYTM", "PAYTMB",
    "GPAYIN", "GPAY", "AMZPAY", "APAY", "BHIMUP", "BHIM", "MOBIKW", "FREECH", "CSHFRE", "JUSPAY",
    "PLUXEE",
];

fn extract_sender_core(sender: &str) -> &str {
    let parts: Vec<&str> = sender.split('-').filter(|p| !p.is_empty()).collect();
    match parts.len() {
        0 => sender,
        1 => parts[0],
        2 => {
            if KNOWN_FINTECH_SENDERS
                .iter()
                .any(|c| c.eq_ignore_ascii_case(parts[0]))
            {
                parts[0]
            } else {
                parts[1]
            }
        }
        _ => parts[1],
    }
}

fn is_promo_dlt_sender(sender: &str) -> bool {
    let s = sender.trim();
    let bytes = s.as_bytes();
    bytes.len() >= 4
        && bytes[bytes.len() - 2] == b'-'
        && bytes[bytes.len() - 1].eq_ignore_ascii_case(&b'P')
}

/// Maps a canonical (or DLT-wrapped) fintech / payment-bank sender ID to its display name.
/// Returns `None` if `canonical_sender` is not one of the supported entities.
pub fn fintech_bank_name(canonical_sender: &str) -> Option<&'static str> {
    let trimmed = canonical_sender.trim();
    if trimmed.is_empty() {
        return None;
    }
    let core = extract_sender_core(trimmed);
    let upper = core.to_ascii_uppercase();
    match upper.as_str() {
        "AIRBNK" => Some("Airtel Payments Bank"),
        "JIOPAY" => Some("JioPay"),
        "JIOBNK" | "JIOPBS" => Some("Jio Payments Bank"),
        "DOPBNK" | "IPPB" => Some("India Post Payments Bank"),
        "NSDLPB" => Some("NSDL Payments Bank"),
        "FINOPB" => Some("Fino Payments Bank"),
        "ONECRD" | "ONECAR" | "ONECARD" | "FPLONE" => Some("OneCard"),
        "SCAPIA" => Some("Scapia"),
        "SLICE" | "SLICEI" | "SLICEIT" | "SLCEIT" | "SLCBNK" => Some("Slice"),
        "CRED" | "CREDIN" => Some("CRED"),
        "LAZYPAY" | "LZYPAY" => Some("LazyPay"),
        "JUPITR" => Some("Jupiter"),
        "PHONEP" | "PHONEPE" | "PHONPE" => Some("PhonePe"),
        "PAYTM" => Some("Paytm"),
        "PAYTMB" => Some("Paytm Payments Bank"),
        "GPAYIN" | "GPAY" => Some("Google Pay"),
        "AMZPAY" | "APAY" => Some("Amazon Pay"),
        "BHIMUP" | "BHIM" => Some("BHIM"),
        "MOBIKW" => Some("MobiKwik"),
        "FREECH" => Some("Freecharge"),
        "CSHFRE" => Some("Cashfree"),
        "JUSPAY" => Some("Juspay"),
        "PLUXEE" => Some("Pluxee"),
        _ => None,
    }
}

/// Parses an SMS alert from a known Indian payment bank, credit card app,
/// wallet, or fintech rail into a [`ParsedPayment`].
///
/// Pre-masks `Avl Limit / Avail Lmt / Available Limit` clauses before extracting
/// transaction amounts so card credit limits never become the transaction amount.
pub fn parse_fintech_sms(canonical_sender: &str, body: &str) -> Option<ParsedPayment> {
    if is_promo_dlt_sender(canonical_sender) {
        return None;
    }
    let bank = fintech_bank_name(canonical_sender)?;
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_INPUT_BYTES {
        return None;
    }
    if is_non_transaction(trimmed) {
        return None;
    }
    if FAILED_OR_FUTURE_RE.is_match(trimmed) {
        return None;
    }

    let sender_core = extract_sender_core(canonical_sender.trim()).to_ascii_uppercase();
    let balance_paise = extract_balance_or_limit_paise(trimmed);
    let upi_ref = extract_upi_ref(trimmed);

    // Pre-mask credit-limit clauses first, then balance clauses, before any
    // amount extraction so limits/balances never leak into amount_paise.
    let no_limit = CREDIT_LIMIT_CLAUSE_RE.replace_all(trimmed, " ");
    let no_bal_or_limit = BALANCE_CLAUSE_RE.replace_all(&no_limit, " ");

    // 1. Structured card / refund / payment templates on limit-masked text.
    if let Some(payment) = try_structured_fintech_sms(
        &sender_core,
        bank,
        trimmed,
        &no_bal_or_limit,
        balance_paise,
        upi_ref.clone(),
    ) {
        return Some(payment);
    }

    // 2. Generic fintech/payment-bank extraction on limit-and-balance-masked text.
    let amount_paise = extract_tx_amount_paise(&no_bal_or_limit)?;

    let has_spend = SPEND_VERB_RE.is_match(&no_bal_or_limit);
    let has_receive = RECEIVE_VERB_RE.is_match(&no_bal_or_limit);
    if !has_spend && !has_receive {
        return None;
    }

    let lower_masked = no_bal_or_limit.to_ascii_lowercase();
    let is_income = determine_is_income(&lower_masked, has_spend, has_receive);

    let account_mask = extract_mask(&no_bal_or_limit);
    let raw_merchant = extract_merchant(&no_bal_or_limit, is_income);
    let mut merchant = raw_merchant
        .as_deref()
        .map(clean_merchant)
        .unwrap_or_else(|| "Unknown".to_string());

    if merchant == "Unknown" {
        if is_income && lower_masked.contains("cashback") {
            merchant = "Cashback".to_string();
        } else if !is_income
            && (lower_masked.contains("aeps") || lower_masked.contains("cash withdrawal"))
        {
            merchant = "Cash Withdrawal".to_string();
        } else if is_income && lower_masked.contains("loaded") && bank == "Pluxee" {
            merchant = "Pluxee".to_string();
        }
    }

    let payment_method =
        classify_payment_method(&sender_core, trimmed, is_income, upi_ref.is_some());
    let needs_review = merchant == "Unknown" && account_mask.is_none() && balance_paise.is_none();

    Some(ParsedPayment {
        amount_paise,
        merchant,
        is_income,
        upi_ref,
        balance_paise,
        account_mask,
        bank_name: Some(bank.to_string()),
        needs_review,
        payment_method,
        note: None,
    })
}

fn try_structured_fintech_sms(
    sender_core: &str,
    bank: &'static str,
    full_body: &str,
    masked_body: &str,
    balance_paise: Option<i64>,
    upi_ref: Option<String>,
) -> Option<ParsedPayment> {
    // Card spend front: "Spent Rs. 1,250.00 on OneCard ending 4321 at SWIGGY..."
    if let Some(caps) = CARD_SPENT_FRONT_RE.captures(masked_body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let mask = caps
            .get(2)
            .map(|m| truncate_mask(m.as_str()))
            .or_else(|| extract_mask(masked_body));
        let merchant = clean_merchant(caps.get(3)?.as_str());
        let payment_method =
            classify_payment_method(sender_core, full_body, false, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: false,
            upi_ref,
            balance_paise,
            account_mask: mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // Card spend amount-first: "Rs. 499.00 spent on your OneCard XX4321 at Zomato..."
    if let Some(caps) = CARD_AMT_SPENT_RE.captures(masked_body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let mask = caps
            .get(2)
            .map(|m| truncate_mask(m.as_str()))
            .or_else(|| extract_mask(masked_body));
        let merchant = clean_merchant(caps.get(3)?.as_str());
        let payment_method =
            classify_payment_method(sender_core, full_body, false, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: false,
            upi_ref,
            balance_paise,
            account_mask: mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // Refund from merchant: "Refund of Rs. 499.00 from Zomato has been credited..."
    if let Some(caps) = REFUND_FROM_RE.captures(masked_body)
        && RECEIVE_VERB_RE.is_match(masked_body)
    {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let merchant = clean_merchant(caps.get(2)?.as_str());
        let mask = extract_mask(masked_body);
        let payment_method =
            classify_payment_method(sender_core, full_body, true, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: true,
            upi_ref,
            balance_paise,
            account_mask: mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // Payment of X to/at/towards Merchant
    if let Some(caps) = PAYMENT_TO_MERCHANT_RE.captures(masked_body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let candidate = caps.get(2)?.as_str();
        let merchant = clean_merchant(candidate);
        if merchant != "Unknown" {
            let mask = extract_mask(masked_body);
            let payment_method =
                classify_payment_method(sender_core, full_body, false, upi_ref.is_some());
            return Some(ParsedPayment {
                amount_paise,
                merchant,
                is_income: false,
                upi_ref,
                balance_paise,
                account_mask: mask,
                bank_name: Some(bank.to_string()),
                needs_review: false,
                payment_method,
                note: None,
            });
        }
    }

    // "Rs. 450.00 paid to Zepto via CRED UPI" / "Rs. 500.00 debited ... to Swiggy"
    if let Some(caps) = AMT_PAID_TO_RE.captures(masked_body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let merchant = clean_merchant(caps.get(2)?.as_str());
        if merchant != "Unknown" {
            let mask = extract_mask(masked_body);
            let payment_method =
                classify_payment_method(sender_core, full_body, false, upi_ref.is_some());
            return Some(ParsedPayment {
                amount_paise,
                merchant,
                is_income: false,
                upi_ref,
                balance_paise,
                account_mask: mask,
                bank_name: Some(bank.to_string()),
                needs_review: false,
                payment_method,
                note: None,
            });
        }
    }

    None
}

fn determine_is_income(lower_masked: &str, has_spend: bool, has_receive: bool) -> bool {
    if !has_receive {
        return false;
    }
    if !has_spend {
        // Guard against "Rs 500 credited to JioAutoPay" style biller-side wording
        // unless it's a refund/cashback or credited to user's own account/wallet/card.
        if lower_masked.contains("credited to")
            && !CREDITED_TO_ACCT_OR_WALLET_RE.is_match(lower_masked)
            && !lower_masked.contains("refund")
            && !lower_masked.contains("cashback")
        {
            return false;
        }
        return true;
    }
    // Both spend and receive verbs present: refund/cashback or explicit account credit wins
    // unless a clear spend-to-merchant phrase leads.
    lower_masked.contains("refund")
        || lower_masked.contains("cashback credited")
        || lower_masked.contains("cashback received")
        || CREDITED_TO_ACCT_OR_WALLET_RE.is_match(lower_masked)
}

fn parse_positive_amount(raw: &str) -> Option<i64> {
    let cleaned = raw.replace(',', "");
    parse_amount_paise(Some(&cleaned)).filter(|&v| v > 0)
}

fn extract_tx_amount_paise(masked_body: &str) -> Option<i64> {
    if let Some(caps) = AMOUNT_RE.captures(masked_body)
        && let Some(m) = caps.get(1)
        && let Some(paise) = parse_positive_amount(m.as_str())
    {
        return Some(paise);
    }
    if let Some(caps) = AMOUNT_TRAILING_RE.captures(masked_body)
        && let Some(m) = caps.get(1)
        && let Some(paise) = parse_positive_amount(m.as_str())
    {
        return Some(paise);
    }
    CONTEXT_AMOUNT_RE
        .captures(masked_body)
        .and_then(|c| c.get(1))
        .and_then(|m| parse_positive_amount(m.as_str()))
}

fn extract_balance_or_limit_paise(text: &str) -> Option<i64> {
    if let Some(caps) = BALANCE_EXTRACT_RE.captures(text)
        && let Some(m) = caps.get(1)
        && let Some(v) = parse_positive_amount(m.as_str())
    {
        return Some(v);
    }
    LIMIT_EXTRACT_RE
        .captures(text)
        .and_then(|c| c.get(1))
        .and_then(|m| parse_positive_amount(m.as_str()))
}

fn extract_mask(text: &str) -> Option<String> {
    ACCOUNT_MASK_RE
        .captures(text)
        .and_then(|c| c.get(1))
        .or_else(|| CARD_MASK_RE.captures(text).and_then(|c| c.get(1)))
        .map(|m| truncate_mask(m.as_str()))
}

fn truncate_mask(digits: &str) -> String {
    let len = digits.len();
    if len > 4 {
        digits[len - 4..].to_string()
    } else {
        digits.to_string()
    }
}

fn extract_upi_ref(text: &str) -> Option<String> {
    for caps in UPI_REF_RE.captures_iter(text) {
        if let Some(m) = caps.get(1) {
            let val = m.as_str();
            if val.chars().any(|c| c.is_ascii_digit()) {
                return Some(val.to_string());
            }
        }
    }
    if let Some(caps) = UPI_NARRATION_RE.captures(text)
        && let Some(m) = caps.get(1)
    {
        return Some(m.as_str().to_string());
    }
    UPI_COLON_OR_SLASH_REF_RE
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

fn extract_merchant(masked_body: &str, is_income: bool) -> Option<String> {
    if let Some(caps) = UPI_NARRATION_RE.captures(masked_body)
        && let Some(m) = caps.get(2)
    {
        return Some(m.as_str().to_string());
    }
    if is_income {
        if let Some(caps) = FROM_BY_MERCHANT_RE.captures(masked_body)
            && let Some(m) = caps.get(1)
        {
            return Some(m.as_str().to_string());
        }
    } else {
        if let Some(caps) = MERCHANT_USING_FINTECH_RE.captures(masked_body)
            && let Some(m) = caps.get(1)
        {
            return Some(m.as_str().to_string());
        }
        if let Some(caps) = TO_AT_MERCHANT_RE.captures(masked_body)
            && let Some(m) = caps.get(1)
        {
            let cand = clean_merchant(m.as_str());
            if cand != "Unknown" {
                return Some(cand);
            }
        }
        if let Some(caps) = FOR_MERCHANT_RE.captures(masked_body)
            && let Some(m) = caps.get(1)
        {
            let cand = clean_merchant(m.as_str());
            if cand != "Unknown" {
                return Some(cand);
            }
        }
    }
    None
}

fn classify_payment_method(
    sender_core: &str,
    text: &str,
    is_income: bool,
    has_upi_ref: bool,
) -> Option<String> {
    let lower = text.to_ascii_lowercase();

    if lower.contains("credit line") || lower.contains("zip") && sender_core == "MOBIKW" {
        return Some("CREDIT_LINE".to_string());
    }
    if matches!(sender_core, "LAZYPAY" | "LZYPAY") && !lower.contains("upi") {
        return Some("CREDIT_LINE".to_string());
    }
    if lower.contains("upi lite") {
        return Some("UPI_LITE".to_string());
    }
    if (lower.contains("rupay") || lower.contains("credit card")) && lower.contains("upi") {
        return Some("RUPAY_CC".to_string());
    }
    if !is_income
        && (lower.contains("credit card")
            || matches!(sender_core, "ONECRD" | "ONECAR" | "ONECARD" | "FPLONE")
            || (matches!(
                sender_core,
                "SLICE" | "SLICEI" | "SLICEIT" | "SLCEIT" | "SLCBNK"
            ) && lower.contains("card")))
    {
        return Some("CREDIT_CARD".to_string());
    }
    if !is_income && lower.contains("debit card") {
        return Some("DEBIT_CARD".to_string());
    }
    if lower.contains("meal card") || lower.contains("pluxee card") || lower.contains("credit card")
    {
        return Some("CARD".to_string());
    }
    if lower.contains("upi")
        || lower.contains("vpa")
        || lower.contains('@')
        || has_upi_ref
        || matches!(
            sender_core,
            "BHIMUP"
                | "BHIM"
                | "GPAYIN"
                | "GPAY"
                | "CRED"
                | "CREDIN"
                | "PHONEP"
                | "PHONEPE"
                | "PHONPE"
        )
    {
        return Some("UPI".to_string());
    }
    if lower.contains("wallet") {
        return Some("WALLET".to_string());
    }
    None
}

fn clean_merchant(raw: &str) -> String {
    let mut name = raw.trim().to_string();

    if let Some((vpa_user, _domain)) = name.split_once('@') {
        let user = vpa_user.trim();
        let lower_user = user.to_ascii_lowercase();
        if lower_user.starts_with("paytmqr") {
            name = "Paytm Merchant".to_string();
        } else if lower_user.starts_with("bharatpe") {
            name = "BharatPe Merchant".to_string();
        } else if lower_user.starts_with("gpay") || lower_user.starts_with("googlepay") {
            name = "Google Pay Merchant".to_string();
        } else if lower_user.starts_with("phonepe") {
            name = "PhonePe Merchant".to_string();
        } else if user.len() == 10
            && user.bytes().all(|b| b.is_ascii_digit())
            && user.starts_with(['6', '7', '8', '9'])
        {
            name = user.to_string();
        } else {
            let head = user.split(['.', '_', '-']).next().unwrap_or(user);
            let stripped = head.trim_end_matches(|c: char| c.is_ascii_digit());
            if stripped.len() >= 3 {
                name = capitalize_first(&stripped.to_ascii_lowercase());
            } else {
                name = user.to_string();
            }
        }
    }

    loop {
        let trimmed = TRAILING_NOISE_RE.replace(&name, "").to_string();
        if trimmed.len() == name.len() {
            break;
        }
        name = trimmed;
    }

    name = name
        .trim_matches(|c: char| c.is_whitespace() || ".,:;-/".contains(c))
        .to_string();

    let lower = name.to_ascii_lowercase();
    if name.is_empty()
        || matches!(
            lower.as_str(),
            "your"
                | "your a/c"
                | "your account"
                | "your wallet"
                | "account"
                | "bank"
                | "upi"
                | "upi txn"
                | "upi payment"
                | "vpa"
                | "self"
                | "txn"
                | "transaction"
                | "payment"
                | "wallet"
                | "card"
                | "customer"
                | "user"
                | "unknown"
        )
        || (name.bytes().all(|b| b.is_ascii_digit()) && !(8..=10).contains(&name.len()))
    {
        return "Unknown".to_string();
    }

    if name == lower {
        capitalize_first(&name)
    } else {
        name
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_all_fintech_and_payment_bank_senders() {
        assert_eq!(fintech_bank_name("AIRBNK"), Some("Airtel Payments Bank"));
        assert_eq!(fintech_bank_name("JIOPAY"), Some("JioPay"));
        assert_eq!(fintech_bank_name("JIOBNK"), Some("Jio Payments Bank"));
        assert_eq!(fintech_bank_name("JIOPBS"), Some("Jio Payments Bank"));
        assert_eq!(
            fintech_bank_name("DOPBNK"),
            Some("India Post Payments Bank")
        );
        assert_eq!(fintech_bank_name("IPPB"), Some("India Post Payments Bank"));
        assert_eq!(fintech_bank_name("NSDLPB"), Some("NSDL Payments Bank"));
        assert_eq!(fintech_bank_name("FINOPB"), Some("Fino Payments Bank"));

        assert_eq!(fintech_bank_name("ONECRD"), Some("OneCard"));
        assert_eq!(fintech_bank_name("ONECAR"), Some("OneCard"));
        assert_eq!(fintech_bank_name("ONECARD"), Some("OneCard"));
        assert_eq!(fintech_bank_name("FPLONE"), Some("OneCard"));

        assert_eq!(fintech_bank_name("SLICE"), Some("Slice"));
        assert_eq!(fintech_bank_name("SLICEI"), Some("Slice"));
        assert_eq!(fintech_bank_name("SLICEIT"), Some("Slice"));
        assert_eq!(fintech_bank_name("SLCEIT"), Some("Slice"));
        assert_eq!(fintech_bank_name("SLCBNK"), Some("Slice"));

        assert_eq!(fintech_bank_name("CRED"), Some("CRED"));
        assert_eq!(fintech_bank_name("CREDIN"), Some("CRED"));
        assert_eq!(fintech_bank_name("LAZYPAY"), Some("LazyPay"));
        assert_eq!(fintech_bank_name("LZYPAY"), Some("LazyPay"));
        assert_eq!(fintech_bank_name("JUPITR"), Some("Jupiter"));

        assert_eq!(fintech_bank_name("PHONEP"), Some("PhonePe"));
        assert_eq!(fintech_bank_name("PAYTM"), Some("Paytm"));
        assert_eq!(fintech_bank_name("PAYTMB"), Some("Paytm Payments Bank"));
        assert_eq!(fintech_bank_name("GPAYIN"), Some("Google Pay"));
        assert_eq!(fintech_bank_name("AMZPAY"), Some("Amazon Pay"));
        assert_eq!(fintech_bank_name("BHIMUP"), Some("BHIM"));
        assert_eq!(fintech_bank_name("MOBIKW"), Some("MobiKwik"));
        assert_eq!(fintech_bank_name("FREECH"), Some("Freecharge"));
        assert_eq!(fintech_bank_name("CSHFRE"), Some("Cashfree"));
        assert_eq!(fintech_bank_name("JUSPAY"), Some("Juspay"));
        assert_eq!(fintech_bank_name("PLUXEE"), Some("Pluxee"));

        // DLT-wrapped sender & unknown sender checks.
        assert_eq!(fintech_bank_name("AD-ONECRD-S"), Some("OneCard"));
        assert_eq!(fintech_bank_name("HDFCBK"), None);
        assert_eq!(fintech_bank_name(""), None);
    }

    #[test]
    fn parses_onecard_spend_and_refund() {
        let spend = parse_fintech_sms(
            "ONECRD",
            "You spent Rs. 1,250.00 on OneCard ending 4321 at SWIGGY on 12-Jan-27. Avl Limit: Rs. 48,750.00.",
        )
        .expect("onecard spend");
        assert!(!spend.is_income);
        assert_eq!(spend.amount_paise, 125_000);
        assert_eq!(spend.merchant, "SWIGGY");
        assert_eq!(spend.account_mask.as_deref(), Some("4321"));
        assert_eq!(spend.balance_paise, Some(4_875_000));
        assert_eq!(spend.bank_name.as_deref(), Some("OneCard"));
        assert_eq!(spend.payment_method.as_deref(), Some("CREDIT_CARD"));

        let refund = parse_fintech_sms(
            "FPLONE",
            "Refund of Rs. 499.00 from Zomato has been credited to your OneCard ending 4321. Avail Lmt: Rs. 50,000.00",
        )
        .expect("onecard refund");
        assert!(refund.is_income);
        assert_eq!(refund.amount_paise, 49_900);
        assert_eq!(refund.merchant, "Zomato");
        assert_eq!(refund.account_mask.as_deref(), Some("4321"));
        assert_eq!(refund.balance_paise, Some(5_000_000));
        assert_eq!(refund.bank_name.as_deref(), Some("OneCard"));
    }

    #[test]
    fn parses_slice_upi_and_card_transactions() {
        let upi = parse_fintech_sms(
            "SLCBNK",
            "Rs 350.00 debited from slice account XX1234 to Swiggy via UPI. Ref: 123456789012. Avl Bal: Rs 4,650.00",
        )
        .expect("slice upi");
        assert!(!upi.is_income);
        assert_eq!(upi.amount_paise, 35_000);
        assert_eq!(upi.merchant, "Swiggy");
        assert_eq!(upi.account_mask.as_deref(), Some("1234"));
        assert_eq!(upi.upi_ref.as_deref(), Some("123456789012"));
        assert_eq!(upi.balance_paise, Some(465_000));
        assert_eq!(upi.bank_name.as_deref(), Some("Slice"));
        assert_eq!(upi.payment_method.as_deref(), Some("UPI"));

        let card = parse_fintech_sms(
            "SLICEIT",
            "Spent Rs. 1,200.00 on slice card XX5678 at Amazon. Avl Limit: Rs. 18,800.00",
        )
        .expect("slice card");
        assert!(!card.is_income);
        assert_eq!(card.amount_paise, 120_000);
        assert_eq!(card.merchant, "Amazon");
        assert_eq!(card.account_mask.as_deref(), Some("5678"));
        assert_eq!(card.balance_paise, Some(1_880_000));
        assert_eq!(card.payment_method.as_deref(), Some("CREDIT_CARD"));
    }

    #[test]
    fn parses_airtel_payments_bank_debit_credit_and_ignores_notice() {
        let debit = parse_fintech_sms(
            "AIRBNK",
            "Dear Customer, Rs. 500.00 debited from your Airtel Payments Bank A/c XX1234 on 01-01-2027 towards UPI/P2M/123456789012/Swiggy. Avl Bal: Rs. 2,500.00.",
        )
        .expect("airtel debit");
        assert!(!debit.is_income);
        assert_eq!(debit.amount_paise, 50_000);
        assert_eq!(debit.merchant, "Swiggy");
        assert_eq!(debit.account_mask.as_deref(), Some("1234"));
        assert_eq!(debit.upi_ref.as_deref(), Some("123456789012"));
        assert_eq!(debit.balance_paise, Some(250_000));
        assert_eq!(debit.bank_name.as_deref(), Some("Airtel Payments Bank"));
        assert_eq!(debit.payment_method.as_deref(), Some("UPI"));

        let credit = parse_fintech_sms(
            "AIRBNK",
            "INR 1,500.00 credited to your Airtel Payments Bank A/c XX1234 on 01Jan27 by Priya. Ref: 412345678901. Avl Bal: Rs. 4,000.00",
        )
        .expect("airtel credit");
        assert!(credit.is_income);
        assert_eq!(credit.amount_paise, 150_000);
        assert_eq!(credit.merchant, "Priya");
        assert_eq!(credit.upi_ref.as_deref(), Some("412345678901"));
        assert_eq!(credit.balance_paise, Some(400_000));

        // Regulatory SMS alert threshold notice must not book.
        assert!(
            parse_fintech_sms(
                "AIRBNK",
                "Important: Effective 1 Jan 27, SMS alerts will be sent only for txns above Rs 100. No charges will apply for these SMSs.",
            )
            .is_none()
        );
    }

    #[test]
    fn parses_jiopay_and_jio_payments_bank() {
        let jio_debit = parse_fintech_sms(
            "JIOBNK",
            "Rs. 320.00 debited from Jio Payments Bank A/c XX4321 for UPI txn to Zepto. Ref No: 412345678901. Avl Bal: Rs. 1,680.00",
        )
        .expect("jio bank debit");
        assert!(!jio_debit.is_income);
        assert_eq!(jio_debit.amount_paise, 32_000);
        assert_eq!(jio_debit.merchant, "Zepto");
        assert_eq!(jio_debit.account_mask.as_deref(), Some("4321"));
        assert_eq!(jio_debit.upi_ref.as_deref(), Some("412345678901"));
        assert_eq!(jio_debit.balance_paise, Some(168_000));
        assert_eq!(jio_debit.bank_name.as_deref(), Some("Jio Payments Bank"));

        let jiopay_cb = parse_fintech_sms(
            "JIOPAY",
            "Cashback of Rs. 25.00 credited to your JioPay Wallet. Bal: Rs. 450.00",
        )
        .expect("jiopay cashback");
        assert!(jiopay_cb.is_income);
        assert_eq!(jiopay_cb.amount_paise, 2_500);
        assert_eq!(jiopay_cb.balance_paise, Some(45_000));
        assert_eq!(jiopay_cb.bank_name.as_deref(), Some("JioPay"));
    }

    #[test]
    fn parses_ippb_debit_and_dbt_credit() {
        let debit = parse_fintech_sms(
            "IPPB",
            "A/c XX1234 debited by Rs 500.00 on 01-01-27 towards UPI/123456789012/Ramesh. Avl Bal Rs 3,500.00 -IPPB",
        )
        .expect("ippb debit");
        assert!(!debit.is_income);
        assert_eq!(debit.amount_paise, 50_000);
        assert_eq!(debit.merchant, "Ramesh");
        assert_eq!(debit.account_mask.as_deref(), Some("1234"));
        assert_eq!(debit.upi_ref.as_deref(), Some("123456789012"));
        assert_eq!(debit.balance_paise, Some(350_000));
        assert_eq!(debit.bank_name.as_deref(), Some("India Post Payments Bank"));

        let dbt = parse_fintech_sms(
            "DOPBNK",
            "Your IPPB A/c XX1234 is credited with Rs. 2,000.00 on 01/01/27 by DBT/Govt Subsidy. Avl Bal: Rs. 5,500.00",
        )
        .expect("ippb dbt credit");
        assert!(dbt.is_income);
        assert_eq!(dbt.amount_paise, 200_000);
        assert_eq!(dbt.merchant, "DBT/Govt Subsidy");
        assert_eq!(dbt.account_mask.as_deref(), Some("1234"));
        assert_eq!(dbt.balance_paise, Some(550_000));
        assert_eq!(dbt.bank_name.as_deref(), Some("India Post Payments Bank"));
    }

    #[test]
    fn credit_limit_clauses_never_become_transaction_amount() {
        for (sender, msg) in [
            (
                "ONECRD",
                "OneCard XX4321 spent alert. Avl Limit: Rs 48,750.00",
            ),
            (
                "ONECAR",
                "Your OneCard XX4321 has a payment update. Avail Lmt: INR 1,12,300.00",
            ),
            (
                "SLICE",
                "Slice card XX5678 debited alert. Available Limit is Rs. 62,762.76",
            ),
            (
                "LAZYPAY",
                "LazyPay alert: Avl. Limit INR 25,000.00 on your account.",
            ),
            (
                "ONECRD",
                "Great news! Your credit limit on Card ending 4321 has been increased to Rs 2,50,000. Available Limit: Rs 2,50,000.00",
            ),
        ] {
            assert!(
                parse_fintech_sms(sender, msg).is_none(),
                "limit-only SMS must not book as transaction: {msg}"
            );
        }

        // Real spend followed by a limit clause must keep the spend amount, not the limit.
        let real = parse_fintech_sms(
            "LAZYPAY",
            "Rs. 340.00 spent on Swiggy using LazyPay. Available Limit: Rs. 9,660.00",
        )
        .expect("lazypay spend with limit footer");
        assert!(!real.is_income);
        assert_eq!(real.amount_paise, 34_000);
        assert_eq!(real.balance_paise, Some(966_000));
        assert_eq!(real.payment_method.as_deref(), Some("CREDIT_LINE"));
    }

    #[test]
    fn parses_other_payment_banks_cards_and_wallets() {
        let cred = parse_fintech_sms(
            "CRED",
            "CRED UPI: Payment of Rs. 1,200.00 at Starbucks successful. Ref 123456789012",
        )
        .expect("cred");
        assert!(!cred.is_income);
        assert_eq!(cred.amount_paise, 120_000);
        assert_eq!(cred.merchant, "Starbucks");
        assert_eq!(cred.upi_ref.as_deref(), Some("123456789012"));
        assert_eq!(cred.bank_name.as_deref(), Some("CRED"));
        assert_eq!(cred.payment_method.as_deref(), Some("UPI"));

        let jupiter = parse_fintech_sms(
            "JUPITR",
            "Rs. 420.00 debited from Jupiter A/c XX1234 for UPI payment to Blue Tokai. Ref: 123456789012. Avl Bal: Rs. 8,580.00",
        )
        .expect("jupiter");
        assert!(!jupiter.is_income);
        assert_eq!(jupiter.amount_paise, 42_000);
        assert_eq!(jupiter.merchant, "Blue Tokai");
        assert_eq!(jupiter.bank_name.as_deref(), Some("Jupiter"));

        let pluxee = parse_fintech_sms(
            "PLUXEE",
            "Rs. 240.00 spent on Pluxee Meal Card XX1234 at FreshMenu on 01-Jan-27. Avl Bal: Rs. 1,760.00",
        )
        .expect("pluxee");
        assert!(!pluxee.is_income);
        assert_eq!(pluxee.amount_paise, 24_000);
        assert_eq!(pluxee.merchant, "FreshMenu");
        assert_eq!(pluxee.account_mask.as_deref(), Some("1234"));
        assert_eq!(pluxee.bank_name.as_deref(), Some("Pluxee"));
        assert_eq!(pluxee.payment_method.as_deref(), Some("CARD"));

        let nsdl = parse_fintech_sms(
            "NSDLPB",
            "NSDL Payments Bank: Rs. 650.00 debited from A/c XX7890 on 01-Jan-27 to Swiggy via UPI. Ref 123456789012. Avl Bal Rs. 2,350.00",
        )
        .expect("nsdl");
        assert_eq!(nsdl.amount_paise, 65_000);
        assert_eq!(nsdl.merchant, "Swiggy");
        assert_eq!(nsdl.bank_name.as_deref(), Some("NSDL Payments Bank"));

        let fino = parse_fintech_sms(
            "FINOPB",
            "Dear Customer, your Fino Payments Bank A/c XX5678 is debited by Rs. 300.00 on 01-01-27 for UPI txn to BookMyShow. Ref: 123456789012. Avl Bal: Rs. 1,200.00",
        )
        .expect("fino");
        assert_eq!(fino.amount_paise, 30_000);
        assert_eq!(fino.merchant, "BookMyShow");
        assert_eq!(fino.bank_name.as_deref(), Some("Fino Payments Bank"));

        let paytm = parse_fintech_sms(
            "PAYTM",
            "Rs. 120.00 paid to Metro Rail from Paytm Wallet. Avl Bal: Rs. 380.00",
        )
        .expect("paytm");
        assert_eq!(paytm.amount_paise, 12_000);
        assert_eq!(paytm.merchant, "Metro Rail");
        assert_eq!(paytm.bank_name.as_deref(), Some("Paytm"));
        assert_eq!(paytm.payment_method.as_deref(), Some("WALLET"));

        // Promotional DLT suffix must never parse.
        assert!(
            parse_fintech_sms(
                "VM-ONECRD-P",
                "You spent Rs. 500 on OneCard ending 4321 at Swiggy.",
            )
            .is_none()
        );
    }

    #[test]
    fn parses_upi_wallets_and_payment_gateways() {
        let phonepe = parse_fintech_sms(
            "PHONEP",
            "Paid Rs. 250.00 to Swiggy via PhonePe UPI. Ref: 123456789012.",
        )
        .expect("phonepe");
        assert!(!phonepe.is_income);
        assert_eq!(phonepe.amount_paise, 25_000);
        assert_eq!(phonepe.merchant, "Swiggy");
        assert_eq!(phonepe.bank_name.as_deref(), Some("PhonePe"));
        assert_eq!(phonepe.payment_method.as_deref(), Some("UPI"));

        let gpay = parse_fintech_sms(
            "GPAYIN",
            "You received Rs. 600.00 from Neha via Google Pay. Ref: 987654321012",
        )
        .expect("gpay");
        assert!(gpay.is_income);
        assert_eq!(gpay.amount_paise, 60_000);
        assert_eq!(gpay.merchant, "Neha");
        assert_eq!(gpay.bank_name.as_deref(), Some("Google Pay"));

        let amz = parse_fintech_sms(
            "AMZPAY",
            "Rs. 799.00 paid to Amazon using Amazon Pay Balance. Avl Bal: Rs. 1,201.00",
        )
        .expect("amazon pay");
        assert!(!amz.is_income);
        assert_eq!(amz.amount_paise, 79_900);
        assert_eq!(amz.merchant, "Amazon");
        assert_eq!(amz.balance_paise, Some(120_100));
        assert_eq!(amz.bank_name.as_deref(), Some("Amazon Pay"));

        let bhim = parse_fintech_sms(
            "BHIMUP",
            "Rs. 500.00 debited via BHIM UPI to Ramesh Store. Ref No: 123456789012",
        )
        .expect("bhim");
        assert!(!bhim.is_income);
        assert_eq!(bhim.amount_paise, 50_000);
        assert_eq!(bhim.merchant, "Ramesh Store");
        assert_eq!(bhim.bank_name.as_deref(), Some("BHIM"));

        let mobikwik = parse_fintech_sms(
            "MOBIKW",
            "Rs. 150.00 spent using MobiKwik ZIP at Swiggy. Avl Limit: Rs. 4,850.00",
        )
        .expect("mobikwik zip");
        assert!(!mobikwik.is_income);
        assert_eq!(mobikwik.amount_paise, 15_000);
        assert_eq!(mobikwik.merchant, "Swiggy");
        assert_eq!(mobikwik.balance_paise, Some(485_000));
        assert_eq!(mobikwik.payment_method.as_deref(), Some("CREDIT_LINE"));

        let freecharge = parse_fintech_sms(
            "FREECH",
            "Rs. 199.00 paid to BookMyShow via Freecharge Wallet. Bal: Rs. 301.00",
        )
        .expect("freecharge");
        assert_eq!(freecharge.amount_paise, 19_900);
        assert_eq!(freecharge.merchant, "BookMyShow");
        assert_eq!(freecharge.bank_name.as_deref(), Some("Freecharge"));

        let cashfree = parse_fintech_sms(
            "CSHFRE",
            "Your payment of Rs. 999.00 to Udemy via Cashfree Payments is successful. Ref: 123456789012",
        )
        .expect("cashfree");
        assert_eq!(cashfree.amount_paise, 99_900);
        assert_eq!(cashfree.merchant, "Udemy");
        assert_eq!(cashfree.bank_name.as_deref(), Some("Cashfree"));

        let juspay = parse_fintech_sms(
            "JUSPAY",
            "Payment of Rs. 649.00 to Myntra via Juspay successful. Ref 123456789012",
        )
        .expect("juspay");
        assert_eq!(juspay.amount_paise, 64_900);
        assert_eq!(juspay.merchant, "Myntra");
        assert_eq!(juspay.bank_name.as_deref(), Some("Juspay"));
    }
}
