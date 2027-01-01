//! UPI/bank payment parsing from notification/SMS text. Rule-based, no AI.
//! Port of `lib/core/upi_parser.dart` (`parseUpiNotification`, `_cleanMerchant`,
//! `encodeInboxLine`). Covers UPI apps, bank apps, and messaging apps
//! (amount + payment keyword).
//!
//! Regex notes: every pattern is verbatim from the Dart source wrapped in
//! `(?i:...)`, with mechanical `\d`→`[0-9]` / `\s`→`[ \t\n\x0B\f\r]`
//! (see `non_transaction.rs` for why). Dart lookarounds are expressed
//! without them: trailing positive lookahead became a consuming `(?:...)` after the
//! lazy merchant capture (only capture groups are read), and leading
//! negative lookaheads became the post-match exclusion filters below.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::money::parse_amount_paise;
use crate::non_transaction::{ASCII_CI, has_completed_word, is_non_transaction, sentence_ranges};

/// Hard input cap — the parser's own guard, so DIRECT callers (not just
/// `engine::parse`) can't regex-paste megabytes. Real SMS/notifications are
/// <2 KB; anything past 16 KB is a paste-attack or a corrupt read. (Audit #4:
/// the cap previously lived only in engine.rs; `parse_upi_notification` is
/// `pub` and callable on its own.)
pub const MAX_INPUT_BYTES: usize = 16 * 1024;

/// A UPI/bank payment parsed from a notification's text.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ParsedPayment {
    /// Integer paise (Dart stores a 2dp double; same value, exact).
    pub amount_paise: i64,
    pub merchant: String,
    /// True when money came IN (received/credited). False for spending.
    pub is_income: bool,
    pub upi_ref: Option<String>,
    /// True bank balance extracted from the message, paise.
    pub balance_paise: Option<i64>,
    pub account_mask: Option<String>,
    pub bank_name: Option<String>,
    pub needs_review: bool,
    pub payment_method: Option<String>,
    pub note: Option<String>,
}

/// Internal parse provenance for `outcome::ParseOutcome` confidence/reason
/// codes. Not exported over FFI: `needs_review` on `ParsedPayment` stays the
/// binary compat signal; the trio behind it is split out here so each term
/// can emit its own closed reason code without changing the FFI record shape.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ParseSignals {
    /// Amount came from the contextual (verb-adjacent, symbol-less) fallback.
    pub contextual_amount: bool,
    /// Merchant came from the loose fallback extractor.
    pub fallback_merchant: bool,
    /// EMI-bounce path: only the separately debited bounce charge booked.
    pub emi_bounce_charge: bool,
    /// Both verb families present (receive + spend); direction was
    /// resolved by override priority, not by a single verb. Staged
    /// info-only in v1.0.7 (no confidence deduction, no `needs_review`
    /// change) so frequency can be measured before any review gate.
    pub direction_ambiguous: bool,
    /// `reversed`/`reversal` wording in a completed money-in. Staged
    /// info-only (`reversal` info_reason); no new outcome kind.
    pub reversal_wording: bool,
    /// Merchant came from bank narration at a bank-side cut length
    /// (12–16 chars, e.g. "Bihar School Exa"). Info-only in v1.0.7:
    /// genuine short merchants exist, so this never gates booking.
    pub merchant_truncated_suspect: bool,
}

macro_rules! static_re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(&format!("{ASCII_CI}{})", $pat)).expect("static pattern"));
    };
}

// ponytail: one static per pattern (compiled once, shared). A single combined
// pass if profiling ever says parse is hot — it is per-message, it won't be.
static_re!(
    AMOUNT_RE,
    r"(?:₹|Rs\.?:?|INR\.?:?)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    AMOUNT_TRAILING_RE,
    r"([0-9,]+(?:\.[0-9]{1,2})?)[ \t\n\x0B\f\r]*(?:₹|Rs\.?|INR\.?)"
);
/// Recognizes an explicitly marked amount even when no payment can be booked.
pub(crate) fn has_explicit_currency_amount(text: &str) -> bool {
    // Require a digit and keep currency abbreviations out of ordinary words.
    AMOUNT_RE.find_iter(text).any(|m| {
        m.as_str().bytes().any(|b| b.is_ascii_digit())
            && !text[..m.start()]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
    }) || AMOUNT_TRAILING_RE.find_iter(text).any(|m| {
        m.as_str().bytes().any(|b| b.is_ascii_digit())
            && (m.as_str().ends_with('.')
                || !text[m.end()..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric))
    })
}

static_re!(
    CONTEXTUAL_AMOUNT_RE,
    r"(?:debited (?:by|for)|credited (?:with|by)|spent|paid|amount of|txn of|transfer of)[ \t\n\x0B\f\r]+((?:INR\.?:?|Rs\.?:?|₹)?[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?))"
);
static_re!(
    SPEND_RE,
    r"\b(?:debited|paid|transferred|sent|spent|payment|txn|transaction|purchase|withdrawn|drawn|charged|deducted|dr\.?)\b"
);
static_re!(
    RECEIVE_RE,
    // Premortem: ATM/failed-txn reversals ("Rs 5000 reversed to your account")
    // are real money-in that Dart drops (no revers* verb). Deliberate
    // improvement — Kotlin's refund regex already treats them as income.
    r"\b(?:received|credited|added to your|added in your|added to|refund|refunded|reversed|reversal|cashback|paid you|sent you|(?:sent|paid|transferred|given|credited).{0,20}to you|deposited|credited with|money received|inward)\b"
);
static_re!(
    BANK_NARRATION_RE,
    r"UPI\/(?:(?:DR|CR|P2A|P2M|P2P|REV)\/)?([0-9]+)\/([A-Za-z0-9][A-Za-z0-9 &\-_]{0,60}?)(?:[ \t\n\x0B\f\r]*\.[ \t\n\x0B\f\r]+|[ \t\n\x0B\f\r]*\.$|[ \t\n\x0B\f\r]+(?:Avl|Available|Bal|Balance|Limit|Ref|UPI)|\/|$)"
);
static_re!(
    INCOME_CREDITED_BY_RE,
    r"credited[ \t\n\x0B\f\r]+(?:by|with)[ \t\n\x0B\f\r]+([A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:[ \t\n\x0B\f\r]+(?:to|into|in|via|using|on|for)|[ \t\n\x0B\f\r]*\.?$|\(|Ref|UPI|Bal)"
);
static_re!(
    WALLET_MERCHANT_RE,
    r"(?:to|in|into|in)[ \t\n\x0B\f\r]+(?:your[ \t\n\x0B\f\r]+)?([A-Za-z0-9][A-Za-z0-9 &.\-]{1,30}?)[ \t\n\x0B\f\r]+wallet(?:[ \t\n\x0B\f\r]*\.|$)"
);
static_re!(
    GPAY_MERCHANT_RE,
    r"·[ \t\n\x0B\f\r]*([A-Za-z0-9][A-Za-z0-9 &.\-]{1,60}?)(?:[ \t\n\x0B\f\r]*·|[ \t\n\x0B\f\r]+UPI|[ \t\n\x0B\f\r]+Ref|$)"
);
// Deliberate improvement over Dart (owner-approved, 2026-09-16 research):
// Dart blocks ALL digit-start merchants (`\d` in the lookahead + `\d+` in
// GENERIC_NAME_RE), so numeric payees (UPI Number / mobile@handle — the most
// common P2P format) land on Unknown. Here 8–10 digit names are kept;
// 1–7 digit fragments and 11+ digit account/refs stay blocked.
static_re!(
    RECIPIENT_MERCHANT_RE,
    concat!(
        r"(?:spent on .*? at|(?:paid|payment|transferred|sent)[ \t\n\x0B\f\r]+(?:(?:₹|rs\.?|inr)[ \t\n\x0B\f\r]*[0-9,.]+[ \t\n\x0B\f\r]+)?(?:to|at|on)|paid to|transferred to|sent to|payment to|sent .{0,12}to|done at|\bto\b|\bat\b)[ \t\n\x0B\f\r]+",
        r"([+A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:,|\.|$|:|[ \t\n\x0B\f\r]+(?:of[ \t\n\x0B\f\r]*(?:₹|Rs\.?|INR|[0-9])|upi|ref|utr|trans|txn|bal|balance|on[ \t\n\x0B\f\r]+[0-9]|on[ \t\n\x0B\f\r]+[A-Za-z]|at[ \t\n\x0B\f\r]+[0-9]|money|into|via|bank|a/c|ac\b|dt\b|by|from|using|credited|debited|successful|is[ \t\n\x0B\f\r]+successful|was[ \t\n\x0B\f\r]+successful))",
    )
);
static_re!(
    FALLBACK_MERCHANT_RE,
    concat!(
        r"(?:from|towards|for|debited (?:at|from))[ \t\n\x0B\f\r]+(?:(?:mr\.|mrs\.|ms\.|dr\.)[ \t\n\x0B\f\r]+)?",
        r"([A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:,|\.|$|:|[ \t\n\x0B\f\r]+(?:of[ \t\n\x0B\f\r]*(?:₹|Rs\.?|INR|[0-9])|upi|ref|utr|trans|txn|bal|balance|on[ \t\n\x0B\f\r]+[0-9]|on[ \t\n\x0B\f\r]+[A-Za-z]|at[ \t\n\x0B\f\r]+[0-9]|money|into|via|bank|a/c|by|from|using|credited|debited|successful|is[ \t\n\x0B\f\r]+successful|was[ \t\n\x0B\f\r]+successful))",
    )
);
static_re!(
    MANDATE_MERCHANT_RE,
    r"(?:mandate|autopay|standing instruction|nach|si|auto-debit|subscription)[ \t\n\x0B\f\r]+(?:for|towards|to)[ \t\n\x0B\f\r]+([A-Za-z0-9][A-Za-z0-9 &.\-@]{1,60}?)(?:,|\.|$|:|[ \t\n\x0B\f\r]+(?:of[ \t\n\x0B\f\r]*(?:₹|Rs\.?|INR|[0-9])|upi|ref|utr|trans|txn|bal|balance|on|via|using|successful|is|was))"
);
static DIRECT_PAYEE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i:(?:transferred|sent|paid)[ \t\n\x0B\f\r]+(?:(?:₹|rs\.?|inr)[ \t\n\x0B\f\r]*[0-9,.]+[ \t\n\x0B\f\r]+|[0-9,.]+[ \t\n\x0B\f\r]*(?:₹|rs\.?|inr)[ \t\n\x0B\f\r]+))",
        r"([A-Z][A-Za-z0-9 &.\-@]{1,40}?)",
        r"(?:[ \t\n\x0B\f\r]+(?i:(?:via|using|on|Ref|UPI|UTR|is|was|successful|successfully))|[ \t\n\x0B\f\r]*[.,:]|$)"
    )).unwrap()
});
static_re!(
    ATM_WITHDRAWAL_RE,
    r"\b(?:atm[ \t\n\x0B\f\r]*(?:wdl|withdrawal|cash|txn)|cash[ \t\n\x0B\f\r]*withdrawal|withdrawn[ \t\n\x0B\f\r]*(?:from|at)[ \t\n\x0B\f\r]*atm|cash[ \t\n\x0B\f\r]*dispensed|nfs[ \t\n\x0B\f\r]*(?:\/|atm)|e-atm)\b"
);
static_re!(
    UPI_REF_RE,
    r"(?:upi[ \t\n\x0B\f\r]*ref(?:erence)?(?:[ \t\n\x0B\f\r]*no)?|\bupi\b|utr(?:[ \t\n\x0B\f\r]*no)?|rrn|ref(?:erence)?[ \t\n\x0B\f\r]*(?:id|no)?|trans(?:action)?[ \t\n\x0B\f\r]*(?:id|number|no\.?)|txn[ \t\n\x0B\f\r]*id)[ \t\n\x0B\f\r]*[:#-]?[ \t\n\x0B\f\r]*([A-Za-z0-9]{8,32})"
);
static_re!(UPI_REF_BARE_RE, r"\b([0-9]{12})\b");
static_re!(EMI_WORD_RE, r"\bEMI\b");
static_re!(
    WAS_NOT_DEBITED_RE,
    // Negated-debit anchors for EMI bounce: straight/curly apostrophes
    // (couldn't/couldn’t), apostrophe-less forms (couldnt), can't/cannot,
    // was/is/were not + contractions, optional "successfully", bare
    // "not debited" (only used behind the EMI guard in `is_emi_bounce`),
    // "unable to debit", failed-debit wording, and returned-unpaid wording.
    r"\b(?:(?:(?:was|is|were)[ \t\n\x0B\f\r]+not|(?:wasn|isn|weren)['’]t|could(?:[ \t\n\x0B\f\r]+not|n['’]?t)|can(?:[ \t\n\x0B\f\r]*not|['’]t|t))[ \t\n\x0B\f\r]+(?:be[ \t\n\x0B\f\r]+)?(?:successfully[ \t\n\x0B\f\r]+)?(?:debited|credited)|unable[ \t\n\x0B\f\r]+to[ \t\n\x0B\f\r]+(?:successfully[ \t\n\x0B\f\r]+)?debit|not[ \t\n\x0B\f\r]+(?:successfully[ \t\n\x0B\f\r]+)?debited|failed[ \t\n\x0B\f\r]+to[ \t\n\x0B\f\r]+(?:successfully[ \t\n\x0B\f\r]+)?debit|debit[ \t\n\x0B\f\r]+failed|returned[ \t\n\x0B\f\r]+unpaid)\b"
);
static_re!(RETURN_CHARGE_RE, r"\breturn[ \t\n\x0B\f\r]+charge\b");
static_re!(
    EMI_CLAUSE_RE,
    // Keep punctuation in currency abbreviations and numbers inside the clause.
    r"(?:\brs\.|[0-9]+(?:[.,][0-9]+)+|[^.!?;,\r\n])+"
);
static_re!(
    CHARGE_WORD_RE,
    r"\b(?:charges?|penalt(?:y|ies)|penal|fees?)\b"
);
static_re!(DEBITED_WORD_RE, r"\b(?:debited|charged)\b");
static_re!(
    COMPLETED_DEBIT_GAP_RE,
    // Only allow wording that directly joins the amount to a completed verb.
    r"\A(?:/-)?[ \t]*(?:(?:was|were|is|are|(?:has|have|had)[ \t]+(?:(?:successfully|already|just|now)[ \t]+)?been)[ \t]+)?(?:(?:successfully|already|just|now)[ \t]+)?\z"
);
static_re!(
    INFO_MERCHANT_RE,
    r"Info[:\-][ \t\n\x0B\f\r]*(?:UPI\/(?:DR|CR|P2A|P2M|P2P|REV)\/[0-9]+\/|UPI\/[0-9]+\/)?([A-Za-z0-9][A-Za-z0-9 &.\-@]{1,60}?)(?:[ \t\n\x0B\f\r]*\.|[ \t\n\x0B\f\r]+(?:Avl|Available|Bal|Balance|Limit|Ref|UPI|Call)|$)"
);
static_re!(
    INCOME_MID_SENDER_RE,
    r"credited[ \t\n\x0B\f\r]+(?:by|with)[ \t\n\x0B\f\r]+(?:(?:₹|rs\.?|inr)[ \t\n\x0B\f\r]*[0-9,.]+[ \t\n\x0B\f\r]+)?(?:on[ \t\n\x0B\f\r]+[^ \t\n\x0B\f\r]+[ \t\n\x0B\f\r]+)?by[ \t\n\x0B\f\r]+([A-Za-z0-9][A-Za-z0-9 &.\-]{1,60}?)(?:[ \t\n\x0B\f\r]*\(|[ \t\n\x0B\f\r]+(?:Ref|UPI|Bal|Available)|$)"
);
static_re!(
    ACCOUNT_MASK_RE,
    concat!(
        r"(?:a/c|acct|account|\bac\b|card|credit card|debit card|bank)",
        r"(?:[ \t\n\x0B\f\r]*no\.?|[ \t\n\x0B\f\r]*number)?",
        r"(?:[ \t\n\x0B\f\r]*ending[ \t\n\x0B\f\r]*(?:in|with))?",
        r"[ \t\n\x0B\f\r]*(?:(?:x|X|\*|•|●|-)[ \t]*)*([0-9]{3,18})\b"
    )
);
static_re!(
    OWN_TRANSFER_LABEL_RE,
    r"\b(?:self transfer|own account transfer)\b"
);
static_re!(
    OWN_TRANSFER_FROM_RE,
    r"\bfrom\s+your\s+(?:own\s+)?(?:(?:savings|current)\s+)?$"
);
static_re!(
    OWN_TRANSFER_TO_RE,
    r"^\s+(?:and\s+credited\s+)?to\s+(?:your\s+(?:own\s+)?|own\s+)(?:(?:savings|current)\s+)?$"
);
static_re!(
    TRANSFER_ROLE_RE,
    r"\b(from|to)[ \t\n\x0B\f\r]+(?:(?:your|own|savings|current|bank)[ \t\n\x0B\f\r]+)*\z"
);
static_re!(
    CARD_MASK_RE,
    r"(?:credit card|rupay card|rupay cc|rupay|credit line|credit line on upi)[ \t\n\x0B\f\r]+(?:a/c[ \t\n\x0B\f\r]+)?(?:ending[ \t\n\x0B\f\r]+)?(?:[xX*•●\-]*)([0-9]{3,6})\b"
);
static_re!(BULLET_MASK_RE, r"[•●]{2,}[ \t\n\x0B\f\r]*([0-9]{3,6})\b");
static_re!(
    BANK_NAME_RE,
    r"\b(SBI|HDFC|ICICI|Axis|Kotak|PNB|BOB|IDFC|IndusInd|Yes Bank|Canara|Union Bank|Indian Bank|State Bank of India|Bank of Baroda|Paytm Payments Bank|Airtel Payments Bank|Jio Payments Bank|Federal Bank|South Indian Bank|Bank of India|IDBI|RBL|UCO|Indian Overseas|Karnataka Bank|Karur Vysya|AU Small Finance|Citi|HSBC|Standard Chartered|DBS)\b"
);
static_re!(
    CREDIT_LIMIT_CLAUSE_RE,
    r"\b(?:avl\.?|avail\.?|available)[ \t\n\x0B\f\r]+(?:(?:credit|cr\.?)[ \t\n\x0B\f\r]+)?(?:limit|lmt)\b(?:[ \t\n\x0B\f\r]+(?:is|was|remaining|remains?|updated[ \t\n\x0B\f\r]+to))?[ \t\n\x0B\f\r:=(-]*(?:(?:₹|Rs\.?|INR\.?)[ \t\n\x0B\f\r]*)?[0-9,]+(?:\.[0-9]{1,2})?(?:[ \t\n\x0B\f\r]*(?:₹|Rs\.?|INR\.?))?"
);
static_re!(
    BALANCE_PREFIX_RE,
    // Slice E: filler words after the keyword ("limit is …", "Balance
    // available …") still mark the following figure as limit/balance, never
    // the transaction amount. Real footers ("Avl Lmt: …") are unaffected.
    // C4 (BOB reconstructions): filler between the balance label and its
    // figure may carry an "as on <date>" clause ("Balance as on date …",
    // "closing balance as on 18-Sep-26 is …") or an opening parenthesis
    // ("Bal (INR …)"), both of which previously let the balance figure
    // win as the transaction amount. Filler words stay narrow (is/was/
    // remaining/available/as-on…) so a genuine amount after a balance
    // mention ("balance debited by Rs 500") is never swallowed.
    r"\b(?:bal|balance|avl[ \t\n\x0B\f\r]*(?:bal|balance|lmt|limit)|available[ \t\n\x0B\f\r]*(?:credit[ \t\n\x0B\f\r]*limit|bal|balance|limit)|avail[ \t\n\x0B\f\r]*lmt|clr[ \t\n\x0B\f\r]*bal|net[ \t\n\x0B\f\r]*bal|limit|credit[ \t\n\x0B\f\r]*limit|outstanding[ \t\n\x0B\f\r]+amount|total[ \t\n\x0B\f\r]+outstanding[ \t\n\x0B\f\r]+amount|outstanding|total[ \t\n\x0B\f\r]+outstanding|total[ \t\n\x0B\f\r]+due|amount[ \t\n\x0B\f\r]+due|amount[ \t\n\x0B\f\r]+payable|payable[ \t\n\x0B\f\r]+amount|minimum[ \t\n\x0B\f\r]+due|min[ \t\n\x0B\f\r]+due|total[ \t\n\x0B\f\r]+bill[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+of|bill[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+of|total[ \t\n\x0B\f\r]+bill[ \t\n\x0B\f\r]+amount|bill[ \t\n\x0B\f\r]+amount)(?:[ \t\n\x0B\f\r]+(?:is|was|remaining|available|as[ \t\n\x0B\f\r]+(?:on|of)(?:[ \t\n\x0B\f\r]+(?:date|[0-9]{1,2}-[A-Za-z]{3,9}-[0-9]{2,4}|[0-9]{1,2}/[0-9]{1,2}/[0-9]{2,4}))?))*[ \t\n\x0B\f\r:=(-]*$"
);
// --- K2-2 §2 card-bill extraction -------------------------------------------
// Anchored-only figures for bill-notice messages (outcome kind `card_bill`):
// a total/minimum figure counts only when a bill label immediately precedes
// it (forward) or immediately follows a currency amount (reversed fallback).
// Unanchored amounts — available-limit footers, cycle spends, statement
// figures — never fill a field. Missing/invalid anchors stay None.
use crate::outcome::CardBillExtract;

