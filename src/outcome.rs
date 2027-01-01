//! Structured parse outcome (K2-2, memo §1): every capture gets a closed
//! `kind` + confidence tier + closed reason codes, instead of the legacy
//! binary `Option<ParsedTransaction>`. The legacy parse stays the booking
//! authority: `payment` here is exactly what `engine::parse` returns, so
//! `parse_capture` parity is structural (see ffi wrapper test).

use crate::engine::ParsedTransaction;
use crate::non_transaction::{
    has_secret_context, is_bill_notice_only, is_non_transaction, is_prospective_refund,
    is_upcoming_notice, strip_strong_promo_sentences,
};
use crate::parser::{extract_card_bill, has_card_context, has_explicit_currency_amount};

/// Structured outcome of one capture. `kind` is a closed set:
/// `debit` | `credit` | `card_bill` | `upcoming` | `financial_unparsed` |
/// `non_financial`. `payment` is `Some` only for `debit`/`credit`;
/// `card_bill` fields are populated by the §2 anchored extraction
/// (`parser::extract_card_bill`) on the `card_bill` branch only;
/// `evidence_snippet` is `Some` only when `payment` is `Some` (§1c).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ParseOutcome {
    pub kind: String,
    pub payment: Option<ParsedTransaction>,
    pub card_bill: Option<CardBillExtract>,
    /// Rule-certainty tier in 0..=1, NOT a probability. Booked formula:
    /// 1.0 −0.15 `contextual_amount` −0.20 `fallback_merchant`
    /// −0.25 `uncorroborated` (the parser's `needs_review` trio; each term
    /// emits its code). Non-booked tiers: `card_bill`/`upcoming` 0.85
    /// (marker matched, nothing booked), `financial_unparsed` 0.5,
    /// `non_financial` 1.0 (a reject rule fired). Compat (booked only):
    /// `needsReview == confidence < 0.85 || review_reasons≠∅` — exact,
    /// because booked `review_reasons` are precisely the trio driving
    /// `needs_review`. Informational codes in `info_reasons` carry no
    /// deduction and never feed the compat formula.
    pub confidence: f64,
    /// Closed review codes. Booked: only the trio above. Non-booked: the
    /// classification code (`bill_notice`, `prospective_refund`,
    /// `upcoming_notice`, `unparsed_financial`, `non_transaction`,
    /// `non_financial`, `oversize`, `promotional_sender`).
    pub review_reasons: Vec<String>,
    /// Informational codes with no confidence deduction and no review
    /// flag: `bounce_charge_only`, `secret_context`, `direction_ambiguous`,
    /// `reversal`, `merchant_truncated_suspect`, `balance_fragment_suspect`
    /// (staged signals, v1.0.7: measured before any review gate).
    pub info_reasons: Vec<String>,
    pub evidence_snippet: Option<String>,
}

/// Card-bill figures (§2): label-anchored total/minimum due, due date as
/// UTC-midnight epoch ms, card/account mask digits, and bank name when
/// anchored in the text (or a known bank token in the sender id). Every
/// field stays `None` when its anchor is absent or invalid.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CardBillExtract {
    pub total_due_paise: Option<i64>,
    pub min_due_paise: Option<i64>,
    pub due_ms: Option<i64>,
    pub account_mask: Option<String>,
    pub bank_name: Option<String>,
}

/// Input channel for v0.4 capture parsing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CaptureChannel {
    Sms,
    Notification {
        package: String,
        title: String,
        big_text: String,
    },
    SharedText,
    Email {
        from: String,
        subject: String,
    },
    Manual,
}

/// Controls what `parse_capture_outcome_v2` returns in `evidence_snippet`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EvidencePolicy {
    Off,
    RedactedOnly,
    Full,
}

/// Structured input for `parse_capture_outcome_v2`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CaptureInputV2 {
    pub body: String,
    pub sender: String,
    pub timestamp_ms: i64,
    pub channel: CaptureChannel,
    pub evidence_policy: EvidencePolicy,
}

/// Hard cap for the evidence snippet, in Unicode scalars (§1c).
pub const MAX_SNIPPET_CHARS: usize = 120;

fn bare(kind: &str, confidence: f64, reasons: Vec<&str>) -> ParseOutcome {
    bare_with_info(kind, confidence, reasons, vec![])
}

fn bare_with_info(
    kind: &str,
    confidence: f64,
    reasons: Vec<&str>,
    info: Vec<&str>,
) -> ParseOutcome {
    ParseOutcome {
        kind: kind.to_string(),
        payment: None,
        card_bill: None,
        confidence,
        review_reasons: reasons.into_iter().map(str::to_string).collect(),
        info_reasons: info.into_iter().map(str::to_string).collect(),
        evidence_snippet: None,
    }
}

