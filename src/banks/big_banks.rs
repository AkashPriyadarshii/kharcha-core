//! Standalone parser dispatch for major Indian commercial and PSU bank SMS alerts.
//!
//! Pure, deterministic, zero-panic regex + rule dispatch keyed by canonical
//! TRAI DLT sender code (`SBIUPI`, `HDFCBK`, `ICICIB`, `AXISBK`, `KOTAKB`,
//! `BOBSMS`, `PNBSMS`, etc.).

use std::sync::LazyLock;

use regex::Regex;

use crate::money::parse_amount_paise;
use crate::non_transaction::{ASCII_CI, is_non_transaction};
use crate::parser::{MAX_INPUT_BYTES, ParsedPayment};

macro_rules! static_re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(&format!("{ASCII_CI}{})", $pat)).expect("static regex"));
    };
}

static_re!(
    AMOUNT_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    CONTEXT_AMOUNT_RE,
    r"\b(?:debited|credited|spent|paid|withdrawn|deposited|sent|received)(?:[ \t]+(?:by|for|with|of))?[ \t]+(?:(?:₹|Rs\.?|INR\.?)[ \t]*)?([0-9,]+(?:\.[0-9]{1,2})?)\b"
);
static_re!(
    BALANCE_CLAUSE_RE,
    r"(?:avl\.?[ \t]*bal(?:ance)?|avail(?:able)?[ \t]*bal(?:ance)?|total[ \t]*avail\.?[ \t]*bal(?:ance)?|clear[ \t]*bal(?:ance)?|closing[ \t]*bal(?:ance)?|avl\.?[ \t]*lmt|avail(?:able)?[ \t]*(?:credit[ \t]*)?limit|\bbal(?:ance)?)[ \t]*(?:is|was|as[ \t]+on[ \t]+[^:.\r\n]+)?[ \t:=-]*(?:₹|Rs\.?|INR\.?)?[ \t]*[0-9,]+(?:\.[0-9]{1,2})?"
);
static_re!(
    BALANCE_EXTRACT_RE,
    r"(?:avl\.?[ \t]*bal(?:ance)?|avail(?:able)?[ \t]*bal(?:ance)?|total[ \t]*avail\.?[ \t]*bal(?:ance)?|clear[ \t]*bal(?:ance)?|closing[ \t]*bal(?:ance)?|\bbal(?:ance)?)[ \t]*(?:is|was|as[ \t]+on[ \t]+[^:.\r\n]+)?[ \t:=-]*(?:₹|Rs\.?|INR\.?)?[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    ACCOUNT_MASK_RE,
    r"(?:a/?c|acct|account|ac)[ \t]*(?:no\.?|number)?[ \t]*(?:ending[ \t]*(?:in|with))?[ \t]*(?:[xX*•●.\-]+)?([0-9]{3,18})\b"
);
static_re!(
    CARD_MASK_RE,
    r"(?:credit[ \t]+card|debit[ \t]+card|card)[ \t]*(?:no\.?|number)?[ \t]*(?:ending[ \t]*(?:in|with))?[ \t]*(?:[xX*•●\-]+)?([0-9]{3,18})\b"
);
static_re!(
    UPI_REF_RE,
    r"(?:upi[ \t]*ref(?:erence)?(?:[ \t]*no\.?)?|utr(?:[ \t]*no\.?)?|rrn|ref(?:erence)?[ \t]*(?:no\.?|id)?|txn[ \t]*id)[ \t]*[:#\-]?[ \t]*([A-Za-z0-9]{8,32})\b"
);
static_re!(
    UPI_COLON_OR_SLASH_REF_RE,
    r"\bUPI[:/](?:(?:DR|CR|P2A|P2M|P2P|REV)/)?([0-9]{8,24})(?:[/. \t]|$)"
);

// --- Bank-specific structured templates ------------------------------------

