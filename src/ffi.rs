//! FFI surface (uniffi → Kotlin/JVM first, Swift/Python later).
//! Core modules stay FFI-agnostic (lifetimes, slices, &str); every exported
//! fn takes/returns owned types only. New API? Wrap it here, never in core.
//!
//! Input caps (v1.0.7 C5): every String param is capped at the parse-body
//! pattern (`MAX_BODY_BYTES` = 16 KB) and every Vec at `MAX_BATCH_ITEMS`
//! (10k). Oversize input is REJECTED with the export's fail-closed empty
//! value (None / empty / false / `"untrusted"` / Skip) — never a panic,
//! never a scan of megabytes. Signatures are unchanged (no Result
//! exports), matching the existing Option/empty failure mode.
//!
//! Panic-path audit (C5): the only `expect`/`unwrap` sites reachable from
//! input are compile-time-constant static regexes (`expect("static
//! pattern")` in parser/non_transaction — a bad edit fails first-touch in
//! tests, patterns are code, not input), `amount.get(0).expect("whole
//! match")` (group 0 always present on a regex match), and guarded
//! indexing (`windows(2)`, len-checked `parts[]`/`last()`). Left as-is by
//! design; caps above bound allocation before any of them run.

use crate::{
    CaptureDecision, ExistingRow, ParsedTransaction, RecurringInput, RecurringSubscription, Rule,
    RuleMatch, SmartRule, TxRow,
    categorize::categorize as categorize_core,
    categorize::normalize_merchant,
    dedupe::{
        CaptureCandidate, decide_capture as decide_capture_core,
        decide_capture_batch as decide_capture_batch_core,
        dedupe_window_ms as dedupe_window_ms_core,
    },
    engine,
    filter::TransactionFilter,
    money::parse_amount_paise,
    non_transaction::is_non_transaction,
    parser::encode_inbox_line as encode_inbox_line_core,
    split::{DebtSettlement, simplify_debts as simplify_debts_core, split_bill_paisa},
};

/// One balance input entry for offline debt simplification.
#[derive(Debug, Clone, uniffi::Record)]
pub struct BalanceInput {
    pub name: String,
    pub net_balance_paise: i64,
}

/// C5 caps, reusing the parse-body authorities (single source in engine).
const MAX_TEXT_BYTES: usize = engine::MAX_BODY_BYTES;
const MAX_VEC_ITEMS: usize = engine::MAX_BATCH_ITEMS;

fn text_ok(s: &str) -> bool {
    s.len() <= MAX_TEXT_BYTES
}

fn vec_ok<T>(v: &[T]) -> bool {
    v.len() <= MAX_VEC_ITEMS
}

/// One batch-drain item (uniffi has no tuples).
#[derive(Debug, Clone, uniffi::Record)]
pub struct CaptureInput {
    pub body: String,
    pub sender: String,
    pub timestamp_ms: i64,
}

#[uniffi::export]
pub fn parse_capture(
    sms_body: String,
    sender: String,
    timestamp_ms: i64,
) -> Option<ParsedTransaction> {
    engine::parse(&sms_body, &sender, timestamp_ms)
}

/// Structured outcome for one capture (K2-2): closed kind + confidence +
/// reason codes + optional evidence snippet. `payment` matches
/// `parse_capture` exactly; the legacy exports stay behavior-identical.
#[uniffi::export]
pub fn parse_capture_outcome(
    sms_body: String,
    sender: String,
    timestamp_ms: i64,
) -> crate::outcome::ParseOutcome {
    crate::outcome::parse_outcome(&sms_body, &sender, timestamp_ms)
}

/// Batch structured outcomes (v1.0.7 C7, additive): same per-item
/// semantics as `parse_capture_outcome` — closed kinds incl. `card_bill`,
/// confidence, reason codes — in one call for drain loops. Count-capped
/// like `parse_captures` (tail past `MAX_BATCH_ITEMS` is
/// `non_financial`/`oversize`, order and length preserved).
#[uniffi::export]
pub fn parse_capture_outcomes(items: Vec<CaptureInput>) -> Vec<crate::outcome::ParseOutcome> {
    let batch: Vec<(&str, &str, i64)> = items
        .iter()
        .map(|i| (i.body.as_str(), i.sender.as_str(), i.timestamp_ms))
        .collect();
    crate::outcome::parse_outcomes_batch(&batch)
}