/// Builds the §1c evidence snippet for a booked capture: single-line
/// (whitespace runs collapsed to one space, controls stripped, trimmed),
/// at most 120 Unicode scalars, no ellipsis. Any secret context drops it
/// to `None` — never a partial scrub. The flag reports whether secret
/// context was found in either the original or normalized text.
fn strip_zero_width(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}'))
        .collect()
}

fn redact_snippet(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut digit_run = 0usize;
    for c in s.chars() {
        if c.is_ascii_digit() {
            digit_run += 1;
            out.push('*');
        } else {
            let _ = digit_run;
            digit_run = 0;
            out.push(c);
        }
    }
    out
}

fn evidence_snippet(text: &str) -> (Option<String>, bool) {
    let zw_clean = strip_zero_width(text);
    if has_secret_context(text) || has_secret_context(&zw_clean) {
        return (None, true);
    }
    let collapsed: String = zw_clean
        .chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if has_secret_context(&collapsed) {
        return (None, true);
    }
    let snippet =
        (!collapsed.is_empty()).then(|| collapsed.chars().take(MAX_SNIPPET_CHARS).collect());
    (snippet, false)
}

/// Channel-aware v0.4 outcome parser with `EvidencePolicy` support.
/// For `Notification`, merges `title + body + big_text` (handles title-only
/// alerts such as GPay `"₹150 paid to Chai"` / `"Tap to view."`).
pub fn parse_outcome_v2(input: &CaptureInputV2) -> ParseOutcome {
    let (effective_body, effective_sender) = match &input.channel {
        CaptureChannel::Notification {
            package,
            title,
            big_text,
        } => {
            let mut parts: Vec<&str> = Vec::new();
            if !title.trim().is_empty() {
                parts.push(title.trim());
            }
            if !input.body.trim().is_empty() {
                parts.push(input.body.trim());
            }
            if !big_text.trim().is_empty() && big_text.trim() != input.body.trim() {
                parts.push(big_text.trim());
            }
            let sender = if input.sender.trim().is_empty() {
                package.as_str()
            } else {
                input.sender.as_str()
            };
            (parts.join(" "), sender.to_string())
        }
        CaptureChannel::Email { from, subject } => {
            let mut parts: Vec<&str> = Vec::new();
            if !subject.trim().is_empty() {
                parts.push(subject.trim());
            }
            if !input.body.trim().is_empty() {
                parts.push(input.body.trim());
            }
            let sender = if input.sender.trim().is_empty() {
                from.as_str()
            } else {
                input.sender.as_str()
            };
            (parts.join(" "), sender.to_string())
        }
        _ => (input.body.clone(), input.sender.clone()),
    };

    let mut out = parse_outcome(&effective_body, &effective_sender, input.timestamp_ms);
    match input.evidence_policy {
        EvidencePolicy::Off => out.evidence_snippet = None,
        EvidencePolicy::RedactedOnly => {
            out.evidence_snippet = out.evidence_snippet.map(|s| redact_snippet(&s));
        }
        EvidencePolicy::Full => {}
    }
    out
}