static_re!(
    CARD_BILL_TOTAL_FORWARD_RE,
    concat!(
        r"\b(?:total[ \t\n\x0B\f\r]+outstanding[ \t\n\x0B\f\r]+amount",
        r"|total[ \t\n\x0B\f\r]+outstanding|outstanding[ \t\n\x0B\f\r]+amount",
        r"|outstanding[ \t\n\x0B\f\r]+balance|total[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+due",
        r"|total[ \t\n\x0B\f\r]+due|amount[ \t\n\x0B\f\r]+due",
        r"|total[ \t\n\x0B\f\r]+bill[ \t\n\x0B\f\r]+amount|bill[ \t\n\x0B\f\r]+amount",
        r"|amount[ \t\n\x0B\f\r]+payable|payable[ \t\n\x0B\f\r]+amount",
        r"|payment[ \t\n\x0B\f\r]+due",
        r"|total[ \t\n\x0B\f\r]+bill)\b",
        r"(?:[ \t\n\x0B\f\r]+(?:is|was|of)[ \t\n\x0B\f\r]*|[ \t\n\x0B\f\r]*[:=\-][ \t\n\x0B\f\r]*|[ \t\n\x0B\f\r]+(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*)",
        r"(?:(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)|([0-9,]+(?:\.[0-9]{1,2})?))"
    )
);
static_re!(
    CARD_BILL_MIN_FORWARD_RE,
    concat!(
        r"\b(?:minimum[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+due",
        r"|minimum[ \t\n\x0B\f\r]+due|min[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+due",
        r"|min[ \t\n\x0B\f\r]+due|minimum[ \t\n\x0B\f\r]+payable",
        r"|min[ \t\n\x0B\f\r]+payable|minimum[ \t\n\x0B\f\r]+payment",
        r"|payment[ \t\n\x0B\f\r]+of[ \t\n\x0B\f\r]+at[ \t\n\x0B\f\r]+least",
        r"|pay[ \t\n\x0B\f\r]+at[ \t\n\x0B\f\r]+least)\b",
        r"(?:[ \t\n\x0B\f\r]+(?:is|was|of)[ \t\n\x0B\f\r]*|[ \t\n\x0B\f\r]*[:=\-][ \t\n\x0B\f\r]*|[ \t\n\x0B\f\r]+(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*)",
        r"(?:(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)|([0-9,]+(?:\.[0-9]{1,2})?))"
    )
);
static_re!(
    CARD_BILL_TOTAL_REVERSED_RE,
    concat!(
        r"(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t\n\x0B\f\r]+",
        r"((?:total[ \t\n\x0B\f\r]+outstanding[ \t\n\x0B\f\r]+amount",
        r"|total[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+due|total[ \t\n\x0B\f\r]+due",
        r"|amount[ \t\n\x0B\f\r]+due|total[ \t\n\x0B\f\r]+bill[ \t\n\x0B\f\r]+amount",
        r"|bill[ \t\n\x0B\f\r]+amount|outstanding[ \t\n\x0B\f\r]+amount))\b"
    )
);
static_re!(
    CARD_BILL_MIN_REVERSED_RE,
    concat!(
        r"(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)[ \t\n\x0B\f\r]+",
        r"((?:minimum[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+due",
        r"|minimum[ \t\n\x0B\f\r]+due|min[ \t\n\x0B\f\r]+amount[ \t\n\x0B\f\r]+due",
        r"|min[ \t\n\x0B\f\r]+due|minimum[ \t\n\x0B\f\r]+payable|min[ \t\n\x0B\f\r]+payable))\b"
    )
);
static_re!(
    CARD_BILL_OF_RE,
    concat!(
        r"\bbill[ \t\n\x0B\f\r]+of\b",
        r"(?:[ \t\n\x0B\f\r]+(?:is|was|of)[ \t\n\x0B\f\r]*|[ \t\n\x0B\f\r]*[:=\-][ \t\n\x0B\f\r]*|[ \t\n\x0B\f\r]+(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*)",
        r"(?:(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)|([0-9,]+(?:\.[0-9]{1,2})?))"
    )
);
static_re!(
    CARD_BILL_PAYMENT_DUE_DATE_RE,
    r"\bpayment[ \t\n\x0B\f\r]+due[ \t\n\x0B\f\r]+(?:[0-9]{1,2}[-/](?:[0-9]{1,2}|[A-Za-z]{3,9})[-/](?:[0-9]{4}|[0-9]{2})|[0-9]{1,2}(?:st|nd|rd|th)?[ \t\-]+[A-Za-z]{3,9}[ \t\-]+(?:[0-9]{4}|[0-9]{2}))[ \t\n\x0B\f\r]+(?:₹|Rs\.?|INR)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)\b"
);
static_re!(
    CARD_BILL_DATE_LABEL_RE,
    r"\b(?:due[ \t\n\x0B\f\r]+date|due[ \t\n\x0B\f\r]+on|due[ \t\n\x0B\f\r]+by|pay[ \t\n\x0B\f\r]+before|pay[ \t\n\x0B\f\r]+by|payment[ \t\n\x0B\f\r]+due|expected[ \t\n\x0B\f\r]+by|payable[ \t\n\x0B\f\r]+by|due)\b"
);
static_re!(
    CARD_BILL_DATE_NUM_RE,
    r"\b([0-9]{1,2})[-/]([0-9]{1,2})[-/]([0-9]{4}|[0-9]{2})\b"
);
static_re!(
    CARD_BILL_BARE_DATE_RE,
    r"\A(?:[0-9]{1,2}[-/][0-9]{1,2}[-/](?:[0-9]{4}|[0-9]{2})|[0-9]{4}[-/][0-9]{1,2}[-/][0-9]{1,2})\b"
);
static_re!(
    CARD_BILL_DATE_TEXT_RE,
    r"\b([0-9]{1,2})(?:st|nd|rd|th)?[ \t\-]+([A-Za-z]{3,9})[ \t\-]+([0-9]{4}|[0-9]{2})\b"
);
static_re!(
    CARD_BILL_DATE_TEXT_REV_RE,
    r"\b([A-Za-z]{3,9})[ \t\r\n]+([0-9]{1,2})(?:st|nd|rd|th)?,?[ \t\r\n]+([0-9]{4}|[0-9]{2})\b"
);
static_re!(
    CARD_ENDING_LABEL_RE,
    r"\b(?:credit[ \t\n\x0B\f\r]+card|card)(?:[ \t\n\x0B\f\r]+ending(?:[ \t\n\x0B\f\r]+(?:in|with))?)?[ \t\n\x0B\f\r]*(?:[xX*•●\-]+[ \t\n\x0B\f\r]*)?([0-9]{3,18})\b"
);
static_re!(
    CARD_BILL_ENDING_MASK_RE,
    r"\bending[ \t\n\x0B\f\r]*(?:(?:in|with)[ \t\n\x0B\f\r]+(?:[xX*•●\-][ \t\n\x0B\f\r]*)?|(?:[xX*•●\-]+[ \t\n\x0B\f\r]*))([0-9]{3,18})\b"
);