// Deprecated (comment only, binding kept): `parse_captures` loses
// kind/confidence — `Vec<Option<ParsedTransaction>>` cannot express
// card_bill/upcoming/financial_unparsed — and has zero app callers.
// Use `parse_capture_outcomes` for new drain code.
#[uniffi::export]
pub fn parse_captures(items: Vec<CaptureInput>) -> Vec<Option<ParsedTransaction>> {
    // Route through engine::parse_batch, not a bare map (audit): the batch
    // clamps at MAX_BATCH_ITEMS so a hostile 1M-item drain can't map unbounded
    // Vec × 16KB bodies into an OOM; tail items come back None, order kept.
    let batch: Vec<(&str, &str, i64)> = items
        .iter()
        .map(|i| (i.body.as_str(), i.sender.as_str(), i.timestamp_ms))
        .collect();
    engine::parse_batch(&batch)
}

#[uniffi::export]
pub fn dedupe_window_ms() -> i64 {
    dedupe_window_ms_core()
}

#[uniffi::export]
pub fn check_capture_batch(
    candidates: Vec<CaptureCandidate>,
    existing: Vec<ExistingRow>,
) -> Vec<CaptureDecision> {
    if !vec_ok(&candidates) {
        return Vec::new();
    }
    if !vec_ok(&existing)
        || candidates
            .iter()
            .any(|c| c.upi_ref.as_deref().is_some_and(|r| !text_ok(r)))
        || existing
            .iter()
            .any(|r| r.upi_ref.as_deref().is_some_and(|u| !text_ok(u)))
    {
        return vec![
            CaptureDecision::Skip {
                backfill_ref: false,
            };
            candidates.len()
        ];
    }
    decide_capture_batch_core(&candidates, &existing)
}

#[uniffi::export]
pub fn check_capture(
    candidate_ref: Option<String>,
    amount_paise: i64,
    is_income: bool,
    txn_ms: i64,
    candidate_hash: Option<u64>,
    existing: Vec<ExistingRow>,
) -> CaptureDecision {
    // C5 fail-closed: oversize candidate/existing never inserts (a flooded
    // existing list must not bypass dedupe by forcing Insert).
    if candidate_ref.as_deref().is_some_and(|r| !text_ok(r))
        || !vec_ok(&existing)
        || existing
            .iter()
            .any(|r| r.upi_ref.as_deref().is_some_and(|u| !text_ok(u)))
    {
        return CaptureDecision::Skip {
            backfill_ref: false,
        };
    }
    decide_capture_core(
        candidate_ref.as_deref(),
        amount_paise,
        is_income,
        txn_ms,
        candidate_hash,
        &existing,
    )
}

#[uniffi::export]
pub fn categorize_merchant(merchant: String, rules: Vec<Rule>) -> Option<Rule> {
    if !text_ok(&merchant)
        || !vec_ok(&rules)
        || rules
            .iter()
            .any(|r| !text_ok(&r.pattern) || !text_ok(&r.rule_type))
    {
        return None;
    }
    categorize_core(&merchant, &rules).cloned()
}

#[uniffi::export]
pub fn normalize_merchant_text(raw: String) -> String {
    if !text_ok(&raw) {
        return String::new();
    }
    normalize_merchant(&raw)
}

#[uniffi::export]
pub fn is_placeholder_merchant(merchant: String) -> bool {
    text_ok(&merchant) && crate::categorize::is_placeholder_merchant(&merchant)
}

#[uniffi::export]
pub fn split_bill(total_paise: i64, count: u64) -> Vec<i64> {
    // Audit: try_from can't truncate — absurd counts funnel into the 10k
    // clamp in split_bill_paisa and come back empty (see INTEGRATION.md).
    split_bill_paisa(total_paise, usize::try_from(count).unwrap_or(usize::MAX))
}