static_re!(
    BOB_DR_CR_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+Dr\.?[ \t]+from[ \t]+(?:A/?c|Acct|Account)[ \t]*(?:no\.?[ \t]*)?(?:[xX*•●.\-]+)?([0-9]{3,18})[ \t]+and[ \t]+Cr\.?[ \t]+to[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]+(?:Ref|UTR|UPI|Avl|Avail|Bal)|[ \t]*\.?$)"
);
static_re!(
    BOB_CR_FROM_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+Cr\.?[ \t]+to[ \t]+(?:A/?c|Acct|Account)[ \t]*(?:no\.?[ \t]*)?(?:[xX*•●.\-]+)?([0-9]{3,18})[ \t]+from[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]+(?:Ref|UTR|UPI|Avl|Avail|Bal)|[ \t]*\.?$)"
);
static_re!(
    SENT_FROM_TO_RE,
    r"(?:Amt[ \t]+)?Sent[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+From[ \t]+[^.\r\n]*?(?:A/?C|Acct|Account)[ \t]*(?:[xX*•●.\-]+)?([0-9]{3,18})[ \t]+To[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]+(?:On|Via|Ref|UPI|UTR)\b|[ \t]*[.,]|$)"
);
static_re!(
    RECEIVED_IN_FROM_RE,
    r"Received[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+in[ \t]+[^.\r\n]*?(?:A/?C|Acct|Account)[ \t]*(?:[xX*•●.\-]+)?([0-9]{3,18})[ \t]+from[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]+(?:On|Via|Ref|UPI|UTR)\b|[ \t]*[.,]|$)"
);
static_re!(
    ICICI_DEBIT_CREDITED_RE,
    r"(?:Acct|A/?c|Account)[ \t]*(?:[xX*•●.\-]+)?([0-9]{3,18})[ \t]+debited[ \t]+for[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[^;\r\n]*;[ \t]*([+A-Za-z0-9_.\-@ &]{1,60}?)[ \t]+credited\b"
);
static_re!(
    CARD_SPENT_FRONT_RE,
    r"Spent[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+On[ \t]+[^.\r\n]*?Card[ \t]*(?:no\.?[ \t]*)?(?:[xX*•●\-]+)?([0-9]{3,18})[ \t]+At[ \t]+([A-Za-z0-9_.\-& ]{1,60}?)(?:[ \t]+(?:On|Avl|Avail|Bal|Limit)\b|[ \t]*[.,]|$)"
);
static_re!(
    CARD_AMT_SPENT_RE,
    r"(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+spent[ \t]+on[ \t]+[^.\r\n]*?Card[ \t]*(?:no\.?[ \t]*)?(?:[xX*•●\-]+)?([0-9]{3,18})(?:[ \t]+on[ \t]+[^ \t.,\r\n]+)?[ \t]+at[ \t]+([A-Za-z0-9_.\-& ]{1,60}?)(?:[ \t]+(?:On|Avl|Avail|Bal|Limit)\b|[ \t]*[.,]|$)"
);
static_re!(
    CARD_USED_FOR_RE,
    r"Card[ \t]*(?:no\.?[ \t]*)?(?:[xX*•●\-]+)?([0-9]{3,18})[ \t]+(?:has[ \t]+been[ \t]+)?(?:used|spent)[ \t]+for[ \t]+(?:₹|Rs\.?|INR\.?)[ \t]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t]+(?:at|on)[ \t]+([A-Za-z0-9_.\-& ]{1,60}?)(?:[ \t]+(?:On|Avl|Avail|Bal|Limit)\b|[ \t]*[.,]|$)"
);

// --- Generic merchant & verb patterns (scoped to known bank senders) -------