fn month_from_name(word: &str) -> Option<i64> {
    let w = word.to_lowercase();
    let key: String = w.chars().take(3).collect();
    match key.as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Hinnant's
/// days_from_civil) — hand-rolled because the crate has no chrono (memo §2).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn date_to_utc_midnight_ms(day: i64, month: i64, year_token: &str) -> Option<i64> {
    let year_raw: i64 = year_token.parse().ok()?;
    let year = if year_token.len() == 2 {
        2000 + year_raw
    } else {
        year_raw
    };
    if !(1900..=2200).contains(&year) {
        return None;
    }
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400_000)
}

/// True when the token immediately before `prefix`'s end is minimum/min —
/// the trap where "amount due" inside "minimum amount due" would otherwise
/// fill the TOTAL figure with the minimum amount.
fn preceded_by_minimum(prefix: &str) -> bool {
    let lc = prefix.to_lowercase();
    let last = lc
        .split(|c: char| !c.is_alphanumeric())
        .rfind(|t| !t.is_empty());
    matches!(last, Some("minimum") | Some("min"))
}

/// A bare (currency-less) anchored figure must not be the day of a following
/// date ("total due 25 Aug 2026"): reject when the next word is a month.
fn bare_follow_is_month(rest: &str) -> bool {
    let word: String = rest
        .trim_start_matches(|c: char| c.is_whitespace() || c == '-')
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect();
    word.len() >= 3 && month_from_name(&word).is_some()
}

/// Sentence terminator for clause bounds: `.` `;` `!` `?` newline — NOT a
/// comma (veto contexts cross commas within the amount's sentence), and not
/// a decimal point between digits (`12,500.00`).
fn is_sentence_term_at(text: &str, idx: usize, c: char) -> bool {
    if c == '.' {
        let prev = text[..idx].chars().next_back();
        let next = text[idx + c.len_utf8()..].chars().next();
        !(prev.is_some_and(|p| p.is_ascii_digit()) && next.is_some_and(|n| n.is_ascii_digit()))
    } else {
        matches!(c, ';' | '!' | '?' | '\n')
    }
}

fn sentence_bounds(text: &str, start: usize, end: usize) -> (usize, usize) {
    sentence_bounds_at(text, start, end, |i, c| is_sentence_term_at(text, i, c))
}

fn sentence_bounds_at(
    text: &str,
    start: usize,
    end: usize,
    is_term: impl Fn(usize, char) -> bool,
) -> (usize, usize) {
    let sentence_start = text[..start]
        .char_indices()
        .rev()
        .find(|(i, c)| is_term(*i, *c))
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let sentence_end = text[end..]
        .char_indices()
        .find(|(off, c)| is_term(end + off, *c))
        .map(|(off, _)| end + off)
        .unwrap_or(text.len());
    (sentence_start, sentence_end)
}

fn sentence_slice(text: &str, start: usize, end: usize) -> &str {
    let (s, e) = sentence_bounds(text, start, end);
    text.get(s..e).unwrap_or("")
}

/// True when the sentence containing `start..end` names a credit limit,
/// cashback, or earning — figures in such sentences (limit upgrades, reward
/// offers) are never bill dues. The veto window crosses commas within the
/// sentence, so `Pay at least Rs 50,000, your new credit limit.` vetoes the
/// 50,000, while a genuine anchored figure in a later sentence still wins.
fn clause_names_limit_or_reward(text: &str, start: usize, end: usize) -> bool {
    let clause = sentence_slice(text, start, end);
    let lc = clause.to_lowercase();
    lc.contains("credit limit")
        || lc.contains("cashback")
        || lc
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| matches!(t, "earn" | "earns" | "earned" | "earning" | "earnings"))
}

fn amount_candidate(
    text: &str,
    caps: &Captures<'_>,
    digits_at: usize,
    bare_at: usize,
) -> Option<i64> {
    let (digits, bare) = match (caps.get(digits_at), caps.get(bare_at)) {
        (Some(g), _) => (g, false),
        (None, Some(g)) => (g, true),
        (None, None) => return None,
    };
    let end = digits.end();
    // Ordinal day fragments ("25th") are dates, never amounts.
    if text[end..].starts_with(|c: char| c.is_alphabetic()) {
        return None;
    }
    if bare
        && (bare_follow_is_month(&text[end..])
            || CARD_BILL_BARE_DATE_RE.is_match(&text[digits.start()..]))
    {
        return None;
    }
    parse_amount_paise(Some(&digits.as_str().replace(',', "")))
}

fn forward_anchored_amount(text: &str, re: &Regex, trap_minimum: bool) -> Option<i64> {
    for caps in re.captures_iter(text) {
        let whole = caps.get(0)?;
        if trap_minimum && preceded_by_minimum(&text[..whole.start()]) {
            continue;
        }
        if clause_names_limit_or_reward(text, whole.start(), whole.end()) {
            continue;
        }
        if let Some(paise) = amount_candidate(text, &caps, 1, 2) {
            return Some(paise);
        }
    }
    None
}

fn reversed_anchored_amount(text: &str, re: &Regex, trap_minimum: bool) -> Option<i64> {
    for caps in re.captures_iter(text) {
        let label = caps.get(2)?;
        if trap_minimum && preceded_by_minimum(&text[..label.start()]) {
            continue;
        }
        if let Some(whole) = caps.get(0)
            && clause_names_limit_or_reward(text, whole.start(), whole.end())
        {
            continue;
        }
        let digits = caps.get(1)?;
        if text[digits.end()..].starts_with(|c: char| c.is_alphabetic()) {
            continue;
        }
        if let Some(paise) = parse_amount_paise(Some(&digits.as_str().replace(',', ""))) {
            return Some(paise);
        }
    }
    None
}

fn prev_char_is_digit_or_dash(s: &str, byte_idx: usize) -> bool {
    s[..byte_idx]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_digit() || c == '-')
}

