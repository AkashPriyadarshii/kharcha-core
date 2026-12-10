//! FFI surface (uniffi → Kotlin/JVM first, Swift/Python later).
//! Core modules stay FFI-agnostic (lifetimes, slices, &str); every exported
//! fn takes/returns owned types only. New API? Wrap it here, never in core.

use crate::{
    CaptureDecision, ExistingRow, ParsedTransaction, RecurringInput, RecurringSubscription, Rule,
    RuleMatch, SmartRule, TxRow,
    categorize::categorize as categorize_core,
    categorize::normalize_merchant,
    dedupe::decide_capture as decide_capture_core,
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
pub fn check_capture(
    candidate_ref: Option<String>,
    amount_paise: i64,
    is_income: bool,
    txn_ms: i64,
    candidate_hash: Option<u64>,
    existing: Vec<ExistingRow>,
) -> CaptureDecision {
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
    categorize_core(&merchant, &rules).cloned()
}

#[uniffi::export]
pub fn normalize_merchant_text(raw: String) -> String {
    normalize_merchant(&raw)
}

#[uniffi::export]
pub fn split_bill(total_paise: i64, count: u64) -> Vec<i64> {
    // Audit: try_from can't truncate — absurd counts funnel into the 10k
    // clamp in split_bill_paisa and come back empty (see INTEGRATION.md).
    split_bill_paisa(total_paise, usize::try_from(count).unwrap_or(usize::MAX))
}

#[uniffi::export]
pub fn simplify_debts(balances: Vec<BalanceInput>) -> Vec<DebtSettlement> {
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
    crate::dlt::is_promotional_sender(&sender)
}

#[uniffi::export]
pub fn is_known_bank_sender(sender: String) -> bool {
    crate::dlt::is_known_bank_sender(&sender)
}

/// Booking-authority class for a sender: `"bank"`, `"commercial"` or
/// `"untrusted"`. Kotlin applies the gate before insert; an absent/blank
/// sender is returned as `"untrusted"` by core and treated as skip there.
#[uniffi::export]
pub fn sender_trust_class(sender: String) -> String {
    crate::dlt::sender_trust_class(&sender).to_string()
}

#[uniffi::export]
pub fn apply_smart_rules(merchant: String, rules: Vec<SmartRule>) -> Option<RuleMatch> {
    crate::rules::apply_smart_rules(&merchant, &rules)
}

#[uniffi::export]
pub fn detect_recurring_subscriptions(txns: Vec<RecurringInput>) -> Vec<RecurringSubscription> {
    crate::recurring::detect_recurring(&txns)
}

#[uniffi::export]
pub fn parse_amount(text: Option<String>) -> Option<i64> {
    parse_amount_paise(text.as_deref())
}

#[uniffi::export]
pub fn is_spam(text: String) -> bool {
    is_non_transaction(&text)
}

#[uniffi::export]
pub fn apply_filter(f: TransactionFilter, rows: Vec<TxRow>) -> Vec<TxRow> {
    f.apply(&rows).into_iter().cloned().collect()
}

#[uniffi::export]
pub fn encode_inbox_line(package: String, text: String, seen_at: String) -> String {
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
}