static_re!(
    UPI_NARRATION_MERCHANT_RE,
    r"(?:Info[:\-]?[ \t]*)?UPI/(?:(?:DR|CR|P2A|P2M|P2P|REV)/)?[0-9]+/([A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]*\.$|[ \t]+(?:Avl|Avail|Bal|Ref|UPI|Call)\b|/|$)"
);
static_re!(
    TRF_OR_VPA_MERCHANT_RE,
    r"\b(?:trf[ \t]+to|transferred[ \t]+to|to[ \t]+VPA|to|at)[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]*\.$|[ \t]+(?:On|Via|Using|Ref|Refno|UTR|UPI|Avl|Avail|Bal|If|Call)\b|[ \t]*[,;]|$)"
);
static_re!(
    FROM_MERCHANT_RE,
    r"\b(?:transfer[ \t]+from|from)[ \t]+([+A-Za-z0-9_.\-@ &]{1,60}?)(?:[ \t]*\.[ \t]+|[ \t]*\.$|[ \t]+(?:On|Via|Using|Ref|Refno|UTR|UPI|Avl|Avail|Bal|To|In|Into)\b|[ \t]*[,;]|$)"
);
static_re!(
    SPEND_VERB_RE,
    r"\b(?:debited|withdrawn|spent|paid|deducted|charged|dr\.?)\b"
);
static_re!(
    RECEIVE_VERB_RE,
    r"\b(?:credited|deposited|received|refund(?:ed)?|reversed|reversal|cashback|cr\.?)\b"
);
static_re!(
    FAILED_OR_FUTURE_RE,
    r"\b(?:failed|declined|unsuccessful|not[ \t]+debited|could[ \t]+not[ \t]+be[ \t]+debited|will[ \t]+be[ \t]+debited|is[ \t]+due|payment[ \t]+due|request[ \t]+for)\b"
);
static_re!(
    ATM_RE,
    r"\b(?:atm[ \t]*(?:wdl|withdrawal|cash|txn)?|cash[ \t]*withdrawal|cash[ \t]*dispensed|nfs)\b"
);
static_re!(
    TRAILING_NOISE_RE,
    r"[ \t]+(?:on|via|using|thru|through|ref|refno|utr|upi|bank|a/?c|account|is|was|successful|successfully)$"
);

/// Maps a canonical (or DLT-wrapped) bank sender ID to its display name.
/// Returns `None` if `canonical_sender` is not one of the supported major Indian banks.
pub fn big_bank_name(canonical_sender: &str) -> Option<&'static str> {
    let trimmed = canonical_sender.trim();
    if trimmed.is_empty() {
        return None;
    }
    let core = extract_sender_core(trimmed);
    let upper = core.to_ascii_uppercase();
    match upper.as_str() {
        "SBIUPI" | "SBIINB" | "CBSSBI" | "ATMSBI" | "SBYONO" | "SBI" | "SBIBNK" | "SBICRD" => {
            Some("SBI")
        }
        "HDFCBK" | "HDFCBANK" | "HDFCB" => Some("HDFC"),
        "ICICIB" | "ICICI" => Some("ICICI"),
        "AXISBK" | "AXISB" => Some("Axis"),
        "KOTAKB" | "KOTAK" => Some("Kotak"),
        "BOBSMS" | "BOBTXN" | "BARODA" | "BOB" => Some("BOB"),
        "PNBSMS" | "PUNBN" | "PNBBNK" | "PNB" => Some("PNB"),
        "CANBNK" | "CANARA" => Some("Canara"),
        "UNIONB" | "UBOI" | "UNIONBANK" => Some("Union Bank"),
        "IDFCFB" | "IDFCBK" | "IDFC" => Some("IDFC"),
        "INDUSB" | "INDUSIND" => Some("IndusInd"),
        "FEDBNK" | "FEDSMS" | "FEDSCP" | "FEDERL" | "FEDERAL" => Some("Federal Bank"),
        "YESBNK" | "YESBANK" => Some("Yes Bank"),
        "INDBNK" | "INDIANBANK" | "INDIANBK" => Some("Indian Bank"),
        "BOIBNK" | "BOIIND" | "BOI" | "BANKOFINDIA" => Some("Bank of India"),
        "CBOI" | "CENTBK" | "CENTRALBANK" => Some("Central Bank"),
        "IOBCHN" | "IOB" => Some("IOB"),
        "UCOBNK" | "UCOBANK" | "UCO" => Some("UCO"),
        "IDBIBK" | "IDBI" => Some("IDBI"),
        "BANDHAN" | "BDNBNK" | "BANDHN" => Some("Bandhan"),
        "AUBANK" | "AUSFB" => Some("AU Small Finance"),
        _ => None,
    }
}