fn extract_due_ms(text: &str) -> Option<i64> {
    // Explicit anchors (due date/on/by, pay by/before, ...) outrank a bare
    // "due"; within a tier the date nearest its anchor wins. A date
    // immediately followed by "statement date" is a statement date, never
    // a due date, and is skipped in favour of later anchors.
    let labels: Vec<(usize, usize, bool)> = CARD_BILL_DATE_LABEL_RE
        .find_iter(text)
        .map(|m| (m.start(), m.end(), !m.as_str().eq_ignore_ascii_case("due")))
        .collect();
    for explicit_tier in [true, false] {
        let mut best: Option<(usize, usize, i64)> = None;
        for &(label_start, label_end, is_explicit) in &labels {
            if is_explicit != explicit_tier {
                continue;
            }
            // Limit the window to 24 chars (extending past any trailing year
            // digits) in the same clause. Only a comma inside a valid
            // month-first date can stay in the window.
            let tail = &text[label_end..];
            let mut end = tail.char_indices().nth(24).map_or(tail.len(), |(i, _)| i);
            if end < tail.len() && tail[..end].ends_with(|c: char| c.is_ascii_digit()) {
                while end < tail.len() && tail.as_bytes()[end].is_ascii_digit() {
                    end += 1;
                }
            }
            let window = tail[..end].split(['.', ';']).next().unwrap_or_default();
            let comma_cutoff = window.match_indices(',').find(|&(comma, _)| {
                !CARD_BILL_DATE_TEXT_REV_RE
                    .captures_iter(window)
                    .any(|caps| {
                        let date = caps.get_match();
                        let valid_date = month_from_name(&caps[1])
                            .and_then(|mo| {
                                caps[2]
                                    .parse::<i64>()
                                    .ok()
                                    .and_then(|d| date_to_utc_midnight_ms(d, mo, &caps[3]))
                            })
                            .is_some();
                        (date.start()..date.end()).contains(&comma)
                            && !prev_char_is_digit_or_dash(window, date.start())
                            && valid_date
                    })
            });
            let window = comma_cutoff.map_or(window, |(comma, _)| &window[..comma]);
            let mut candidates: Vec<(usize, usize, Option<i64>)> = Vec::new();
            for caps in CARD_BILL_DATE_NUM_RE.captures_iter(window) {
                let m = caps.get(0)?;
                if prev_char_is_digit_or_dash(window, m.start()) {
                    continue;
                }
                let (d, mo, y) = (caps.get(1), caps.get(2), caps.get(3));
                let ms = match (d, mo, y) {
                    (Some(d), Some(mo), Some(y)) => {
                        let (d, mo) = (d.as_str().parse::<i64>(), mo.as_str().parse::<i64>());
                        match (d, mo) {
                            (Ok(d), Ok(mo)) => date_to_utc_midnight_ms(d, mo, y.as_str()),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                candidates.push((m.start(), m.end(), ms));
            }
            for caps in CARD_BILL_DATE_TEXT_RE.captures_iter(window) {
                let m = caps.get(0)?;
                if prev_char_is_digit_or_dash(window, m.start()) {
                    continue;
                }
                let ms = match (caps.get(1), caps.get(2), caps.get(3)) {
                    (Some(d), Some(mo), Some(y)) => {
                        match (d.as_str().parse::<i64>(), month_from_name(mo.as_str())) {
                            (Ok(d), Some(mo)) => date_to_utc_midnight_ms(d, mo, y.as_str()),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                candidates.push((m.start(), m.end(), ms));
            }
            for caps in CARD_BILL_DATE_TEXT_REV_RE.captures_iter(window) {
                let m = caps.get(0)?;
                if prev_char_is_digit_or_dash(window, m.start()) {
                    continue;
                }
                let ms = match (caps.get(1), caps.get(2), caps.get(3)) {
                    (Some(mo), Some(d), Some(y)) => {
                        match (d.as_str().parse::<i64>(), month_from_name(mo.as_str())) {
                            (Ok(d), Some(mo)) => date_to_utc_midnight_ms(d, mo, y.as_str()),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                candidates.push((m.start(), m.end(), ms));
            }
            candidates.sort_by_key(|(start, _, _)| *start);
            for (cand_start, cand_end, ms) in candidates {
                let Some(ms) = ms else { continue };
                let global_end = label_end + cand_end;
                // A "statement date" that immediately labels this date
                // (through a comma) vetoes it; a sentence-ending period or
                // semicolon breaks the link, so a statement date in the next
                // clause/sentence leaves the due date intact.
                let lookahead_raw: String = text[global_end..].chars().take(24).collect();
                let lookahead = lookahead_raw.split(['.', ';']).next().unwrap_or_default();
                let normalized = lookahead
                    .to_lowercase()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let normalized =
                    normalized.trim_start_matches(|c: char| c.is_whitespace() || ",:".contains(c));
                if let Some(rest) = normalized
                    .strip_prefix("statement date")
                    .filter(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
                {
                    // Narrow comma veto: an explicit due anchor keeps its
                    // date when the comma phrase is a mere statement-date
                    // mention with no date figure of its own. Bare anchors
                    // and uncomma'd appositions still veto.
                    let comma_lead = lookahead.trim_start().starts_with(',');
                    let figure_after = rest.chars().any(|c| c.is_ascii_digit());
                    if !(is_explicit && comma_lead && !figure_after) {
                        continue;
                    }
                }
                let better = match best {
                    None => true,
                    Some((best_dist, best_label, _)) => {
                        (cand_start, label_start) < (best_dist, best_label)
                    }
                };
                if better {
                    best = Some((cand_start, label_start, ms));
                }
                break;
            }
        }
        if let Some((_, _, ms)) = best {
            return Some(ms);
        }
    }
    None
}

/// Bank token anchored in a DLT sender id (`AD-HDFCBK-T`, `VM-AXISBK-T`):
/// an alphabetic sender segment that IS a known bank token, optionally with
/// a short bank/card suffix (`BK`, `BANK`, `CRD`, state letter). Anything
/// else (fictional issuers, names) stays None — never expanded by guess.
fn bank_name_from_sender(sender: &str) -> Option<String> {
    const TOKENS: [(&str, &str); 16] = [
        ("INDUSIND", "IndusInd"),
        ("CANARA", "Canara"),
        ("KOTAK", "Kotak"),
        ("AXIS", "Axis"),
        ("HDFC", "HDFC"),
        ("ICICI", "ICICI"),
        ("IDFC", "IDFC"),
        ("IDBI", "IDBI"),
        ("HSBC", "HSBC"),
        ("CITI", "Citi"),
        ("PNB", "PNB"),
        ("SBI", "SBI"),
        ("RBL", "RBL"),
        ("UCO", "UCO"),
        ("DBS", "DBS"),
        ("BOB", "BOB"),
    ];
    for seg in sender.split(|c: char| !c.is_ascii_alphanumeric()) {
        let up = seg.to_ascii_uppercase();
        if up.len() < 3 || !up.chars().all(|c| c.is_ascii_alphabetic()) {
            continue;
        }
        for (tok, canonical) in TOKENS {
            if let Some(rest) = up.strip_prefix(tok)
                && (rest.is_empty()
                    || rest.len() == 1
                    || matches!(rest, "BK" | "BANK" | "BNK" | "CRD" | "CARD" | "FB"))
            {
                return Some(canonical.to_string());
            }
        }
    }
    None
}

fn truncate_mask(digits: &str) -> String {
    let chars: Vec<char> = digits.chars().collect();
    if chars.len() > 4 {
        chars[chars.len() - 4..].iter().collect()
    } else {
        digits.to_string()
    }
}

/// A card-bill mask candidate counts only when anchored. An `ending` form
/// needs `ending in|with` or visible mask chars before the digits — plain
/// `ending <long digits>` (a full account number written bare) is not a
/// mask, while short plain endings (<=6 digits, e.g. `ending 4410`) after a
/// card label stay anchored. Without `ending`, a long digit group (full
/// account number, truncated to its last 4), a `no`/`number` label, or mask
/// chars anchor the candidate. Bare short digit groups after a label
/// ("Bank 2026", "card 2026") are years/fragments, not masks.
fn mask_is_anchored(full: &str, digits: &str) -> bool {
    let lc = full.to_lowercase();
    let tokens: Vec<&str> = lc
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let prefix = full
        .get(..full.len().saturating_sub(digits.len()))
        .unwrap_or(full);
    let has_mask_char = prefix
        .chars()
        .any(|c| matches!(c, 'x' | 'X' | '*' | '•' | '●'))
        || prefix
            .chars()
            .next_back()
            .is_some_and(|c| matches!(c, 'x' | 'X' | '*' | '•' | '●' | '-'));
    if let Some(ei) = tokens.iter().position(|t| *t == "ending") {
        if matches!(tokens.get(ei + 1), Some(&"in") | Some(&"with")) {
            return true;
        }
        if has_mask_char {
            return true;
        }
        return digits.chars().count() <= 6;
    }
    if digits.chars().count() > 4 {
        return true;
    }
    if tokens.iter().any(|t| matches!(*t, "no" | "number")) {
        return true;
    }
    has_mask_char
}

fn card_bill_mask(text: &str) -> Option<String> {
    for caps in ACCOUNT_MASK_RE.captures_iter(text) {
        if let (Some(whole), Some(d)) = (caps.get(0), caps.get(1))
            && mask_is_anchored(whole.as_str(), d.as_str())
        {
            return Some(truncate_mask(d.as_str()));
        }
    }
    for caps in CARD_ENDING_LABEL_RE.captures_iter(text) {
        if let (Some(whole), Some(d)) = (caps.get(0), caps.get(1))
            && mask_is_anchored(whole.as_str(), d.as_str())
        {
            return Some(truncate_mask(d.as_str()));
        }
    }
    for caps in CARD_MASK_RE.captures_iter(text) {
        if let (Some(whole), Some(d)) = (caps.get(0), caps.get(1))
            && mask_is_anchored(whole.as_str(), d.as_str())
        {
            return Some(truncate_mask(d.as_str()));
        }
    }
    // Bullet masks need card context (or a preceding "ending" anchor);
    // bare bullet digits elsewhere are not a card mask. Card wording is
    // token-matched, so `scorecard` bullets do not qualify.
    let lc = text.to_lowercase();
    let lc_tokens: Vec<&str> = lc
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let has_card_word = lc_tokens.contains(&"card")
        || lc_tokens.contains(&"rupay")
        || lc_tokens
            .windows(2)
            .any(|w| w[0] == "credit" && w[1] == "line");
    for caps in BULLET_MASK_RE.captures_iter(text) {
        let (Some(whole), Some(d)) = (caps.get(0), caps.get(1)) else {
            continue;
        };
        let before = text.get(..whole.start()).unwrap_or("");
        let tail: String = before
            .chars()
            .rev()
            .take(24)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
            .to_lowercase();
        let tail_has_ending = tail
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == "ending");
        if has_card_word || tail_has_ending {
            return Some(truncate_mask(d.as_str()));
        }
    }
    for caps in CARD_BILL_ENDING_MASK_RE.captures_iter(text) {
        if let Some(d) = caps.get(1) {
            return Some(truncate_mask(d.as_str()));
        }
    }
    None
}

/// Word tokens with byte spans; apostrophes stay inside tokens so
/// possessives (`friend's`) read as one token.
fn tokens_with_pos(lower: &str) -> Vec<(&str, usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in lower.char_indices() {
        if c.is_alphanumeric() || c == '\'' || c == '\u{2019}' {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            out.push((&lower[s..i], s, i));
        }
    }
    if let Some(s) = start {
        out.push((&lower[s..lower.len()], s, lower.len()));
    }
    out
}

struct TransferMaskRoles {
    from_mask: Option<String>,
    to_mask: Option<String>,
    source_owned: bool,
    destination_owned: bool,
    source_other_named: bool,
    destination_other_named: bool,
}

/// Binds account masks to their `from`/`to` clauses (nearest preceding
/// directional word) and reports ownership per role: owned means a
/// `your <account-type> a/c|acct|account|card …` clause naming no other
/// person — tokens between `your` and the mask name no other person (a
/// possessive like `friend's` disqualifies) and no post-mask possessive
/// (`of your friend Rahul`, `of Rahul`, `friend Rahul`) follows the mask
/// in the same sentence. A role with conflicting masks stays None.
fn transfer_mask_roles(clean: &str, lower: &str) -> TransferMaskRoles {
    const OTHER_PERSON: [&str; 16] = [
        "friend",
        "friends",
        "wife",
        "husband",
        "spouse",
        "mother",
        "father",
        "brother",
        "sister",
        "partner",
        "colleague",
        "beneficiary",
        "merchant",
        "son",
        "daughter",
        "relative",
    ];
    fn possessive_base(tok: &str) -> &str {
        tok.strip_suffix("'s")
            .or_else(|| tok.strip_suffix("\u{2019}s"))
            .unwrap_or(tok)
    }
    let is_other_person =
        |tok: &str| OTHER_PERSON.contains(&tok) || OTHER_PERSON.contains(&possessive_base(tok));
    let tokens = tokens_with_pos(lower);
    let mut from_masks: Vec<String> = Vec::new();
    let mut to_masks: Vec<String> = Vec::new();
    let mut source_owned = false;
    let mut destination_owned = false;
    let mut source_other_named = false;
    let mut destination_other_named = false;
    for caps in ACCOUNT_MASK_RE.captures_iter(clean) {
        let (Some(whole), Some(digits)) = (caps.get(0), caps.get(1)) else {
            continue;
        };
        let mask = truncate_mask(digits.as_str());
        let preceding = tokens
            .iter()
            .filter(|(tok, _, end)| *end <= whole.start() && (*tok == "from" || *tok == "to"))
            .max_by_key(|(_, start, _)| *start);
        let Some((dir_word, _dir_start, dir_end)) = preceding else {
            continue;
        };
        let is_from = *dir_word == "from";
        if is_from {
            if !from_masks.contains(&mask) {
                from_masks.push(mask.clone());
            }
        } else if !to_masks.contains(&mask) {
            to_masks.push(mask.clone());
        }
        // Capitalized possessive (`Rahul's A/c`): a named person owns the
        // account even when no relationship word appears.
        let is_capitalized_possessive = |tok: &str, start: usize, end: usize| -> bool {
            possessive_base(tok) != tok
                && clean
                    .get(start..end)
                    .is_some_and(|w| w.chars().next().is_some_and(|c| c.is_uppercase()))
        };
        // Other-person naming inside the clause (before the mask), with
        // or without a preceding `your` (`friend's A/c`, `your friend's`).
        let clause_other_named = tokens.iter().any(|(tok, start, end)| {
            *start >= *dir_end
                && *start < whole.start()
                && (is_other_person(tok) || is_capitalized_possessive(tok, *start, *end))
        });
        // Post-mask possessive in the same sentence (`… A/c XX2222 of
        // your friend Rahul`, `of Rahul`, `friend Rahul`): the account
        // belongs to that person despite an owned-looking `your …` head.
        let (_, sentence_end) = sentence_bounds(clean, whole.start(), whole.end());
        // Generic possessive tail may sit in the immediately following
        // sentence (`… A/c XX2222. This is Rahul's account.`), so the
        // cross-sentence scan extends one sentence past the mask's own.
        let next_sentence_end = if sentence_end < clean.len() {
            sentence_bounds(clean, sentence_end + 1, sentence_end + 1).1
        } else {
            sentence_end
        };
        let tail: Vec<(&str, usize, usize)> = tokens
            .iter()
            .copied()
            .filter(|(_, start, _)| *start >= whole.end() && *start < sentence_end)
            .collect();
        let tail_extended: Vec<(&str, usize, usize)> = tokens
            .iter()
            .copied()
            .filter(|(_, start, _)| *start >= whole.end() && *start < next_sentence_end)
            .collect();
        const GENERIC_TAIL: [&str; 12] = [
            "your", "the", "a", "an", "rs", "inr", "ref", "account", "acct", "card", "savings",
            "current",
        ];
        let capitalized_name = |idx: usize| -> bool {
            tail.get(idx).is_some_and(|(_, s, e)| {
                clean.get(*s..*e).is_some_and(|w| {
                    w.chars().next().is_some_and(|c| c.is_uppercase())
                        && !GENERIC_TAIL.contains(&w.to_lowercase().as_str())
                })
            })
        };
        let mut post_other_named = false;
        for i in 0..tail.len().min(6) {
            let tok = tail[i].0;
            post_other_named |= tok == "of"
                && tail.get(i + 1).is_some_and(|(t, _, _)| *t == "your")
                && tail.get(i + 2).is_some_and(|(t, _, _)| is_other_person(t));
            post_other_named |= tok == "of" && capitalized_name(i + 1);
            post_other_named |= is_other_person(tok) && capitalized_name(i + 1);
            post_other_named |= possessive_base(tok) != tok && is_other_person(tok);
        }
        // Generic capitalized-possessive tail (`Rahul's account`), same
        // sentence (comma tail) or the next sentence, within a bounded
        // token window after the mask.
        for i in 0..tail_extended.len().min(10) {
            let (tok, start, end) = tail_extended[i];
            post_other_named |= is_capitalized_possessive(tok, start, end)
                && tail_extended
                    .get(i + 1)
                    .is_some_and(|(t, _, _)| matches!(*t, "account" | "acct" | "card"));
        }
        let other_named = clause_other_named || post_other_named;
        // Ownership: first `your` after the directional word, before the
        // mask, with no other person named between `your` and the mask.
        let owned = tokens
            .iter()
            .find(|(tok, start, _)| *tok == "your" && *start >= *dir_end && *start < whole.start())
            .is_some_and(|your| {
                let between_other = tokens.iter().any(|(tok, start, _)| {
                    *start > your.1
                        && *start < whole.start()
                        && (is_other_person(tok)
                            || tok.ends_with("'s")
                            || tok.ends_with("\u{2019}s"))
                });
                let whole_lower = whole.as_str().to_lowercase();
                let mask_tokens = lower_word_tokens(&whole_lower);
                let has_account_word = mask_tokens
                    .iter()
                    .any(|t| matches!(*t, "acct" | "account" | "card"))
                    || mask_tokens.windows(2).any(|w| w[0] == "a" && w[1] == "c");
                !between_other && has_account_word
            })
            && !post_other_named;
        if is_from {
            source_owned |= owned;
            source_other_named |= other_named;
        } else {
            destination_owned |= owned;
            destination_other_named |= other_named;
        }
    }
    TransferMaskRoles {
        from_mask: (from_masks.len() == 1).then(|| from_masks[0].clone()),
        to_mask: (to_masks.len() == 1).then(|| to_masks[0].clone()),
        source_owned,
        destination_owned,
        source_other_named,
        destination_other_named,
    }
}

/// True when a self/own-transfer label is negated within two tokens
/// (`self transfer not allowed`, `not a self transfer`): the label is then
/// ignored for transfer classification instead of forcing TRANSFER.
fn self_transfer_label_negated(lower: &str) -> bool {
    let toks = lower_word_tokens(lower);
    let phrases: [&[&str]; 2] = [&["self", "transfer"], &["own", "account", "transfer"]];
    let mut negated = false;
    for phrase in phrases {
        let mut i = 0;
        while i + phrase.len() <= toks.len() {
            if toks[i..i + phrase.len()] == *phrase {
                let before = (i >= 1 && matches!(toks[i - 1], "not" | "never"))
                    || (i >= 2 && matches!(toks[i - 2], "not" | "never"));
                let after_idx = i + phrase.len();
                let after = toks
                    .get(after_idx)
                    .is_some_and(|t| matches!(*t, "not" | "never"))
                    || toks
                        .get(after_idx + 1)
                        .is_some_and(|t| matches!(*t, "not" | "never"));
                negated |= before || after;
            }
            i += 1;
        }
    }
    negated
}

fn lower_word_tokens(lower: &str) -> Vec<&str> {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect()
}

/// True when the token at `idx` is a payment instrument (`via/using/
/// through <card...>`) rather than the bill's own subject account.
fn card_token_is_instrument(tokens: &[&str], idx: usize) -> bool {
    tokens[..idx]
        .iter()
        .rev()
        .take(3)
        .any(|t| matches!(*t, "via" | "using" | "through"))
}

/// Card context within ONE sentence (D4): an explicit credit-card phrase
/// (`credit card`, `rupay card`, `rupay cc`, `credit line`, `card bill`,
/// glued `creditcard`/`cardbill`) not used as a payment instrument, or a
/// standalone `card`/`rupay` noun that is the bill's subject in a
/// bill-anchored sentence (`Meridian Card bill amount…`, `statement
/// generated for your card ending 4410`). A bare mask (`card ending
/// 1234` alone), a standalone card naming the payment method for a
/// non-card bill (`electricity bill … via your card`), and bare
/// `card payment`/`card portal` never qualify; non-card bill subjects
/// (electricity/gas/loan/broadband) veto the standalone tier outright.
/// Token-boundary matching keeps `scorecard`/`cardboard` out entirely.
fn sentence_has_card_context(sentence: &str) -> bool {
    let lc = sentence.to_lowercase();
    let tokens = lower_word_tokens(&lc);
    let has_noncard_subject = tokens
        .iter()
        .any(|t| matches!(*t, "electricity" | "gas" | "loan" | "broadband"));
    let has_bill_anchor = tokens
        .iter()
        .any(|t| matches!(*t, "bill" | "due" | "statement" | "outstanding" | "payable"));
    for i in 0..tokens.len() {
        let glued = matches!(tokens[i], "creditcard" | "cardbill");
        let phrase = glued
            || matches!(
                (tokens[i], tokens.get(i + 1).copied()),
                ("credit", Some("card"))
                    | ("card", Some("bill"))
                    | ("rupay", Some("card"))
                    | ("rupay", Some("cc"))
                    | ("credit", Some("line"))
            );
        if !phrase || card_token_is_instrument(&tokens, i) {
            continue;
        }
        if has_noncard_subject {
            // In a non-card bill's sentence the phrase must head the bill
            // itself (`credit card bill …`), not merely offer to pay it.
            let after = if glued {
                tokens.get(i + 1).copied()
            } else {
                tokens.get(i + 2).copied()
            };
            if !matches!(after, Some("bill" | "due" | "statement" | "payment")) {
                continue;
            }
        }
        return true;
    }
    if has_noncard_subject || !has_bill_anchor {
        return false;
    }
    for (i, tok) in tokens.iter().enumerate() {
        if *tok != "card" && *tok != "rupay" {
            continue;
        }
        let modifies_payment_or_portal = matches!(
            tokens.get(i + 1),
            Some(&"payment" | &"payments" | &"portal" | &"portals")
        );
        if modifies_payment_or_portal || card_token_is_instrument(&tokens, i) {
            continue;
        }
        return true;
    }
    false
}

/// Card context for the `card_bill` kind gate (D4): any sentence carries
/// qualifying card context per `sentence_has_card_context`. Electricity/
/// gas/loan bills stay `financial_unparsed` even when a card mask or a
/// card payment mention appears alongside them.
pub(crate) fn has_card_context(text: &str) -> bool {
    sentence_ranges(text)
        .iter()
        .any(|&(s, e)| sentence_has_card_context(&text[s..e]))
}

/// `bill of <amount>` total anchor, restored ONLY when the amount's own
/// sentence carries credit-card / card-bill wording. The sentence-level
/// limit/cashback veto still excludes `bill of … credit limit` clauses.
fn bill_of_total_amount(text: &str) -> Option<i64> {
    for caps in CARD_BILL_OF_RE.captures_iter(text) {
        let whole = caps.get(0)?;
        let clause = sentence_slice(text, whole.start(), whole.end()).to_lowercase();
        let tokens = lower_word_tokens(&clause);
        let clause_has_card_phrase = tokens
            .windows(2)
            .any(|w| matches!((w[0], w[1]), ("credit", "card") | ("card", "bill")));
        if !clause_has_card_phrase {
            continue;
        }
        if clause_names_limit_or_reward(text, whole.start(), whole.end()) {
            continue;
        }
        if let Some(paise) = amount_candidate(text, &caps, 1, 2) {
            return Some(paise);
        }
    }
    None
}

fn card_bill_fields(text: &str) -> (Option<i64>, Option<i64>, Option<i64>) {
    let total = forward_anchored_amount(text, &CARD_BILL_TOTAL_FORWARD_RE, true)
        .or_else(|| bill_of_total_amount(text))
        .or_else(|| forward_anchored_amount(text, &CARD_BILL_PAYMENT_DUE_DATE_RE, true))
        .or_else(|| reversed_anchored_amount(text, &CARD_BILL_TOTAL_REVERSED_RE, true));
    let min = forward_anchored_amount(text, &CARD_BILL_MIN_FORWARD_RE, false)
        .or_else(|| reversed_anchored_amount(text, &CARD_BILL_MIN_REVERSED_RE, false));
    (total, min, extract_due_ms(text))
}

/// Dual-bill scoping (R4 residual): an SMS carrying both a non-card bill
/// sentence (electricity/gas/loan/broadband) and a card-bill sentence must
/// extract the card figures, not whichever anchored figure appears first.
/// Sentences are grouped by subject: a card-context sentence starts the
/// card group and subject-less sentences (a bare "Minimum due is Rs 99." /
/// "Due date: …" after it) inherit it; a non-card bill subject starts the
/// non-card group. Returns (card-group text, all-but-non-card-group text):
/// fields found in the card group win, missing fields fall back to the
/// non-card-excluded text, so single-bill messages (no competing non-card
/// group) keep their previous whole-text behavior.
fn card_bill_scoped_texts(text: &str) -> (Option<String>, String) {
    #[derive(Clone, Copy, PartialEq)]
    enum BillGroup {
        None,
        Card,
        NonCard,
    }
    let mut current = BillGroup::None;
    let mut any_card = false;
    let mut card_text = String::new();
    let mut fallback_text = String::new();
    for (s, e) in sentence_ranges(text) {
        let sentence = &text[s..e];
        let sentence_lower = sentence.to_lowercase();
        let tokens = lower_word_tokens(&sentence_lower);
        let has_noncard_subject = tokens
            .iter()
            .any(|t| matches!(*t, "electricity" | "gas" | "loan" | "broadband"));
        if sentence_has_card_context(sentence) {
            current = BillGroup::Card;
            any_card = true;
        } else if has_noncard_subject {
            current = BillGroup::NonCard;
        }
        if current == BillGroup::Card {
            card_text.push_str(sentence);
            card_text.push(' ');
        }
        if current != BillGroup::NonCard {
            fallback_text.push_str(sentence);
            fallback_text.push(' ');
        }
    }
    let scoped = any_card
        .then_some(card_text)
        .filter(|t| !t.trim().is_empty());
    (scoped, fallback_text)
}

fn is_funding_bank_prefix(prefix: &str) -> bool {
    static FUNDING_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i:\b(?:pay|paid|debit|debited|transfer|auto-?debit)",
            r"[ \t\n\x0B\f\r]+(?:from|via|using|through)",
            r"(?:[ \t\n\x0B\f\r]+(?:your|any|a|the|savings|current|bank|a/c|account))*",
            r"[ \t\n\x0B\f\r]*$)",
        ))
        .expect("static funding prefix pattern")
    });
    FUNDING_PREFIX_RE.is_match(prefix)
}

fn card_bill_bank_name(text: &str) -> Option<String> {
    for m in BANK_NAME_RE.find_iter(text) {
        let sent_start = text[..m.start()]
            .rfind(['.', ';', '!', '?', '\n'])
            .map_or(0, |i| i + 1);
        if is_funding_bank_prefix(&text[sent_start..m.start()]) {
            continue;
        }
        return Some(m.as_str().to_string());
    }
    None
}

/// §2 extraction for a message already classified `card_bill` by the outcome
/// layer (parse-first has already booked any spend-with-bill-header, so
/// booked spends never reach here). Every field is independently anchored;
/// absent anchors stay None.
pub(crate) fn extract_card_bill(text: &str, sender: &str) -> CardBillExtract {
    let (scoped_text, fallback_text) = card_bill_scoped_texts(text);
    let (s_total, s_min, s_due) = scoped_text
        .as_deref()
        .map(card_bill_fields)
        .unwrap_or_default();
    let (f_total, f_min, f_due) =
        if scoped_text.is_none() || s_total.is_none() || s_min.is_none() || s_due.is_none() {
            card_bill_fields(&fallback_text)
        } else {
            (None, None, None)
        };
    let total_due_paise = s_total.or(f_total);
    let mut min_due_paise = s_min.or(f_min);
    let due_ms = s_due.or(f_due);
    // Guard (memo §2): a minimum figure above the total is a mis-anchor.
    if let (Some(total), Some(min)) = (total_due_paise, min_due_paise)
        && min > total
    {
        min_due_paise = None;
    }
    let account_mask = scoped_text
        .as_deref()
        .and_then(card_bill_mask)
        .or_else(|| card_bill_mask(&fallback_text));
    let bank_name = scoped_text
        .as_deref()
        .and_then(card_bill_bank_name)
        .or_else(|| card_bill_bank_name(&fallback_text))
        .or_else(|| bank_name_from_sender(sender));
    CardBillExtract {
        total_due_paise,
        min_due_paise,
        due_ms,
        account_mask,
        bank_name,
    }
}

static_re!(
    ACCOUNT_PREFIX_RE,
    r"(?:a/c|acct|account|card)(?:[ \t\n\x0B\f\r]*no\.?|[ \t\n\x0B\f\r]*number)?(?:[ \t\n\x0B\f\r]*ending[ \t\n\x0B\f\r]*(?:in|with)?)?[ \t\n\x0B\f\r]*(?:x|X|\*)*[ \t\n\x0B\f\r]*$"
);
static_re!(
    BAL_RE,
    r"(?:bal|balance|balance[ \t\n\x0B\f\r]*available|avl[ \t\n\x0B\f\r]*(?:bal|balance|lmt|limit)|available[ \t\n\x0B\f\r]*(?:credit[ \t\n\x0B\f\r]*limit|bal|balance|limit)|curr[ \t\n\x0B\f\r]*bal|ledger[ \t\n\x0B\f\r]*bal|closing[ \t\n\x0B\f\r]*bal|eff[ \t\n\x0B\f\r]*avl[ \t\n\x0B\f\r]*bal|clr[ \t\n\x0B\f\r]*bal|avail[ \t\n\x0B\f\r]*lmt|avl[ \t\n\x0B\f\r]*limit|outstanding|total[ \t\n\x0B\f\r]*bal|lite[ \t\n\x0B\f\r]*bal|remaining[ \t\n\x0B\f\r]+(?:upi[ \t\n\x0B\f\r]+lite[ \t\n\x0B\f\r]+)?bal(?:ance)?|avl[ \t\n\x0B\f\r]*credit[ \t\n\x0B\f\r]*line)[^0-9]*?(?:₹|Rs\.?|INR)?[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    BAL_AS_ON_RE,
    // C4: "closing balance as on 18-Sep-26 is Rs 19,400.00" — BAL_RE's
    // gap stops at the date's digits and tags the day-of-month as the
    // balance. This long form consumes the as-on date first.
    r"(?:bal|balance|closing[ \t\n\x0B\f\r]+bal(?:ance)?|available[ \t\n\x0B\f\r]+bal(?:ance)?)[ \t\n\x0B\f\r]+as[ \t\n\x0B\f\r]+(?:on|of)[ \t\n\x0B\f\r]+(?:date|[0-9]{1,2}-[A-Za-z]{3,9}-[0-9]{2,4}|[0-9]{1,2}/[0-9]{1,2}/[0-9]{2,4})[ \t\n\x0B\f\r]+(?:is|was)?[ \t\n\x0B\f\r:=-]*(?:₹|Rs\.?|INR)?[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)"
);
static_re!(
    UPI_CIRCLE_RE,
    r"(?:by delegated user|payment made by)[ \t\n\x0B\f\r]+([A-Za-z0-9_][A-Za-z0-9 ]{1,40}?)[ \t\n\x0B\f\r]+(?:at|to)[ \t\n\x0B\f\r]+([A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:[ \t\n\x0B\f\r]*(?:\.|,)|[ \t\n\x0B\f\r]+(?:on|via|Ref|UTR|Circle|at|Avail|Avl)|$)"
);
static_re!(
    CARD_UPI_MERCHANT_RE,
    r"(?:on|with)[ \t\n\x0B\f\r]+(?:credit card|rupay cc|rupay card|rupay|card|credit line)[^.\n]*?(?:via upi|using upi)[ \t\n\x0B\f\r]+(?:to|at)[ \t\n\x0B\f\r]+([+A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:,|\.|$|:|[ \t\n\x0B\f\r]+(?:of|upi|ref|utr|trans|txn|bal|avail|total|on|at))"
);
static_re!(
    FOREIGN_CURRENCY_RE,
    r"\(([A-Z]{3}[ \t\n\x0B\f\r]*[0-9,]+(?:\.[0-9]{1,2})?)\)|\b(SGD|USD|EUR|GBP|AED|NPR|THB|AUD|CAD|JPY)[ \t\n\x0B\f\r]*([0-9,]+(?:\.[0-9]{1,2})?)\b"
);
static_re!(
    TRAILING_KEYWORD_RE,
    r"[ \t\n\x0B\f\r]+(?:subscription|via|using|with|on|through|in|UPI|Ref|UTR|Bank|A/c|Account|Pv|Pvt|Ltd|Limited|is|was|successful|successfully)$"
);
static_re!(TRAILING_PUNCT_RE, r"[ \t\n\x0B\f\r.,:;/\-]+$");
static_re!(
    GENERIC_NAME_RE,
    // Audit + UPI-Number research: all-digit names are rejected EXCEPT 8–10
    // digits (UPI Number / mobile payee — the most common P2P format). Shorter
    // is a fragment, longer is an account/ref. Filter salutations and CTA fragments.
    r"^(?:your|your a/c|your account|account|bank|bank[ \t\n\x0B\f\r]+account(?:[ \t\n\x0B\f\r]+x+)?|upi|self|vpa|cashback|avoid[ \t\n\x0B\f\r]+charges|mrs\.?|mr\.?|ms\.?|dr\.?|dear|download(?:[ \t\n\x0B\f\r]+the)?.*|click(?:[ \t\n\x0B\f\r]+here)?|here|payment[ \t\n\x0B\f\r]+receipt|continue[ \t\n\x0B\f\r]+enjoying.*|(?:[0-9]{1,7}|[0-9]{11,})|rs\.?.*|inr.*)$"
);
static_re!(
    CREDIT_TO_YOU_RE,
    r"(?:sent|paid|transferred|given|credited).{0,20}to you"
);
static_re!(
    RECEIPT_SENT_TO_YOU_RE,
    r"(?:receipt|invoice|statement|copy|alert|confirmation|link|otp|email|sms).{0,20}sent.{0,20}to you"
);
static_re!(
    CREDITED_TO_ACCT_RE,
    r"(?:credited|deposited|added)[ \t\n\x0B\f\r]+(?:to|in|into)[ \t\n\x0B\f\r]+(?:your[ \t\n\x0B\f\r]+)?(?:a\/c|acct|account|wallet|balance)"
);
static_re!(
    REVERSED_TO_ACCT_RE,
    // C4: completed reversal landing in the user's own account, even when
    // spend words ("payment failed…", "withdrawn…failed") precede it.
    r"(?:reversed|reversal)[ \t\n\x0B\f\r]+(?:to|in|into)[ \t\n\x0B\f\r]+(?:your[ \t\n\x0B\f\r]+)?(?:a\/c|acct|account|wallet|balance)"
);
static_re!(
    PAYMENT_RECEIVED_FROM_RE,
    r"(?:payment|amount|money|\b)[ \t\n\x0B\f\r]*received[ \t\n\x0B\f\r]+(?:(?:(?:rs\.?|inr|₹)[ \t\n\x0B\f\r]*[0-9,.]+|[0-9,.]+)[ \t\n\x0B\f\r]+)?from\b"
);
static_re!(
    RECEIVED_BY_RE,
    r"received[ \t\n\x0B\f\r]+(?:by|for|towards|at|against)\b"
);
static_re!(
    REFUND_MERCHANT_RE,
    r"refund[ \t\n\x0B\f\r]+(?:of[ \t\n\x0B\f\r]+(?:(?:₹|rs\.?|inr)[ \t\n\x0B\f\r]*[0-9,.]+[ \t\n\x0B\f\r]+)?)?from[ \t\n\x0B\f\r]+([A-Za-z0-9_][A-Za-z0-9 &.\-_@]{1,60}?)(?:,|\.|$|:|[ \t\n\x0B\f\r]+(?:upi|ref|utr|trans|txn|bal|avail|avl|processed|completed|successful|credited|paid|is|was))"
);
static_re!(
    INCOME_SENDER_RE,
    r"^([A-Za-z0-9][A-Za-z0-9 &.\-@]{1,60}?)[ \t\n\x0B\f\r]+(?:sent|paid|transferred|given|credited)"
);

fn group(caps: &Captures<'_>, i: usize) -> Option<String> {
    caps.get(i).map(|m| m.as_str().to_string())
}

/// True when the text credits money TO a named merchant/biller instead of
/// to the user's own account (v1.0.7 C1, scout F2): "credited to
/// JioAutoPay", but not "credited to your account/wallet", "credited to
/// A/c …", "credited to Credit Card …", or "credited to you".
/// Refund/cashback/reversal wording vetoes the guard — genuine refunds
/// credit the user even when worded merchant-side. Input is `lower`
/// (already-lowercased message), so this is plain substring work.
fn credited_to_non_account_target(lower: &str) -> bool {
    if lower.contains("refund") || lower.contains("cashback") || lower.contains("revers") {
        return false;
    }
    // Account-ish target tokens: any of these within the first few tokens
    // after "to" means the money lands in the user's own account/wallet/card.
    const ACCOUNT_TOKENS: &[&str] = &[
        "a/c",
        "acct",
        "account",
        "wallet",
        "balance",
        "card",
        "credit",
        "savings",
        "current",
        "bank",
        "you",
        "beneficiary",
    ];
    for kw in [
        "credited to ",
        "credited into ",
        "credited in ",
        "deposited to ",
        "added to ",
        "added in ",
    ] {
        for (idx, _) in lower.match_indices(kw) {
            let after = &lower[idx + kw.len()..];
            let mut rest = after.trim_start();
            // "to your Paytm wallet" / "to the account": skip possessives.
            while let Some(stripped) = rest
                .strip_prefix("your ")
                .or_else(|| rest.strip_prefix("the "))
            {
                rest = stripped.trim_start();
            }
            let accountish = rest
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '/'))
                .filter(|t| !t.is_empty())
                .take(4)
                .any(|t| ACCOUNT_TOKENS.contains(&t))
                // "Deposited to Axis Bank ••••4321": a bullet mask right
                // after the target also marks the user's own account.
                || rest.chars().take(40).any(|c| c == '•' || c == '●');
            if !accountish
                && rest
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric())
            {
                return true;
            }
        }
    }
    false
}

fn is_match(re: &Regex, text: &str) -> bool {
    re.is_match(text)
}
fn captures<'a>(re: &Regex, text: &'a str) -> Option<Captures<'a>> {
    re.captures(text)
}
fn find_all<'a>(re: &Regex, text: &'a str) -> Vec<regex::Match<'a>> {
    re.find_iter(text).collect()
}
fn replace_all(re: &Regex, text: &str, rep: &str) -> String {
    re.replace_all(text, rep).into_owned()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// ASCII-case-insensitive prefix strip (the excluded words are ASCII except
/// the currency symbol, which `eq_ignore_ascii_case` compares byte-exact).
fn strip_prefix_ci<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let head = s.get(..word.len())?;
    if head.eq_ignore_ascii_case(word) {
        Some(&s[word.len()..])
    } else {
        None
    }
}