#[uniffi::export]
pub fn simplify_debts(balances: Vec<BalanceInput>) -> Vec<DebtSettlement> {
    // C5: the core loop is O(n^2 log n); cap before it ever runs.
    if !vec_ok(&balances) || balances.iter().any(|b| !text_ok(&b.name)) {
        return Vec::new();
    }
    let input: Vec<(String, i64)> = balances
        .into_iter()
        .map(|b| (b.name, b.net_balance_paise))
        .collect();
    simplify_debts_core(&input)
}

#[uniffi::export]
pub fn max_body_bytes() -> u64 {
    engine::MAX_BODY_BYTES as u64
}

#[uniffi::export]
pub fn max_batch_items() -> u64 {
    engine::MAX_BATCH_ITEMS as u64
}

#[uniffi::export]
pub fn is_promotional_dlt_sender(sender: String) -> bool {
    text_ok(&sender) && crate::dlt::is_promotional_sender(&sender)
}

#[uniffi::export]
pub fn is_known_bank_sender(sender: String) -> bool {
    text_ok(&sender) && crate::dlt::is_known_bank_sender(&sender)
}

/// Booking-authority class for a sender: `"bank"`, `"commercial"` or
/// `"untrusted"`. Kotlin applies the gate before insert; an absent/blank
/// sender is returned as `"untrusted"` by core and treated as skip there.
#[uniffi::export]
pub fn sender_trust_class(sender: String) -> String {
    if !text_ok(&sender) {
        return "untrusted".to_string();
    }
    crate::dlt::sender_trust_class(&sender).to_string()
}

#[uniffi::export]
pub fn sender_trust_class_v2(sender: String) -> crate::dlt::SenderTrust {
    if !text_ok(&sender) {
        return crate::dlt::SenderTrust::Untrusted;
    }
    crate::dlt::sender_trust_class_v2(&sender)
}

#[uniffi::export]
pub fn canonical_sender_key(sender: String) -> String {
    if !text_ok(&sender) {
        return String::new();
    }
    crate::dlt::canonical_sender_key(&sender)
}

#[uniffi::export]
pub fn notification_source(package: String) -> Option<crate::dlt::NotificationSource> {
    if !text_ok(&package) {
        return None;
    }
    crate::dlt::notification_source(&package)
}

#[uniffi::export]
pub fn contains_otp(text: String) -> bool {
    if !text_ok(&text) {
        return false;
    }
    crate::dlt::contains_otp(&text)
}

#[uniffi::export]
pub fn detect_currency(text: String) -> String {
    if !text_ok(&text) {
        return "INR".to_string();
    }
    crate::currency::detect_currency(&text).to_string()
}

#[uniffi::export]
pub fn detect_fx_pair(text: String) -> Option<Vec<String>> {
    if !text_ok(&text) {
        return None;
    }
    crate::currency::detect_fx_pair(&text).map(|(a, b)| vec![a.to_string(), b.to_string()])
}

#[uniffi::export]
pub fn minor_unit_decimals(currency: String) -> u8 {
    if !text_ok(&currency) {
        return 2;
    }
    crate::currency::minor_unit_decimals(&currency)
}

#[uniffi::export]
pub fn parse_capture_outcome_v2(
    input: crate::outcome::CaptureInputV2,
) -> crate::outcome::ParseOutcome {
    let channel_ok = match &input.channel {
        crate::outcome::CaptureChannel::Notification {
            package,
            title,
            big_text,
        } => text_ok(package) && text_ok(title) && text_ok(big_text),
        crate::outcome::CaptureChannel::Email { from, subject } => {
            text_ok(from) && text_ok(subject)
        }
        _ => true,
    };
    if !text_ok(&input.body) || !text_ok(&input.sender) || !channel_ok {
        return crate::outcome::ParseOutcome {
            kind: "non_financial".to_string(),
            payment: None,
            card_bill: None,
            confidence: 1.0,
            review_reasons: vec!["oversize".to_string()],
            info_reasons: vec![],
            evidence_snippet: None,
        };
    }
    crate::outcome::parse_outcome_v2(&input)
}