/// Classifies one capture. Order is load-bearing (memo §1b): oversize /
/// promo-sender short-circuit; a successful parse books debit/credit
/// (parse-first preserves spend-with-bill-header); only then are rejects
/// classified bill → upcoming (incl. prospective refund) → financial →
/// non-financial.
pub fn parse_outcome(sms_body: &str, sender: &str, timestamp_ms: i64) -> ParseOutcome {
    if sms_body.len() > crate::engine::MAX_BODY_BYTES
        || sender.len() > crate::engine::MAX_BODY_BYTES
    {
        return bare("non_financial", 1.0, vec!["oversize"]);
    }
    if crate::dlt::is_promotional_sender(sender) {
        return bare("non_financial", 1.0, vec!["promotional_sender"]);
    }

    if let Some((payment, signals)) = crate::engine::parse_detailed(sms_body, sender, timestamp_ms)
    {
        let p = &payment.payment;
        let uncorroborated =
            p.merchant == "Unknown" && p.account_mask.is_none() && p.balance_paise.is_none();
        let mut confidence = 1.0f64;
        let mut reasons: Vec<String> = Vec::new();
        let mut info_reasons: Vec<String> = Vec::new();
        if signals.contextual_amount {
            confidence -= 0.15;
            reasons.push("contextual_amount".to_string());
        }
        if signals.fallback_merchant {
            confidence -= 0.20;
            reasons.push("fallback_merchant".to_string());
        }
        if uncorroborated {
            confidence -= 0.25;
            reasons.push("uncorroborated".to_string());
        }
        if signals.emi_bounce_charge {
            info_reasons.push("bounce_charge_only".to_string());
        }
        if signals.direction_ambiguous {
            info_reasons.push("direction_ambiguous".to_string());
        }
        if signals.reversal_wording {
            info_reasons.push("reversal".to_string());
        }
        if signals.merchant_truncated_suspect {
            info_reasons.push("merchant_truncated_suspect".to_string());
        }
        // BOB fragment shape (C4): a tiny balance (< Rs 10) booked beside
        // a tiny amount (<= Rs 1) is suspected balance-fragment capture.
        // A genuine Rs 1 credit with a real balance never trips this.
        if let Some(balance) = p.balance_paise
            && balance < 1000
            && p.amount_paise <= 100
        {
            info_reasons.push("balance_fragment_suspect".to_string());
        }
        let (snippet, secret_context) = evidence_snippet(sms_body);
        if secret_context {
            info_reasons.push("secret_context".to_string());
        }
        return ParseOutcome {
            kind: if p.is_income { "credit" } else { "debit" }.to_string(),
            payment: Some(payment),
            card_bill: None,
            confidence,
            review_reasons: reasons,
            info_reasons,
            evidence_snippet: snippet,
        };
    }

    let lc = sms_body.to_lowercase();
    let bill_notice = is_bill_notice_only(&lc);
    // Sentence-scoped strong-promo gate before bill extraction (D1, like
    // the earn-cashback clause veto): strong-promo sentences (offer/
    // apply-now/pre-approved/limit-increased/claim/congratulations) are
    // stripped, so figures inside them never anchor a bill, while genuine
    // anchored bill sentences in the same SMS still extract as `card_bill`
    // (parse-first above already booked any genuine spend). A pure-promo
    // SMS — no genuine bill sentence remains — stays `non_financial`.
    let (cleaned, had_promo_sentence) = strip_strong_promo_sentences(sms_body);
    let clean_bill_notice = is_bill_notice_only(&cleaned.to_lowercase());
    if clean_bill_notice && has_card_context(&cleaned) {
        // §2: parse-first above already booked any spend-with-bill-header
        // (MED-2), so only genuine card-bill notices reach extraction here.
        let mut out = bare("card_bill", 0.85, vec!["bill_notice"]);
        out.card_bill = Some(extract_card_bill(&cleaned, sender));
        return out;
    }
    if bill_notice && had_promo_sentence && !clean_bill_notice {
        return bare("non_financial", 1.0, vec!["non_transaction"]);
    }
    if is_prospective_refund(&lc) {
        return bare("upcoming", 0.85, vec!["prospective_refund"]);
    }
    if is_upcoming_notice(&lc) {
        return bare("upcoming", 0.85, vec!["upcoming_notice"]);
    }
    if has_secret_context(sms_body) {
        return bare_with_info("non_financial", 1.0, vec![], vec!["secret_context"]);
    }
    // Bill notice without card context (electricity/loan/gas/...): a
    // financial amount we deliberately do not extract as a card bill.
    if bill_notice && has_explicit_currency_amount(sms_body) {
        return bare("financial_unparsed", 0.5, vec!["unparsed_financial"]);
    }
    if is_non_transaction(sms_body) {
        return bare("non_financial", 1.0, vec!["non_transaction"]);
    }
    if has_explicit_currency_amount(sms_body) {
        return bare("financial_unparsed", 0.5, vec!["unparsed_financial"]);
    }
    bare("non_financial", 1.0, vec!["non_financial"])
}

/// Batch drain for structured outcomes (v1.0.7 C7): one call, order kept,
/// kinds (incl. `card_bill`) preserved per item — unlike the legacy
/// `engine::parse_batch`, whose `Option<ParsedTransaction>` cannot express
/// them. Caps mirror `engine::parse_batch`: items past
/// `MAX_BATCH_ITEMS` come back as `non_financial`/`oversize` (length
/// preserved, documented) without being parsed.
pub fn parse_outcomes_batch(items: &[(&str, &str, i64)]) -> Vec<ParseOutcome> {
    items
        .iter()
        .take(crate::engine::MAX_BATCH_ITEMS)
        .map(|(body, sender, ts)| parse_outcome(body, sender, *ts))
        .chain(
            items
                .iter()
                .skip(crate::engine::MAX_BATCH_ITEMS)
                .map(|_| bare("non_financial", 1.0, vec!["oversize"])),
        )
        .collect()
}