/// Post-match equivalent of a negative lookahead for `(?:word)\b` at the
/// capture start: the suffix starts with `word` and a word boundary
/// follows it. The old
/// `rs\.?\b` needs only `"rs"`: a following `.` is itself a boundary.
fn starts_with_word_at_boundary(suffix: &str, word: &str) -> bool {
    let Some(rest) = strip_prefix_ci(suffix, word) else {
        return false;
    };
    match word.chars().last() {
        Some(last) => {
            let next_is_word = rest.chars().next().is_some_and(is_word_char);
            is_word_char(last) != next_is_word
        }
        None => false,
    }
}

fn starts_with_excluded_word(suffix: &str, words: &[&str]) -> bool {
    words
        .iter()
        .any(|w| starts_with_word_at_boundary(suffix, w))
}

/// Post-match equivalent of the digit-run negative lookahead (1–7 digits,
/// or 11+ not followed by `@`, the `@` exception only where the old
/// pattern had it): a 1–7 digit run at a boundary, or an 11+ digit run
/// at a boundary not followed by `@`.
fn starts_with_excluded_digit_run(suffix: &str, allow_at_after_long_run: bool) -> bool {
    let run = suffix.bytes().take_while(|b| b.is_ascii_digit()).count();
    if run == 0 {
        return false;
    }
    let next = suffix[run..].chars().next();
    if next.is_some_and(is_word_char) {
        return false;
    }
    if (1..=7).contains(&run) {
        return true;
    }
    run >= 11 && !(allow_at_after_long_run && next == Some('@'))
}