/// Parses an SMS alert from a known major Indian bank into a [`ParsedPayment`].
/// Returns `None` if the sender is unrecognized, the message is non-transactional,
/// or no valid transaction amount/direction can be extracted.
pub fn parse_big_bank_sms(canonical_sender: &str, body: &str) -> Option<ParsedPayment> {
    let bank = big_bank_name(canonical_sender)?;
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_INPUT_BYTES {
        return None;
    }
    if is_non_transaction(trimmed) {
        return None;
    }

    let balance_paise = extract_balance_paise(trimmed);
    let upi_ref = extract_upi_ref(trimmed);

    // 1. Bank-specific structured formats first (disambiguate multi-verb texts).
    if let Some(payment) = try_structured_bank_sms(bank, trimmed, balance_paise, upi_ref.clone()) {
        return Some(payment);
    }

    // 2. Reject failed/declined/future alerts if no completed verb pattern matched above.
    if FAILED_OR_FUTURE_RE.is_match(trimmed) {
        return None;
    }

    // 3. Strip balance/limit clauses before extracting transaction amount and direction.
    let body_no_bal = BALANCE_CLAUSE_RE.replace_all(trimmed, " ");
    let amount_paise = extract_tx_amount_paise(&body_no_bal)?;

    let spend_pos = SPEND_VERB_RE.find(&body_no_bal).map(|m| m.start());
    let receive_pos = RECEIVE_VERB_RE.find(&body_no_bal).map(|m| m.start());
    let is_income = match (spend_pos, receive_pos) {
        (Some(s), Some(r)) => r < s,
        (Some(_), None) => false,
        (None, Some(_)) => true,
        (None, None) => return None,
    };

    let account_mask = extract_mask(&body_no_bal);
    let raw_merchant = extract_generic_merchant(&body_no_bal, is_income);
    let mut merchant = raw_merchant
        .as_deref()
        .map(clean_merchant)
        .unwrap_or_else(|| "Unknown".to_string());

    if !is_income
        && ATM_RE.is_match(&body_no_bal)
        && (merchant == "Unknown" || merchant.to_ascii_lowercase().contains("atm"))
    {
        merchant = "ATM Cash Withdrawal".to_string();
    }

    let payment_method = classify_payment_method(trimmed, is_income, upi_ref.is_some());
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

fn try_structured_bank_sms(
    bank: &'static str,
    body: &str,
    balance_paise: Option<i64>,
    upi_ref: Option<String>,
) -> Option<ParsedPayment> {
    // BOB: "Rs.500.00 Dr. from A/C XXXXXX1234 and Cr. to swiggy@ybl"
    if let Some(caps) = BOB_DR_CR_RE.captures(body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let account_mask = Some(truncate_mask(caps.get(2)?.as_str()));
        let merchant = clean_merchant(caps.get(3)?.as_str());
        let payment_method = classify_payment_method(body, false, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: false,
            upi_ref,
            balance_paise,
            account_mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // BOB: "Rs.1200.00 Cr. to A/C XXXXXX1234 from rahul@oksbi"
    if let Some(caps) = BOB_CR_FROM_RE.captures(body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let account_mask = Some(truncate_mask(caps.get(2)?.as_str()));
        let merchant = clean_merchant(caps.get(3)?.as_str());
        let payment_method = classify_payment_method(body, true, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: true,
            upi_ref,
            balance_paise,
            account_mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // HDFC / Kotak: "Sent Rs.450.00 From HDFC Bank A/C *1234 To SWIGGY On 12/01/25 Ref ..."
    if let Some(caps) = SENT_FROM_TO_RE.captures(body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let account_mask = Some(truncate_mask(caps.get(2)?.as_str()));
        let merchant = clean_merchant(caps.get(3)?.as_str());
        let payment_method = classify_payment_method(body, false, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: false,
            upi_ref,
            balance_paise,
            account_mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // Kotak / others: "Received Rs.1000.00 in your Kotak Bank AC X1234 from rahul@okhdfcbank ..."
    if let Some(caps) = RECEIVED_IN_FROM_RE.captures(body) {
        let amount_paise = parse_positive_amount(caps.get(1)?.as_str())?;
        let account_mask = Some(truncate_mask(caps.get(2)?.as_str()));
        let merchant = clean_merchant(caps.get(3)?.as_str());
        let payment_method = classify_payment_method(body, true, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: true,
            upi_ref,
            balance_paise,
            account_mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // ICICI: "ICICI Bank Acct XX123 debited for Rs 350.00 on 12-Jan-25; ZOMATO credited."
    if let Some(caps) = ICICI_DEBIT_CREDITED_RE.captures(body) {
        let account_mask = Some(truncate_mask(caps.get(1)?.as_str()));
        let amount_paise = parse_positive_amount(caps.get(2)?.as_str())?;
        let merchant = clean_merchant(caps.get(3)?.as_str());
        let payment_method = classify_payment_method(body, false, upi_ref.is_some());
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: false,
            upi_ref,
            balance_paise,
            account_mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    // Card spend variants (HDFC, ICICI, Axis, Kotak, IDFC, etc.)
    if let Some((amount_str, mask_str, merch_str)) = CARD_SPENT_FRONT_RE
        .captures(body)
        .or_else(|| CARD_AMT_SPENT_RE.captures(body))
        .and_then(|c| Some((c.get(1)?.as_str(), c.get(2)?.as_str(), c.get(3)?.as_str())))
        .or_else(|| {
            CARD_USED_FOR_RE
                .captures(body)
                .and_then(|c| Some((c.get(2)?.as_str(), c.get(1)?.as_str(), c.get(3)?.as_str())))
        })
    {
        let amount_paise = parse_positive_amount(amount_str)?;
        let account_mask = Some(truncate_mask(mask_str));
        let merchant = clean_merchant(merch_str);
        let lower = body.to_ascii_lowercase();
        let payment_method = if lower.contains("credit card") {
            Some("CREDIT_CARD".to_string())
        } else if lower.contains("debit card") {
            Some("DEBIT_CARD".to_string())
        } else {
            Some("CARD".to_string())
        };
        return Some(ParsedPayment {
            amount_paise,
            merchant,
            is_income: false,
            upi_ref,
            balance_paise,
            account_mask,
            bank_name: Some(bank.to_string()),
            needs_review: false,
            payment_method,
            note: None,
        });
    }

    None
}

fn extract_sender_core(s: &str) -> &str {
    let mut parts = s.split('-').filter(|p| !p.is_empty());
    let first = parts.next().unwrap_or(s);
    let second = parts.next();
    let third = parts.next();
    match (second, third) {
        (None, _) => first,
        (Some(b), Some(_)) => b,
        (Some(b), None) => {
            if first.len() == 2 && b.len() >= 3 {
                b
            } else {
                first
            }
        }
    }
}

fn parse_positive_amount(raw: &str) -> Option<i64> {
    let cleaned = raw.replace(',', "");
    let paise = parse_amount_paise(Some(&cleaned))?;
    (paise > 0).then_some(paise)
}

fn extract_tx_amount_paise(text: &str) -> Option<i64> {
    AMOUNT_RE
        .captures(text)
        .or_else(|| CONTEXT_AMOUNT_RE.captures(text))
        .and_then(|c| c.get(1))
        .and_then(|m| parse_positive_amount(m.as_str()))
}

fn extract_balance_paise(text: &str) -> Option<i64> {
    BALANCE_EXTRACT_RE
        .captures(text)
        .and_then(|c| c.get(1))
        .and_then(|m| parse_amount_paise(Some(&m.as_str().replace(',', ""))))
}

fn extract_mask(text: &str) -> Option<String> {
    ACCOUNT_MASK_RE
        .captures(text)
        .or_else(|| CARD_MASK_RE.captures(text))
        .and_then(|c| c.get(1))
        .map(|m| truncate_mask(m.as_str()))
}

fn truncate_mask(digits: &str) -> String {
    let count = digits.chars().count();
    if count > 4 {
        digits.chars().skip(count - 4).collect()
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
    UPI_COLON_OR_SLASH_REF_RE
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

fn extract_generic_merchant(text: &str, is_income: bool) -> Option<String> {
    if let Some(caps) = UPI_NARRATION_MERCHANT_RE.captures(text)
        && let Some(m) = caps.get(1)
    {
        return Some(m.as_str().to_string());
    }
    if is_income {
        if let Some(caps) = FROM_MERCHANT_RE.captures(text)
            && let Some(m) = caps.get(1)
        {
            return Some(m.as_str().to_string());
        }
    } else if let Some(caps) = TRF_OR_VPA_MERCHANT_RE.captures(text)
        && let Some(m) = caps.get(1)
    {
        return Some(m.as_str().to_string());
    }
    None
}

fn classify_payment_method(text: &str, is_income: bool, has_upi_ref: bool) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if !is_income
        && lower.contains("credit card")
        && (lower.contains("spent") || lower.contains("purchase") || lower.contains("used"))
    {
        Some("CREDIT_CARD".to_string())
    } else if !is_income
        && lower.contains("debit card")
        && (lower.contains("spent") || lower.contains("purchase"))
    {
        Some("DEBIT_CARD".to_string())
    } else if lower.contains("credit card") || lower.contains("debit card") {
        Some("CARD".to_string())
    } else if lower.contains("upi") || lower.contains("vpa") || lower.contains('@') || has_upi_ref {
        Some("UPI".to_string())
    } else {
        None
    }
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
            "your" | "your a/c" | "your account" | "account" | "bank" | "upi" | "vpa" | "self"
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
    fn recognizes_major_bank_senders_and_rejects_unknown() {
        assert_eq!(big_bank_name("SBIUPI"), Some("SBI"));
        assert_eq!(big_bank_name("SBIINB"), Some("SBI"));
        assert_eq!(big_bank_name("CBSSBI"), Some("SBI"));
        assert_eq!(big_bank_name("ATMSBI"), Some("SBI"));
        assert_eq!(big_bank_name("SBYONO"), Some("SBI"));
        assert_eq!(big_bank_name("HDFCBK"), Some("HDFC"));
        assert_eq!(big_bank_name("ICICIB"), Some("ICICI"));
        assert_eq!(big_bank_name("AXISBK"), Some("Axis"));
        assert_eq!(big_bank_name("KOTAKB"), Some("Kotak"));
        assert_eq!(big_bank_name("BOBSMS"), Some("BOB"));
        assert_eq!(big_bank_name("PNBSMS"), Some("PNB"));
        assert_eq!(big_bank_name("CANBNK"), Some("Canara"));
        assert_eq!(big_bank_name("UNIONB"), Some("Union Bank"));
        assert_eq!(big_bank_name("IDFCFB"), Some("IDFC"));
        assert_eq!(big_bank_name("INDUSB"), Some("IndusInd"));
        assert_eq!(big_bank_name("FEDBNK"), Some("Federal Bank"));
        assert_eq!(big_bank_name("YESBNK"), Some("Yes Bank"));
        assert_eq!(big_bank_name("INDBNK"), Some("Indian Bank"));
        assert_eq!(big_bank_name("BOIBNK"), Some("Bank of India"));
        assert_eq!(big_bank_name("CBOI"), Some("Central Bank"));
        assert_eq!(big_bank_name("IOBCHN"), Some("IOB"));
        assert_eq!(big_bank_name("UCOBNK"), Some("UCO"));
        assert_eq!(big_bank_name("IDBIBK"), Some("IDBI"));
        assert_eq!(big_bank_name("BANDHAN"), Some("Bandhan"));
        assert_eq!(big_bank_name("AUBANK"), Some("AU Small Finance"));

        assert_eq!(big_bank_name("ZOMATO"), None);
        assert_eq!(big_bank_name("PAYTM"), None);
        assert_eq!(big_bank_name(""), None);
    }

    #[test]
    fn parses_sbi_upi_debit_and_credit() {
        let debit = parse_big_bank_sms(
            "SBIUPI",
            "Dear UPI user A/C X1234 debited by 500.00 on date 12Jan25 trf to SWIGGY Refno 501234567890. If not u? call 1800111109 -SBI",
        )
        .expect("sbi debit");
        assert!(!debit.is_income);
        assert_eq!(debit.amount_paise, 50_000);
        assert_eq!(debit.account_mask.as_deref(), Some("1234"));
        assert_eq!(debit.merchant, "SWIGGY");
        assert_eq!(debit.upi_ref.as_deref(), Some("501234567890"));
        assert_eq!(debit.bank_name.as_deref(), Some("SBI"));

        let credit = parse_big_bank_sms(
            "SBIINB",
            "Dear SBI User, your A/c X1234-credited by Rs.1,500.00 on 12Jan25 transfer from RAHUL SHARMA Ref No 501234567891 -SBI",
        )
        .expect("sbi credit");
        assert!(credit.is_income);
        assert_eq!(credit.amount_paise, 150_000);
        assert_eq!(credit.account_mask.as_deref(), Some("1234"));
        assert_eq!(credit.merchant, "RAHUL SHARMA");
        assert_eq!(credit.upi_ref.as_deref(), Some("501234567891"));
    }

    #[test]
    fn parses_hdfc_sent_and_card_spend() {
        let upi = parse_big_bank_sms(
            "HDFCBK",
            "Sent Rs.450.00 From HDFC Bank A/C *9012 To ZOMATO On 12/01/25 Ref 501234567892",
        )
        .expect("hdfc sent");
        assert!(!upi.is_income);
        assert_eq!(upi.amount_paise, 45_000);
        assert_eq!(upi.account_mask.as_deref(), Some("9012"));
        assert_eq!(upi.merchant, "ZOMATO");
        assert_eq!(upi.upi_ref.as_deref(), Some("501234567892"));
        assert_eq!(upi.bank_name.as_deref(), Some("HDFC"));

        let card = parse_big_bank_sms(
            "HDFCBANK",
            "Spent Rs.999.00 On HDFC Bank Credit Card 4321 At AMAZON On 2025-01-12. Avl Lmt Rs.45,000.00",
        )
        .expect("hdfc card");
        assert!(!card.is_income);
        assert_eq!(card.amount_paise, 99_900);
        assert_eq!(card.account_mask.as_deref(), Some("4321"));
        assert_eq!(card.merchant, "AMAZON");
        assert_eq!(card.balance_paise, None);
        assert_eq!(card.payment_method.as_deref(), Some("CREDIT_CARD"));
    }

    #[test]
    fn parses_icici_acct_debited_with_payee_credited_clause() {
        let p = parse_big_bank_sms(
            "ICICIB",
            "ICICI Bank Acct XX5678 debited for Rs 350.00 on 12-Jan-25; BLINKIT credited. UPI:501234567893. Call 18002662 for dispute.",
        )
        .expect("icici debit");
        assert!(!p.is_income);
        assert_eq!(p.amount_paise, 35_000);
        assert_eq!(p.account_mask.as_deref(), Some("5678"));
        assert_eq!(p.merchant, "BLINKIT");
        assert_eq!(p.upi_ref.as_deref(), Some("501234567893"));
        assert_eq!(p.bank_name.as_deref(), Some("ICICI"));
    }

    #[test]
    fn parses_axis_info_upi_debit() {
        let p = parse_big_bank_sms(
            "AXISBK",
            "INR 250.00 debited from A/c no. XX3456 on 12-01-2025. Info: UPI/P2M/501234567894/UBER. Avl Bal: INR 9,750.00 - Axis Bank",
        )
        .expect("axis debit");
        assert!(!p.is_income);
        assert_eq!(p.amount_paise, 25_000);
        assert_eq!(p.account_mask.as_deref(), Some("3456"));
        assert_eq!(p.merchant, "UBER");
        assert_eq!(p.upi_ref.as_deref(), Some("501234567894"));
        assert_eq!(p.balance_paise, Some(975_000));
        assert_eq!(p.bank_name.as_deref(), Some("Axis"));
    }

    #[test]
    fn parses_kotak_sent_upi() {
        let p = parse_big_bank_sms(
            "KOTAKB",
            "Sent Rs.320.50 from Kotak Bank AC X7890 to swiggy@icici via UPI Ref 501234567895.",
        )
        .expect("kotak sent");
        assert!(!p.is_income);
        assert_eq!(p.amount_paise, 32_050);
        assert_eq!(p.account_mask.as_deref(), Some("7890"));
        assert_eq!(p.merchant, "Swiggy");
        assert_eq!(p.upi_ref.as_deref(), Some("501234567895"));
        assert_eq!(p.bank_name.as_deref(), Some("Kotak"));
    }

    #[test]
    fn parses_bob_dr_from_and_cr_to() {
        let debit = parse_big_bank_sms(
            "BOBSMS",
            "Rs.500.00 Dr. from A/C XXXXXX1234 and Cr. to paytmqr281005@paytm. Ref:501234567896. AvlBal:Rs.10,500.00 -BOB",
        )
        .expect("bob dr/cr");
        assert!(!debit.is_income);
        assert_eq!(debit.amount_paise, 50_000);
        assert_eq!(debit.account_mask.as_deref(), Some("1234"));
        assert_eq!(debit.merchant, "Paytm Merchant");
        assert_eq!(debit.upi_ref.as_deref(), Some("501234567896"));
        assert_eq!(debit.balance_paise, Some(1_050_000));
        assert_eq!(debit.bank_name.as_deref(), Some("BOB"));

        let credit = parse_big_bank_sms(
            "BOBTXN",
            "Rs.1,200.00 Cr. to A/C XXXXXX1234 from rahul@oksbi. Ref:501234567897. AvlBal:Rs.11,700.00 -BOB",
        )
        .expect("bob credit");
        assert!(credit.is_income);
        assert_eq!(credit.amount_paise, 120_000);
        assert_eq!(credit.merchant, "Rahul");
    }

    #[test]
    fn parses_pnb_and_idfc_alerts() {
        let pnb = parse_big_bank_sms(
            "PNBSMS",
            "Your A/c XX4455 is debited with Rs.600.00 on 12-01-2025 thru UPI/501234567898 to ZOMATO. Avl Bal Rs.14,400.00 -PNB",
        )
        .expect("pnb debit");
        assert!(!pnb.is_income);
        assert_eq!(pnb.amount_paise, 60_000);
        assert_eq!(pnb.account_mask.as_deref(), Some("4455"));
        assert_eq!(pnb.upi_ref.as_deref(), Some("501234567898"));
        assert_eq!(pnb.balance_paise, Some(1_440_000));
        assert_eq!(pnb.bank_name.as_deref(), Some("PNB"));

        let idfc = parse_big_bank_sms(
            "IDFCFB",
            "Your A/C XX8899 is debited by INR 350.00 on 12/01/25. Info: UPI/501234567899/BIGBASKET. Bal: INR 12,000.00 -IDFC FIRST Bank",
        )
        .expect("idfc debit");
        assert!(!idfc.is_income);
        assert_eq!(idfc.amount_paise, 35_000);
        assert_eq!(idfc.account_mask.as_deref(), Some("8899"));
        assert_eq!(idfc.merchant, "BIGBASKET");
        assert_eq!(idfc.upi_ref.as_deref(), Some("501234567899"));
        assert_eq!(idfc.balance_paise, Some(1_200_000));
        assert_eq!(idfc.bank_name.as_deref(), Some("IDFC"));
    }

    #[test]
    fn rejects_non_matching_senders_and_non_transactions() {
        assert_eq!(
            parse_big_bank_sms(
                "ZOMATO",
                "Your order of Rs.450.00 is confirmed and debited from wallet."
            ),
            None
        );
        assert_eq!(
            parse_big_bank_sms(
                "HDFCBK",
                "123456 is your OTP for Rs.500.00 transaction at Amazon. Do not share."
            ),
            None
        );
        assert_eq!(
            parse_big_bank_sms(
                "SBIUPI",
                "Your transaction of Rs.500.00 via UPI has failed."
            ),
            None
        );
    }
}