#[uniffi::export]
pub fn apply_smart_rules(merchant: String, rules: Vec<SmartRule>) -> Option<RuleMatch> {
    fn opt_ok(s: &Option<String>) -> bool {
        s.as_deref().is_none_or(text_ok)
    }
    fn rule_ok(r: &SmartRule) -> bool {
        let cond_ok = match &r.condition {
            crate::RuleCondition::Contains { text } | crate::RuleCondition::Exact { text } => {
                text_ok(text)
            }
            crate::RuleCondition::StartsWith { prefix } => text_ok(prefix),
        };
        text_ok(&r.id) && cond_ok && opt_ok(&r.category) && opt_ok(&r.normalized_merchant)
    }
    if !text_ok(&merchant) || !vec_ok(&rules) || rules.iter().any(|r| !rule_ok(r)) {
        return None;
    }
    crate::rules::apply_smart_rules(&merchant, &rules)
}

#[uniffi::export]
pub fn builtin_smart_rules() -> Vec<SmartRule> {
    crate::rules::builtin_smart_rules()
}

#[uniffi::export]
pub fn evaluate_user_rules(
    rules: Vec<crate::rules::UserRule>,
    tx: crate::rules::RuleTx,
) -> Option<crate::rules::UserRuleMatch> {
    if !vec_ok(&rules)
        || !text_ok(&tx.merchant)
        || !text_ok(&tx.payment_method)
        || !text_ok(&tx.sender)
        || tx.note.as_deref().is_some_and(|n| !text_ok(n))
        || !text_ok(&tx.category)
        || tx.bank.as_deref().is_some_and(|b| !text_ok(b))
        || tx.mask.as_deref().is_some_and(|m| !text_ok(m))
    {
        return None;
    }
    crate::rules::evaluate_user_rules(&rules, &tx)
}

#[uniffi::export]
pub fn detect_recurring_subscriptions(txns: Vec<RecurringInput>) -> Vec<RecurringSubscription> {
    if !vec_ok(&txns) || txns.iter().any(|t| !text_ok(&t.merchant)) {
        return Vec::new();
    }
    crate::recurring::detect_recurring(&txns)
}

#[uniffi::export]
pub fn parse_amount(text: Option<String>) -> Option<i64> {
    if text.as_deref().is_some_and(|t| !text_ok(t)) {
        return None;
    }
    parse_amount_paise(text.as_deref())
}

#[uniffi::export]
pub fn is_spam(text: String) -> bool {
    // Fail-closed: oversize text is spam, not scanned.
    !text_ok(&text) || is_non_transaction(&text)
}

#[uniffi::export]
pub fn apply_filter(f: TransactionFilter, rows: Vec<TxRow>) -> Vec<TxRow> {
    fn opt_ok(s: &Option<String>) -> bool {
        s.as_deref().is_none_or(text_ok)
    }
    if !text_ok(&f.query)
        || !opt_ok(&f.merchant)
        || !opt_ok(&f.payment_method)
        || !vec_ok(&rows)
        || rows.iter().any(|r| {
            !text_ok(&r.merchant)
                || !text_ok(&r.payment_method)
                || !opt_ok(&r.note)
                || !opt_ok(&r.upi_ref)
        })
    {
        return Vec::new();
    }
    f.apply(&rows).into_iter().cloned().collect()
}