/// First capture (group `idx`) whose start passes `reject`; on rejection
/// the search resumes one char past the rejected capture start, mirroring
/// the old leading negative lookahead (the engine retried at the next
/// position). Exclusion depends only on the capture-start suffix, never on
/// the capture length, so skipping the rejected start is faithful.
fn filtered_group(
    re: &Regex,
    text: &str,
    idx: usize,
    reject: impl Fn(&str) -> bool,
) -> Option<String> {
    let mut pos = 0;
    while pos < text.len() {
        let caps = re.captures_at(text, pos)?;
        let m = caps.get(idx)?;
        if !reject(&text[m.start()..]) {
            return Some(m.as_str().to_string());
        }
        pos = m.start() + text[m.start()..].chars().next()?.len_utf8();
    }
    None
}

fn income_credited_by_merchant(text: &str) -> Option<String> {
    filtered_group(&INCOME_CREDITED_BY_RE, text, 1, |s| {
        starts_with_excluded_word(s, &["rs", "inr", "₹", "you", "your", "upi", "ref", "bank"])
    })
}

fn recipient_merchant(text: &str) -> Option<String> {
    filtered_group(&RECIPIENT_MERCHANT_RE, text, 1, |s| {
        starts_with_excluded_word(s, &["you", "your", "rs", "inr", "₹"])
            || starts_with_excluded_digit_run(s, true)
    })
}

fn fallback_merchant(text: &str) -> Option<String> {
    filtered_group(&FALLBACK_MERCHANT_RE, text, 1, |s| {
        starts_with_excluded_word(
            s,
            &["you", "your", "a/c", "acct", "account", "rs", "inr", "₹"],
        ) || starts_with_excluded_digit_run(s, false)
    })
}

fn direct_payee_merchant(text: &str) -> Option<String> {
    filtered_group(&DIRECT_PAYEE_RE, text, 1, |s| {
        starts_with_excluded_word(
            s,
            &[
                "from",
                "using",
                "via",
                "on",
                "at",
                "to",
                "through",
                "for",
                "is",
                "was",
                "by",
                "your",
                "a/c",
                "acct",
                "account",
                "rs",
                "inr",
                "₹",
                "instantly",
                "successfully",
            ],
        )
    })
}

/// Byte-slicing with a total guard. Match offsets into multibyte text can
/// land on non-char-boundaries (Unicode `\b` handling) — `s[..i]` would
/// panic across FFI. Fail-open to "" (prefix checks then simply don't match).
fn is_emi_bounce(text: &str) -> bool {
    is_match(&EMI_WORD_RE, text)
        && (is_match(&WAS_NOT_DEBITED_RE, text) || is_match(&RETURN_CHARGE_RE, text))
}

fn amount_capture_from_match(m: regex::Match<'_>) -> Option<String> {
    captures(&AMOUNT_RE, m.as_str()).and_then(|c| group(&c, 1))
}

fn is_balance_prefixed_amount(text: &str, amount_start: usize) -> bool {
    is_match(&BALANCE_PREFIX_RE, prefix_of(text, amount_start))
}

fn find_pre_anchor_charge_amount<'a>(
    text: &str,
    was_not: &regex::Match<'_>,
    amounts: &[regex::Match<'a>],
) -> Option<String> {
    // LOW: settled charge stated before the EMI bounce clause ("Rs 590
    // debited. EMI of Rs 21,400 couldn't be debited..."). Only a settled
    // debited/charged before the EMI word that introduces the anchor can
    // qualify, so the EMI amount itself (between that EMI word and the
    // anchor) can never be chosen.
    let emi_start = find_all(&EMI_WORD_RE, text)
        .into_iter()
        .rfind(|m| m.start() < was_not.start())?
        .start();
    // Keep the nearest completed debit even if a later debit is only planned.
    find_all(&DEBITED_WORD_RE, &text[..emi_start])
        .into_iter()
        .rev()
        .find_map(|verb| {
            let amount = amounts.iter().rev().find(|m| {
                m.end() <= verb.start() && !is_balance_prefixed_amount(text, m.start())
            })?;
            is_match(&COMPLETED_DEBIT_GAP_RE, &text[amount.end()..verb.start()])
                .then(|| amount_capture_from_match(*amount))
                .flatten()
        })
}

fn find_amount_settled_charge_after<'a>(
    text: &str,
    was_not_end: usize,
    amounts: &[regex::Match<'a>],
) -> Option<String> {
    // GAP2 (fee-after-debit): "Rs 590 debited as a bounce charge." — the
    // settled verb precedes the charge label. Qualifies only when amount,
    // settled verb, and a charge/fee/penalty word share one sentence, and
    // the amount sits in that sentence after the bounce anchor — so the
    // failed EMI figure (previous sentence / before the anchor) can never
    // be chosen, and a penalty merely "applicable" (no settled verb in its
    // sentence) still books nothing.
    // A period inside a currency amount (e.g. "Rs. 590") cannot split
    // the debit or the fee label from that amount.
    let is_term = |i, c| {
        is_sentence_term_at(text, i, c)
            && !(c == '.'
                && amounts
                    .get(amounts.partition_point(|m| m.end() <= i))
                    .is_some_and(|m| m.start() <= i))
    };
    for debited in find_all(&DEBITED_WORD_RE, &text[was_not_end..]) {
        let d_start = was_not_end + debited.start();
        let d_end = was_not_end + debited.end();
        let (s_start, s_end) = sentence_bounds_at(text, d_start, d_end, is_term);
        let Some(amount) = amounts.iter().rev().find(|m| {
            m.start() >= s_start
                && m.end() <= d_start
                && m.start() >= was_not_end
                && !is_balance_prefixed_amount(text, m.start())
        }) else {
            continue;
        };
        if !is_match(&COMPLETED_DEBIT_GAP_RE, &text[amount.end()..d_start]) {
            continue;
        }
        let Some(raw) = amount_capture_from_match(*amount) else {
            continue;
        };
        let Some(charge) = CHARGE_WORD_RE.find_at(text, d_end) else {
            continue;
        };
        if charge.start() >= s_end {
            // Fee label in the immediately following sentence only when
            // that sentence carries a settled verb ("Bounce charge
            // applied.") — a merely applicable charge books nothing. Any
            // amount the label sentence states must agree with this debit.
            let (ns_start, ns_end) =
                sentence_bounds_at(text, charge.start(), charge.end(), is_term);
            let immediate = ns_start > s_end && ns_start - s_end <= 2;
            let next = span_of(text, ns_start, ns_end);
            let next_lower = next.to_lowercase();
            if !immediate || !has_completed_word(&next_lower, &["applied", "debited", "charged"]) {
                continue;
            }
            let Some(debit_paise) = parse_amount_paise(Some(&raw.replace(',', ""))) else {
                continue;
            };
            let mismatch = AMOUNT_RE
                .captures_iter(next)
                .chain(AMOUNT_TRAILING_RE.captures_iter(next))
                .any(|fee| parse_amount_paise(Some(&fee[1].replace(',', ""))) != Some(debit_paise));
            if mismatch {
                continue;
            }
        }
        return Some(raw);
    }
    None
}

fn settled_fee_in_failed_clause(body: &str, fail_end: usize) -> Option<String> {
    // A labelled fee whose completed verb and amount both follow the
    // failure phrase ("...was not debited but return charge of Rs 590
    // was debited") survives the failed clause; the failed EMI amount
    // (before the failure phrase) and balance figures never qualify.
    let label = CHARGE_WORD_RE.find_at(body, fail_end)?;
    let lower = body.to_ascii_lowercase();
    let settled = DEBITED_WORD_RE.find_iter(&lower).find(|verb| {
        verb.start() >= fail_end && has_completed_word(&lower[..verb.end()], &[verb.as_str()])
    })?;
    let start = label.start().min(settled.start());
    let end = label.end().max(settled.end());
    let amount = AMOUNT_RE
        .captures_iter(body)
        .filter(|amount| {
            let m = amount.get(0).expect("whole match");
            m.start() >= fail_end && !is_balance_prefixed_amount(body, m.start())
        })
        .min_by_key(|amount| {
            let m = amount.get(0).expect("whole match");
            start.saturating_sub(m.end()) + m.start().saturating_sub(end)
        })?;
    group(&amount, 1)
}

fn find_emi_bounce_charge_amount(text: &str) -> Option<String> {
    // CR clause logic first: a fee books only with a completed debit in the
    // same clause as its label/amount (never mixed across clauses, never a
    // merely applicable/future charge). Local GAP2 + pre-anchor fallbacks
    // run only when the clause pass finds nothing; the pre-integration local
    // charge-word-only fallback is dropped — CR parity rejects it.
    let mut failures = WAS_NOT_DEBITED_RE.find_iter(text).peekable();
    let anchor = failures
        .peek()
        .copied()
        .or_else(|| RETURN_CHARGE_RE.find(text))?;
    let before_emi = EMI_WORD_RE
        .find_iter(&text[..anchor.start()])
        .last()
        .map_or(anchor.start(), |emi| emi.start());
    let mut saw_label = false;
    let mut before = None;
    let mut after = None;

    for clause in EMI_CLAUSE_RE.find_iter(text) {
        // Exclude failed clauses even when a line break wraps the failure phrase.
        while failures.peek().is_some_and(|m| m.end() <= clause.start()) {
            failures.next();
        }
        let body = clause.as_str();
        if failures.peek().is_some_and(|m| m.start() < clause.end()) {
            if let Some(fail) = failures.peek().copied() {
                let fail_end = fail.end().saturating_sub(clause.start());
                if let Some(amount) = settled_fee_in_failed_clause(body, fail_end) {
                    return Some(amount);
                }
            }
            continue;
        }
        let label = CHARGE_WORD_RE.find(body);
        saw_label |= label.is_some();
        let lower = body.to_ascii_lowercase();
        let Some(settled) = DEBITED_WORD_RE
            .find_iter(&lower)
            .find(|verb| has_completed_word(&lower[..verb.end()], &[verb.as_str()]))
        else {
            continue;
        };

        if let Some(label) = label {
            let start = label.start().min(settled.start());
            let end = label.end().max(settled.end());
            let amount = AMOUNT_RE
                .captures_iter(body)
                .filter(|amount| {
                    let m = amount.get(0).expect("whole match");
                    !is_balance_prefixed_amount(body, m.start())
                })
                .min_by_key(|amount| {
                    let m = amount.get(0).expect("whole match");
                    start.saturating_sub(m.end()) + m.start().saturating_sub(end)
                });
            if let Some(amount) = amount {
                return group(&amount, 1);
            }
        } else if let Some(amount) = AMOUNT_RE
            .captures_iter(body)
            .filter(|amount| {
                amount
                    .get(0)
                    .is_some_and(|m| !is_balance_prefixed_amount(body, m.start()))
            })
            .take_while(|amount| amount.get(0).is_some_and(|m| m.end() <= settled.start()))
            .last()
        {
            // Keep the legacy completed-debit fallback for messages without
            // a fee label, but never pull an amount from a different clause.
            if clause.end() <= before_emi {
                before = group(&amount, 1);
            } else if clause.start() >= anchor.end() && after.is_none() {
                after = group(&amount, 1);
            }
        }
    }

    if let Some(amount) = if saw_label { None } else { after.or(before) } {
        return Some(amount);
    }
    // Local fallbacks (GAP2 fee-after-debit, then pre-anchor settled charge):
    // both require a completed debited/charged verb, so the CR
    // no-completed-debit rejections above are preserved.
    if let Some(was_not) = find_all(&WAS_NOT_DEBITED_RE, text).into_iter().next() {
        let amounts = find_all(&AMOUNT_RE, text);
        if let Some(charge) = find_amount_settled_charge_after(text, was_not.end(), &amounts) {
            return Some(charge);
        }
        if let Some(charge) = find_pre_anchor_charge_amount(text, &was_not, &amounts) {
            return Some(charge);
        }
    }
    None
}

fn prefix_of(s: &str, end: usize) -> &str {
    s.get(..end).unwrap_or("")
}
fn span_of(s: &str, from: usize, to: usize) -> &str {
    s.get(from..to).unwrap_or("")
}

fn transfer_note(text: &str) -> Option<String> {
    let (mut from, mut to) = (None, None);
    let mut previous_end = 0;
    for caps in ACCOUNT_MASK_RE.captures_iter(text) {
        let account = caps.get(0)?;
        let prefix = span_of(text, previous_end, account.start());
        previous_end = account.end();
        let Some(role) = captures(&TRANSFER_ROLE_RE, prefix).and_then(|c| c.get(1)) else {
            continue;
        };
        let slot = if role.as_str().eq_ignore_ascii_case("from") {
            &mut from
        } else {
            &mut to
        };
        let mask = caps.get(1)?.as_str();
        if slot.is_some_and(|previous| previous != mask) {
            return None;
        }
        *slot = Some(mask);
    }
    let (from, to) = (from?, to?);
    (from != to).then(|| format!("from {from} to {to}"))
}

fn capitalize_first(lower: &str) -> String {
    let mut chars = lower.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn normalize_mobile(s: &str) -> Option<&str> {
    let stripped = if s.len() == 13 && s.starts_with("+91") {
        &s[3..]
    } else if s.len() == 12 && s.starts_with("91") {
        &s[2..]
    } else if s.starts_with("+91") || s.starts_with("91") {
        // 10-digit starting 91 would be mis-stripped; require exact lengths
        return None;
    } else {
        s
    };
    if stripped.len() == 10
        && stripped.chars().all(|c| c.is_ascii_digit())
        && stripped.starts_with(['6', '7', '8', '9'])
    {
        Some(stripped)
    } else {
        None
    }
}

fn clean_merchant(raw: &str) -> String {
    let mut name = raw.trim().to_string();

    // 1. VPA handles, e.g. name@bank.
    // (Dart uses `^paytmqr`-style regexes; `starts_with` on the lowered user
    // is the same match with no engine — ponytail rung 3.)
    if name.contains('@') {
        let vpa_user = name.split('@').next().unwrap_or("").trim().to_string();
        let lower_user = vpa_user.to_lowercase();
        if lower_user.starts_with("paytmqr") {
            name = "Paytm Merchant".to_string();
        } else if lower_user.starts_with("bharatpe") {
            name = "BharatPe Merchant".to_string();
        } else if lower_user.starts_with("gpay") || lower_user.starts_with("googlepay") {
            name = "Google Pay Merchant".to_string();
        } else if lower_user.starts_with("phonepe") {
            name = "PhonePe Merchant".to_string();
        } else if let Some(mobile) = normalize_mobile(&vpa_user) {
            name = mobile.to_string();
        } else {
            let raw_handle = vpa_user.split(['.', '_', '-']).next().unwrap_or("");
            let cleaned = raw_handle.trim_end_matches(|c: char| c.is_ascii_digit());
            // Audit: Dart `length` is UTF-16 units, Rust `len()` is bytes —
            // non-ASCII VPAs took the wrong branch. Match Dart exactly.
            if cleaned.encode_utf16().count() >= 3 {
                name = capitalize_first(&cleaned.to_lowercase());
            } else {
                name = vpa_user;
            }
        }
    } else if let Some(mobile) = normalize_mobile(&name) {
        name = mobile.to_string();
    }

    if is_match(&TRAILING_KEYWORD_RE, &name) {
        name = replace_all(&TRAILING_KEYWORD_RE, &name, "");
    }
    if is_match(&TRAILING_PUNCT_RE, &name) {
        name = replace_all(&TRAILING_PUNCT_RE, &name, "")
            .trim()
            .to_string();
    } else {
        name = name.trim().to_string();
    }
    // Filter generic invalid names.
    if is_match(&GENERIC_NAME_RE, &name) {
        return "Unknown".to_string();
    }
    if !name.is_empty() && name == name.to_lowercase() {
        name = capitalize_first(&name);
    }
    if name.is_empty() {
        "Unknown".to_string()
    } else {
        name
    }
}

/// Whole-word containment on an already-lowercased string (word chars are
/// ASCII alphanumerics; everything else is a boundary).
fn contains_word(lower: &str, word: &str) -> bool {
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == word)
}

/// Loan-repayment wording: an EMI/loan-account debit is a spend even when the
/// payee is a broker or lender whose name also carries investment wording.
fn is_loan_repayment(lower: &str) -> bool {
    lower.contains("loan repayment")
        || lower.contains("repayment of loan")
        || lower.contains("loan a/c")
        || lower.contains("loan account")
        || lower.contains("towards loan")
        || (lower.contains("loan") && contains_word(lower, "emi"))
}

/// Investment wording (clean-room categories): SIP / mutual-fund / demat /
/// clearing / IPO-allotment / gold-bond style debits. Loan repayments are
/// excluded first (above); plain credits never reach here (income-guarded).
fn is_investment_wording(lower: &str) -> bool {
    if is_loan_repayment(lower) {
        return false;
    }
    contains_word(lower, "sip")
        || contains_word(lower, "elss")
        || contains_word(lower, "ipo")
        || contains_word(lower, "demat")
        || contains_word(lower, "folio")
        || contains_word(lower, "broker")
        || lower.contains("mutual fund")
        || lower.contains("digital gold")
        || lower.contains("sovereign gold")
        || lower.contains("clearing corporation")
}

/// Parses `text` into a payment, or None if it isn't a payment notification
/// (spam, no amount, or no payment verb — e.g. a casual "send me ₹200" chat).
pub fn parse_upi_notification(text: &str) -> Option<ParsedPayment> {
    parse_upi_notification_detailed(text).map(|(p, _)| p)
}