#[uniffi::export]
pub fn encode_inbox_line(package: String, text: String, seen_at: String) -> String {
    if !text_ok(&package) || !text_ok(&text) || !text_ok(&seen_at) {
        return String::new();
    }
    encode_inbox_line_core(&package, &text, &seen_at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_sender_trust_classes() {
        // Bank: exact known DLT/bare bank codes.
        assert_eq!(sender_trust_class("AD-HDFCBK-S".into()), "bank");
        assert_eq!(sender_trust_class("hdfcbk".into()), "bank");
        // Commercial: other alphabetic senders (transactional DLT + apps).
        assert_eq!(sender_trust_class("AD-BLUEKART-T".into()), "commercial");
        assert_eq!(sender_trust_class("com.example.pay".into()), "commercial");
        // Untrusted: promo headers, personal/purely numeric and absent senders.
        assert_eq!(sender_trust_class("AD-BLUEKART-P".into()), "untrusted");
        assert_eq!(sender_trust_class("+919876543210".into()), "untrusted");
        assert_eq!(sender_trust_class("9876543210".into()), "untrusted");
        assert_eq!(sender_trust_class("".into()), "untrusted");
    }

    #[test]
    fn ffi_round_trips() {
        let t = parse_capture(
            "₹450 paid to Swiggy using UPI UPI Ref 123456789012".into(),
            "hdfcbk".into(),
            1,
        )
        .unwrap();
        assert_eq!(t.payment.merchant, "Swiggy");
        assert_eq!(t.sender, "HDFCBK");
        assert_eq!(parse_captures(vec![]).len(), 0);
        // Audit: prove uniffi nesting support, not just delegation.
        let mixed = parse_captures(vec![
            CaptureInput {
                body: "₹450 paid to Swiggy".into(),
                sender: "gpay".into(),
                timestamp_ms: 1,
            },
            CaptureInput {
                body: "just saying hi".into(),
                sender: "friend".into(),
                timestamp_ms: 2,
            },
        ]);
        assert_eq!(mixed.len(), 2);
        assert!(mixed[0].is_some() && mixed[1].is_none()); // Vec<Option<Record>>
        assert_eq!(split_bill(100, 3), vec![34, 33, 33]);
        assert_eq!(max_body_bytes(), 16384);
        assert_eq!(max_batch_items(), 10000);
        assert_eq!(parse_amount(Some("2.345".into())), Some(235));
        assert!(is_spam("OTP is 123456. Do not share with anyone.".into()));
        assert!(!is_spam("₹450 paid to Swiggy".into()));
        for otp_sms in [
            "OTP for Rs 4,999 at Amazon is 123456",
            "Your One-Time Password for txn of Rs 4,999 at Amazon is 123456.",
            "123456 is your one-time passcode for payment of Rs 2,500 at Flipkart.",
            "OTP123456 is for your purchase of Rs 999 at Myntra.",
            "Your code is 482910 for payment of Rs 1,299 at Swiggy.",
        ] {
            assert!(
                parse_capture(otp_sms.into(), "AD-HDFCBK-T".into(), 1).is_none(),
                "OTP leaked through parse_capture: {otp_sms}"
            );
        }
        let rules = vec![Rule::new("swiggy", "builtin", 1)];
        assert_eq!(
            categorize_merchant("Swiggy dinner".into(), rules.clone())
                .unwrap()
                .category_id,
            Some(1)
        );
        assert!(categorize_merchant("zzz".into(), rules).is_none()); // Option<Record> None-case
        assert_eq!(normalize_merchant_text("ZOMATO-UB".into()), "zomato ub");
        assert!(
            encode_inbox_line("p".into(), "t".into(), "s".into()).contains("\"package\":\"p\"")
        );
        let rows = vec![TxRow {
            id: 1,
            amount_paise: 10000,
            merchant: "Zomato".into(),
            category_id: Some(1),
            payment_method: "upi".into(),
            is_income: false,
            txn_ms: 5,
            note: None,
            upi_ref: None,
        }];
        let f = TransactionFilter {
            query: "zom".into(),
            ..Default::default()
        };
        assert_eq!(apply_filter(f, rows).len(), 1);
        assert!(is_promotional_dlt_sender("VM-PROMO-P".into()));
        assert!(is_known_bank_sender("VM-HDFCBK-T".into()));
        assert!(!is_known_bank_sender("RANDOM".into()));
        assert_eq!(
            check_capture(Some("ABC12345".into()), 45000, false, 2000, Some(7), vec![]),
            CaptureDecision::Insert
        );
        // Enum-with-fields variant across the boundary.
        let live = vec![ExistingRow {
            upi_ref: Some("ABC12345".into()),
            amount_paise: 45000,
            is_income: false,
            txn_ms: 1000,
            is_deleted: false,
            content_hash: None,
        }];
        assert_eq!(
            check_capture(Some("ABC12345".into()), 45000, false, 2000, Some(7), live),
            CaptureDecision::Skip {
                backfill_ref: false
            }
        );
    }

    #[test]
    fn ffi_canonical_sender_key_and_placeholder_merchant() {
        assert_eq!(canonical_sender_key("AD-HDFCBK-S".into()), "HDFCBK");
        assert_eq!(canonical_sender_key("  jx-icicib-t ".into()), "ICICIB");
        assert_eq!(canonical_sender_key("hdfcbk".into()), "HDFCBK");
        assert_eq!(
            canonical_sender_key("com.google.android.apps.nbu.paisa.user".into()),
            "COM.GOOGLE.ANDROID.APPS.NBU.PAISA.USER"
        );
        assert_eq!(canonical_sender_key("".into()), "");
        assert_eq!(canonical_sender_key("A".repeat(MAX_TEXT_BYTES + 1)), "");

        assert!(is_placeholder_merchant("".into()));
        assert!(is_placeholder_merchant("Unknown".into()));
        assert!(is_placeholder_merchant(" UPI ".into()));
        assert!(is_placeholder_merchant("N/A".into()));
        assert!(is_placeholder_merchant("self-transfer".into()));
        assert!(!is_placeholder_merchant("Swiggy".into()));
        assert!(!is_placeholder_merchant("Zomato".into()));
        assert!(!is_placeholder_merchant("a".repeat(MAX_TEXT_BYTES + 1)));
    }

    #[test]
    fn ffi_evaluate_user_rules_category_bank_mask_and_oversize_guards() {
        use crate::rules::{
            RuleField, RuleOp, RuleTx, RuleValue, UserAction, UserCondition, UserRule,
        };

        let tx = RuleTx {
            merchant: "Swiggy".into(),
            amount_paise: 25_000,
            is_income: false,
            payment_method: "UPI".into(),
            sender: "AD-HDFCBK-S".into(),
            note: None,
            category: "Food".into(),
            bank: Some("HDFC".into()),
            mask: Some("XX1234".into()),
        };

        let rules = vec![UserRule {
            id: "r_cbm".into(),
            priority: 1,
            created_at_ms: 100,
            enabled: true,
            conditions: vec![
                UserCondition {
                    field: RuleField::Category,
                    op: RuleOp::Eq,
                    value: RuleValue::Text {
                        value: "food".into(),
                    },
                    connector: None,
                },
                UserCondition {
                    field: RuleField::Bank,
                    op: RuleOp::Eq,
                    value: RuleValue::Text {
                        value: "hdfc".into(),
                    },
                    connector: None,
                },
                UserCondition {
                    field: RuleField::Mask,
                    op: RuleOp::Contains,
                    value: RuleValue::Text {
                        value: "1234".into(),
                    },
                    connector: None,
                },
            ],
            actions: vec![UserAction::BlockSave],
        }];

        assert_eq!(
            evaluate_user_rules(rules.clone(), tx.clone())
                .unwrap()
                .rule_id,
            "r_cbm"
        );

        let mut none_bank = tx.clone();
        none_bank.bank = None;
        assert!(evaluate_user_rules(rules.clone(), none_bank).is_none());

        let big = "x".repeat(MAX_TEXT_BYTES + 1);
        let mut bad_cat = tx.clone();
        bad_cat.category = big.clone();
        assert!(evaluate_user_rules(rules.clone(), bad_cat).is_none());

        let mut bad_bank = tx.clone();
        bad_bank.bank = Some(big.clone());
        assert!(evaluate_user_rules(rules.clone(), bad_bank).is_none());

        let mut bad_mask = tx;
        bad_mask.mask = Some(big);
        assert!(evaluate_user_rules(rules, bad_mask).is_none());
    }
}