/// Same parse as `parse_upi_notification`, plus the internal signals that
/// produced it. Sole caller is `outcome` (confidence/reason codes); the
/// public wrapper above is behavior-identical to the historical parse.
pub(crate) fn parse_upi_notification_detailed(text: &str) -> Option<(ParsedPayment, ParseSignals)> {
    if text.len() > MAX_INPUT_BYTES {
        return None;
    }
    let clean = text.trim();
    if clean.is_empty() {
        return None;
    }

    // 0. Explicit rejection of non-transaction messages.
    if is_non_transaction(clean) {
        return None;
    }

    // 1. Amount extraction.
    // First non-balance-prefixed amount wins. Balance/limit/outstanding-only
    // figures are never reinstated as transaction amounts. An EMI bounce
    // anchors to the separately debited charge, excluding `was not debited`.
    let mut used_contextual_amount = false;
    let group1 = |re: &Regex, text: &str| captures(re, text).and_then(|c| group(&c, 1));
    let emi_bounce_charge = is_emi_bounce(clean);
    let raw = if emi_bounce_charge {
        find_emi_bounce_charge_amount(clean)
    } else {
        // Pre-mask credit-limit clauses so fallback/contextual extractors
        // never pick Avl Limit / Avail Lmt / Available Limit as txn amount.
        let amount_text = replace_all(&CREDIT_LIMIT_CLAUSE_RE, clean, " ");
        let amount_src = amount_text.as_str();
        let amount_in_span = |re: &Regex, span: (usize, usize)| {
            captures(re, span_of(amount_src, span.0, span.1)).and_then(|c| group(&c, 1))
        };
        let mut raw: Option<String> = None;
        for m in find_all(&AMOUNT_RE, amount_src) {
            if !is_match(&BALANCE_PREFIX_RE, prefix_of(amount_src, m.start())) {
                raw = amount_in_span(&AMOUNT_RE, (m.start(), m.end()));
                break;
            }
        }
        if raw.is_none() {
            for m in find_all(&AMOUNT_TRAILING_RE, amount_src) {
                if !is_match(&BALANCE_PREFIX_RE, prefix_of(amount_src, m.start())) {
                    raw = amount_in_span(&AMOUNT_TRAILING_RE, (m.start(), m.end()));
                    break;
                }
            }
        }
        if raw.as_deref().is_none_or(|s: &str| s.is_empty()) {
            raw = CONTEXTUAL_AMOUNT_RE
                .captures_iter(amount_src)
                .find_map(|c| {
                    // The amount starts after the contextual wording, which can
                    // itself be part of the prefix (e.g. "bill amount of").
                    let candidate = c.get(1)?;
                    if is_match(&BALANCE_PREFIX_RE, prefix_of(amount_src, candidate.start())) {
                        return None;
                    }
                    group(&c, 2)
                });
            if raw.as_deref().is_some_and(|s: &str| !s.is_empty()) {
                used_contextual_amount = true;
            }
        }
        raw
    };
    let raw = raw.filter(|s| !s.is_empty())?;
    let amount_paise = parse_amount_paise(Some(&raw.replace(',', "")))?;
    if amount_paise == 0 {
        return None;
    }

    // 2. Transaction direction (income vs spend).
    let lower = clean.to_lowercase();
    let has_receive = is_match(&RECEIVE_RE, clean);
    let has_spend = is_match(&SPEND_RE, clean);
    let transfer_roles = transfer_mask_roles(clean, &lower);
    let self_label_negated = self_transfer_label_negated(&lower);
    // Amount-first self-transfer label (`Rs 500 self transfer from your
    // current A/c … to your savings …`) carries no spend verb, so the
    // verb gate below would reject a bound-mask transfer outright.
    let bound_mask_roles = transfer_roles.from_mask.is_some()
        && transfer_roles.to_mask.is_some()
        && transfer_roles.from_mask != transfer_roles.to_mask;
    let has_spend = has_spend
        || (!self_label_negated
            && (lower.contains("self transfer") || lower.contains("self-transfer"))
            && (bound_mask_roles
                || ((transfer_roles.from_mask.is_some() || transfer_roles.to_mask.is_some())
                    && (transfer_roles.source_owned || transfer_roles.destination_owned)))
            && !transfer_roles.source_other_named
            && !transfer_roles.destination_other_named);

    // Neither verb → casual chat or unrelated notification.
    if !has_receive && !has_spend {
        return None;
    }

    // Disambiguation: "debited" / "paid to" / "spent" takes priority over
    // cashback/refund mentions unless explicitly incoming.
    let is_biller_receipt = (lower.contains("payment receipt")
        || (lower.contains("receipt") && (lower.contains("bill") || lower.contains("download")))
        || lower.contains("we have received a payment")
        || (lower.contains("payment of")
            && (lower.contains("has been received") || lower.contains("received against bill"))))
        && !is_match(&CREDITED_TO_ACCT_RE, clean)
        && !lower.contains("credited with")
        && !lower.contains("refund")
        && !lower.contains("cashback");
    // "Rs 931.51 credited to JioAutoPay" (v1.0.7 C1): the money went TO a
    // merchant/biller, not INTO the user's account. RECEIVE_RE hits
    // "credited" and CREDITED_TO_ACCT_RE misses (no a/c|account|wallet
    // target), so with no spend verb the `!has_spend` branch below booked
    // phantom income. A non-account "credited to <name>" target is
    // spend-side. Refund/cashback/reversal wording vetoes this guard:
    // genuine refunds DO credit (to an account, or worded merchant-side).
    let credited_to_biller = credited_to_non_account_target(&lower);
    let is_income = !is_biller_receipt
        && !credited_to_biller
        && has_receive
        && (!has_spend
            || lower.contains("paid you")
            || lower.contains("sent you")
            || lower.contains("cashback credited")
            || lower.contains("cashback received")
            || lower.contains("cashback added")
            || (is_match(&CREDIT_TO_YOU_RE, clean) && !is_match(&RECEIPT_SENT_TO_YOU_RE, clean))
            || is_match(&CREDITED_TO_ACCT_RE, clean)
            || is_match(&REVERSED_TO_ACCT_RE, clean)
            || lower.contains("credited with")
            || lower.contains("refund")
            || is_match(&PAYMENT_RECEIVED_FROM_RE, clean)
            || (lower.contains("received")
                && !is_match(&RECEIVED_BY_RE, clean)
                && !lower.contains("debited")
                && !lower.contains("spent")
                && !lower.contains("paid to")));

    // Own-account transfer legs: both masks present and self/own wording (or
    // a from-your-X to your-Y phrasing). The binary direction model cannot
    // type a transfer, so the leg is pinned expense-side and typed via
    // payment_method/note below — never booked as income.
    let mut distinct_masks = Vec::new();
    for caps in ACCOUNT_MASK_RE.captures_iter(clean) {
        if let (Some(account), Some(mask)) = (caps.get(0), caps.get(1))
            && !distinct_masks
                .iter()
                .any(|(seen, _)| *seen == mask.as_str())
        {
            distinct_masks.push((mask.as_str(), account));
        }
    }
    let head_from_to_transfer = match distinct_masks.as_slice() {
        [(_, from), (_, to), ..] => {
            (is_match(&OWN_TRANSFER_LABEL_RE, clean) && !self_label_negated)
                || (is_match(&OWN_TRANSFER_FROM_RE, prefix_of(clean, from.start()))
                    && is_match(&OWN_TRANSFER_TO_RE, span_of(clean, from.end(), to.start())))
        }
        _ => false,
    };
    // Symmetric ownership (CR Minor + wrong-direction fix): "to your
    // friend's current A/c" pays someone else and "from your friend's
    // A/c … to your savings A/c" is an incoming credit, so a transfer
    // needs BOTH roles owned (CR from/to regex path kept), or explicit
    // self/own wording with no other person named on either side.
    let transfer_from_mask = transfer_roles.from_mask;
    let transfer_to_mask = transfer_roles.to_mask;
    let roles_other_named =
        transfer_roles.source_other_named || transfer_roles.destination_other_named;
    let both_owned = transfer_roles.source_owned && transfer_roles.destination_owned;
    let has_own_account_wording =
        !self_label_negated && (lower.contains("own account") || lower.contains("own-account"));
    let has_explicit_self_label =
        !self_label_negated && (lower.contains("self transfer") || lower.contains("self-transfer"));
    let has_transfer_to_own_phrase = !self_label_negated
        && (lower.contains("transfer to own") || lower.contains("transferred to own"));
    let same_mask_both_legs = matches!(
        (&transfer_from_mask, &transfer_to_mask),
        (Some(from), Some(to)) if from == to
    );
    let is_own_transfer = !same_mask_both_legs
        && !roles_other_named
        && (both_owned
            || head_from_to_transfer
            || (distinct_masks.len() >= 2 && has_own_account_wording)
            || (distinct_masks.len() >= 2 && has_explicit_self_label)
            || (has_explicit_self_label
                && (transfer_roles.source_owned
                    || transfer_roles.destination_owned
                    || lower.contains("your own")))
            || (has_transfer_to_own_phrase
                && (transfer_roles.source_owned
                    || transfer_roles.destination_owned
                    || lower.contains("your own"))));
    let is_income = if is_own_transfer { false } else { is_income };

    // 3. Merchant extraction.
    let mut merchant: Option<String> = None;
    let mut upi_ref: Option<String> = None;

    // UPI Circle spender attribution + merchant
    let mut spender_note: Option<String> = None;
    if clean.to_lowercase().contains("upi circle")
        && let Some(caps) = captures(&UPI_CIRCLE_RE, clean)
    {
        if let Some(spender) = group(&caps, 1) {
            spender_note = Some(format!("UPI Circle: {}", spender.trim()));
        }
        if let Some(m) = group(&caps, 2) {
            let cand = clean_merchant(&m);
            if cand != "Unknown" {
                merchant = Some(cand);
            }
        }
    }

    // Bank narration first: "UPI/DR/123456789012/SWIGGY".
    let mut narration_merchant = false;
    if let Some(caps) = captures(&BANK_NARRATION_RE, clean) {
        upi_ref = group(&caps, 1);
        if let Some(bm) = group(&caps, 2)
            && !bm.is_empty()
        {
            let cand = clean_merchant(&bm);
            if cand != "Unknown" {
                merchant = Some(cand);
                narration_merchant = true;
            }
        }
    }

    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = group1(&GPAY_MERCHANT_RE, clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    // Modern card/bank Info narration: "Info: Swiggy", "Info: UPI/123456/Zomato"
    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = group1(&INFO_MERCHANT_RE, clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    // Mandate/Autopay merchant: "mandate for NETFLIX", "autopay towards SPOTIFY"
    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = group1(&MANDATE_MERCHANT_RE, clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    // Refund merchant: "credited towards refund from SWIGGY", "refund from Amazon"
    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && is_income
        && let Some(cand) = group1(&REFUND_MERCHANT_RE, clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    let mut used_fallback_merchant = false;
    if is_income {
        if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
            && let Some(cand) = fallback_merchant(clean).map(|g| clean_merchant(&g))
            && cand != "Unknown"
        {
            merchant = Some(cand);
            used_fallback_merchant = true;
        }
        if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
            && let Some(sender) = group1(&INCOME_SENDER_RE, clean)
        {
            let cand = clean_merchant(&sender);
            if cand.to_lowercase() != "you" && cand.to_lowercase() != "i" {
                merchant = Some(cand);
            }
        }
        if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
            && let Some(sender) = income_credited_by_merchant(clean)
        {
            let cand = clean_merchant(&sender);
            if cand.to_lowercase() != "you" && cand.to_lowercase() != "i" {
                merchant = Some(cand);
            }
        }
        if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
            && let Some(sender) = group1(&INCOME_MID_SENDER_RE, clean)
        {
            let cand = clean_merchant(&sender);
            if cand.to_lowercase() != "you" && cand.to_lowercase() != "i" {
                merchant = Some(cand);
            }
        }
    }

    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = group1(&CARD_UPI_MERCHANT_RE, clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = recipient_merchant(clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    // Direct payee without prepositions: "Transferred INR 500.00 Ramesh Kumar Ref 1234"
    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = direct_payee_merchant(clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    // Wallet credit: "credited to your Paytm wallet" → the wallet brand, not
    // the possessive phrase. Only when no real payee resolved yet.
    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = group1(&WALLET_MERCHANT_RE, clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
    }

    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
        && let Some(cand) = fallback_merchant(clean).map(|g| clean_merchant(&g))
        && cand != "Unknown"
    {
        merchant = Some(cand);
        used_fallback_merchant = true;
    }

    if merchant.as_deref().is_none_or(|m: &str| m == "Unknown") && is_income {
        if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
            && let Some(sender) = group1(&INCOME_SENDER_RE, clean)
        {
            let cand = clean_merchant(&sender);
            if cand.to_lowercase() != "you" && cand.to_lowercase() != "i" {
                merchant = Some(cand);
            }
        }
        if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
            && let Some(sender) = income_credited_by_merchant(clean)
        {
            let cand = clean_merchant(&sender);
            if cand.to_lowercase() != "you" && cand.to_lowercase() != "i" {
                merchant = Some(cand);
            }
        }
        if merchant.as_deref().is_none_or(|m: &str| m == "Unknown")
            && let Some(sender) = group1(&INCOME_MID_SENDER_RE, clean)
        {
            let cand = clean_merchant(&sender);
            if cand.to_lowercase() != "you" && cand.to_lowercase() != "i" {
                merchant = Some(cand);
            }
        }
    }
    let mut merchant = merchant.unwrap_or_else(|| "Unknown".to_string());
    // Pure-digit 8-10 digit merchant names are only kept for UPI/P2P alerts
    // (mobile/UPI-number payees), never for card terminal IDs after "done at".
    let is_upi_or_p2p = lower.contains("upi") || lower.contains("p2p") || lower.contains("vpa");
    if (8..=10).contains(&merchant.len())
        && merchant.bytes().all(|b| b.is_ascii_digit())
        && (!is_upi_or_p2p || lower.contains("done at"))
    {
        merchant = "Unknown".to_string();
    }
    if !is_income
        && is_match(&ATM_WITHDRAWAL_RE, clean)
        && (merchant == "Unknown" || merchant.to_lowercase().contains("atm"))
    {
        merchant = "ATM Cash Withdrawal".to_string();
    }

    // 4. UPI Ref / UTR extraction. A real ref contains at least one digit;
    // a bare channel word must not shadow a later ref, and junk words are
    // never emitted as `upi_ref`. Labelled refs are 8–32 chars.
    if upi_ref.is_none() {
        upi_ref = find_all(&UPI_REF_RE, clean).into_iter().find_map(|m| {
            let prefix = prefix_of(clean, m.start()).to_lowercase();
            if prefix.ends_with("refund ") || prefix.ends_with("refund\t") {
                return None;
            }
            let caps = UPI_REF_RE.captures(m.as_str())?;
            let value = caps.get(1)?.as_str();
            value
                .chars()
                .any(|c| c.is_ascii_digit())
                .then(|| value.to_string())
        });
    }
    if upi_ref.is_none() && (has_spend || has_receive) {
        for m in find_all(&UPI_REF_BARE_RE, clean) {
            let prefix = prefix_of(clean, m.start());
            if is_match(&ACCOUNT_PREFIX_RE, prefix) {
                continue;
            }
            let window_start = clean.floor_char_boundary(m.start().saturating_sub(30));
            // saturating_add keeps this panic-free even if the 16KB input cap
            // is ever lifted; min() clamps to a valid end boundary.
            let window_end = clean.ceil_char_boundary(m.end().saturating_add(30).min(clean.len()));
            let window = span_of(clean, window_start, window_end).to_lowercase();
            if window.contains("jiofixedvoice")
                || window.contains("fixedvoice")
                || window.contains("voice number")
                || window.contains("refund ref")
            {
                continue;
            }
            if !window.contains("ref")
                && !window.contains("utr")
                && !window.contains("upi")
                && !window.contains("txn")
            {
                continue;
            }
            upi_ref = Some(m.as_str().to_string());
            break;
        }
    }

    // 5. Balance extraction (e.g. "Avail Bal: Rs 10000"). The as-on-date
    // long form wins over BAL_RE (its digit gap would tag the date).
    let balance_paise = group1(&BAL_AS_ON_RE, clean)
        .or_else(|| group1(&BAL_RE, clean))
        .filter(|s| !s.is_empty())
        .and_then(|raw_bal| parse_amount_paise(Some(&raw_bal.replace(',', ""))));

    // 6. Account mask and bank name.
    let account_mask = group1(&ACCOUNT_MASK_RE, clean)
        .or_else(|| group1(&CARD_MASK_RE, clean))
        .or_else(|| group1(&BULLET_MASK_RE, clean));
    let bank_name = group1(&BANK_NAME_RE, clean);

    // 7. Forex note & payment method classification.
    let forex_note: Option<String> = if let Some(caps) = captures(&FOREIGN_CURRENCY_RE, clean) {
        group(&caps, 1).or_else(|| {
            let code = group(&caps, 2)?;
            let amt = group(&caps, 3)?;
            Some(format!("{code} {amt}"))
        })
    } else {
        None
    };

    let mut payment_method: Option<String> = None;
    let mut note: Option<String> = None;

    if let Some(sn) = spender_note {
        note = Some(sn);
        payment_method = Some("UPI_CIRCLE".to_string());
    } else if is_own_transfer {
        payment_method = Some("TRANSFER".to_string());
        // Mask roles bind to from/to clauses, never to text order; unclear
        // roles fall back to the CR anchored-prefix note and otherwise omit
        // the directional note instead of guessing. Extra distinct masks
        // can indicate multiple candidates for a leg.
        note = match (&transfer_from_mask, &transfer_to_mask) {
            (Some(from), Some(to)) if from != to => Some(format!("from {from} to {to}")),
            _ if distinct_masks.len() == 2 => transfer_note(clean),
            _ => None,
        };
    } else if !is_income && is_investment_wording(&lower) {
        // Investment wording outranks plain expense (and UPI/card channels);
        // loan repayments and incoming credits are already excluded.
        payment_method = Some("INVESTMENT".to_string());
    } else if let Some(fn_str) = forex_note {
        note = Some(fn_str);
        payment_method = Some("INTERNATIONAL_UPI".to_string());
    } else if lower.contains("credit line") {
        payment_method = Some("CREDIT_LINE".to_string());
    } else if lower.contains("upi circle") {
        payment_method = Some("UPI_CIRCLE".to_string());
    } else if lower.contains("upi lite") || lower.contains("upi lite x") {
        payment_method = Some("UPI_LITE".to_string());
    } else if (lower.contains("rupay")
        || lower.contains("credit card")
        || lower.contains(" cc ")
        || lower.contains(" cc.")
        || lower.ends_with(" cc"))
        && lower.contains("upi")
    {
        payment_method = Some("RUPAY_CC".to_string());
    } else if !is_income
        && lower.contains("credit card")
        && !lower.contains("bill")
        && (lower.contains("spent") || lower.contains("purchase") || lower.contains("charged"))
    {
        // Credit-card spend, typed apart from debit-card spend and from
        // paying the card bill out of a bank account.
        payment_method = Some("CREDIT_CARD".to_string());
    } else if !is_income
        && lower.contains("debit card")
        && (lower.contains("spent") || lower.contains("purchase"))
    {
        payment_method = Some("DEBIT_CARD".to_string());
    } else if lower.contains("credit card")
        || lower.contains("debit card")
        || lower.contains("rupay")
    {
        payment_method = Some("CARD".to_string());
    } else if lower.contains("upi") {
        payment_method = Some("UPI".to_string());
    }

    let needs_review = used_contextual_amount
        || used_fallback_merchant
        || (merchant == "Unknown" && account_mask.is_none() && balance_paise.is_none());
    // C4: bank narration truncated at the bank's cut boundary. Only the
    // narration source carries this signal; the 12–16 char band is where
    // bank-side cuts land ("Bihar School Exa"), and it stays info-only.
    let merchant_truncated_suspect =
        narration_merchant && (12..=20).contains(&merchant.chars().count());
    Some((
        ParsedPayment {
            amount_paise,
            merchant,
            is_income,
            upi_ref,
            balance_paise,
            account_mask,
            bank_name,
            // Corroboration (computed above): no merchant, no account/card mask
            // and no balance/limit figure = bare amount+verb guess, flagged for
            // review but still booked (rejection would lose real payments).
            needs_review,
            payment_method,
            note,
        },
        ParseSignals {
            contextual_amount: used_contextual_amount,
            fallback_merchant: used_fallback_merchant,
            emi_bounce_charge,
            direction_ambiguous: has_receive && has_spend,
            reversal_wording: lower.contains("reversed") || lower.contains("reversal"),
            merchant_truncated_suspect,
        },
    ))
}

/// Encodes a raw capture line for the inbox JSONL file.
pub fn encode_inbox_line(package: &str, text: &str, seen_at: &str) -> String {
    format!(
        "{{\"package\":\"{}\",\"text\":\"{}\",\"seenAt\":\"{}\"}}",
        esc(package),
        esc(text),
        esc(seen_at)
    )
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{08}' => o.push_str("\\b"),
            '\u{0C}' => o.push_str("\\f"),
            // JSON-legal raw, but U+2028/U+2029 are line terminators in
            // pre-ES2019 JS string literals and break naive JSONL/JS embeds.
            '\u{2028}' => o.push_str("\\u2028"),
            '\u{2029}' => o.push_str("\\u2029"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}
