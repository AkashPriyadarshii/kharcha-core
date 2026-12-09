//! Money-truth pack: G1 masked-fallback, G2 digit-ref, G5 hold veto,
//! G8 EMI bounce, G9 prospective refund, R1 debt-simplification overflow.
//! All SMS strings are synthetic shapes invented for this suite.

use kharcha_core::{DebtSettlement, parse_upi_notification, simplify_debts};

fn payment(text: &str) -> kharcha_core::ParsedPayment {
    parse_upi_notification(text).unwrap_or_else(|| panic!("expected payment: {text}"))
}

fn rejected(text: &str) {
    assert!(
        parse_upi_notification(text).is_none(),
        "must not book: {text}"
    );
}

// ── G1: masked-fallback gate ────────────────────────────────────────────────

#[test]
fn g1_foreign_spend_with_only_inr_limit_is_not_booked() {
    rejected("USD 11.80 spent at Toast Box on your Meridian Card. Avl Limit INR 1,79,589.00");
}

#[test]
fn g1_foreign_spend_with_inr_available_credit_limit_is_not_booked() {
    rejected(
        "SGD 28.50 spent at Bookshop on your card. Available Credit Limit INR 25,000. Ref 123456789012",
    );
}

#[test]
fn g1_foreign_spend_with_inr_balance_is_not_booked() {
    rejected("EUR 42.00 spent at Hotel. Available Balance INR 14,200. Ref 123456789012");
}

#[test]
fn g1_outstanding_first_books_the_spend_amount() {
    let p = payment(
        "Total Outstanding Rs 14,200. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn g1_outstanding_label_first_books_the_spend_amount() {
    let p = payment(
        "Outstanding Rs 4,500. INR 250 debited from A/c XX1234 to Fernkart. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 25000);
}

#[test]
fn g1_limit_first_still_books_the_spend_amount() {
    let p = payment(
        "Your available credit limit is Rs 85,000. Rs 1,200 was spent at Chai Point on Meridian Card ending 4410 on 12-Oct-26.",
    );
    assert_eq!(p.amount_paise, 120000);
}

#[test]
fn g1_balance_footer_after_spend_stays_green() {
    let p =
        payment("Rs 1,200 spent on Meridian Card ending 4410 at Chai Point. Avl Lmt: Rs 85,000.");
    assert_eq!(p.amount_paise, 120000);
}

// ── G2: digit-ref ───────────────────────────────────────────────────────────

#[test]
fn g2_via_upi_successful_does_not_shadow_real_ref() {
    let p = payment("Rs 1,200 paid to Fernkart via UPI successful Ref 123456789012");
    assert_eq!(p.upi_ref.as_deref(), Some("123456789012"));
}

#[test]
fn g2_junk_word_after_upi_yields_no_ref() {
    let p = payment("Rs 300 paid to Ramesh via UPI successful");
    assert_eq!(p.upi_ref, None);
}

#[test]
fn g2_junk_word_after_upi_does_not_override_real_later_ref() {
    let p = payment("Rs 450 paid to Bookshop via UPI successful Ref 998877665544");
    assert_eq!(p.upi_ref.as_deref(), Some("998877665544"));
}

#[test]
fn g2_junk_word_without_real_ref_yields_none() {
    let p = payment("Rs 750 paid to FitPro Gym using UPI successfully");
    assert_eq!(p.upi_ref, None);
}

#[test]
fn g2_real_digit_ref_is_kept() {
    let p = payment("Rs 999 paid to Bookshop on UPI. Ref 123456789012");
    assert_eq!(p.upi_ref.as_deref(), Some("123456789012"));
}

#[test]
fn g2_24_char_ref_is_kept_whole() {
    let p = payment("Rs 999 paid to Bookshop. Ref 123456789012345678901234");
    assert_eq!(p.upi_ref.as_deref(), Some("123456789012345678901234"));
}

#[test]
fn g2_two_refless_payments_do_not_share_junk_ref() {
    let a = payment("Rs 300 paid to Ramesh via UPI successful");
    let b = payment("Rs 350 paid to Meena via UPI successful");
    assert_eq!(a.upi_ref, None);
    assert_eq!(b.upi_ref, None);
    assert_ne!(a.upi_ref, Some("successful".to_string()));
}

// ── G5: hold veto ───────────────────────────────────────────────────────────

#[test]
fn g5_authorised_on_hold_pre_auth_is_not_booked() {
    rejected("Rs 500 authorised on hold pre-auth transaction on Meridian Card. Ref 123456789012");
}

#[test]
fn g5_authorised_purchase_alert_is_not_booked() {
    rejected("Rs 2,000 authorised purchase alert on Meridian Card at Bookshop. Ref 123456789012");
}

#[test]
fn g5_on_hold_spend_is_not_booked() {
    rejected(
        "Rs 1,200 authorised on your card at Chai Point. On hold, not settled. Ref 123456789012",
    );
}

#[test]
fn g5_pre_auth_awaiting_settlement_is_not_booked() {
    rejected(
        "Rs 750 pre-auth hold on Meridian Card at FitPro Gym. Awaiting settlement. Ref 123456789012",
    );
}

#[test]
fn g5_american_spelling_authorized_is_not_booked() {
    rejected("Rs 500 authorized purchase on Meridian Card at Bookshop. Ref 123456789012");
}

#[test]
fn g5_authorised_plus_spent_books() {
    let p = payment("Rs 500 authorised but spent at Fernkart on Meridian Card. Ref 123456789012");
    assert_eq!(p.amount_paise, 50000);
}

#[test]
fn g5_authorised_plus_debited_books() {
    let p = payment("Rs 500 authorised and debited at Fernkart on Meridian Card. Ref 123456789012");
    assert_eq!(p.amount_paise, 50000);
}

#[test]
fn g5_authorised_plus_charged_books() {
    let p = payment("Rs 500 authorised and charged at Fernkart on Meridian Card. Ref 123456789012");
    assert_eq!(p.amount_paise, 50000);
}

// ── G8: EMI bounce ──────────────────────────────────────────────────────────

#[test]
fn g8_emi_bounce_insufficient_funds_books_charge_not_emi() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account was not debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn g8_emi_bounce_mandate_problem_books_charge() {
    let p = payment(
        "EMI of Rs 5,000 was not debited due to mandate problem. Bounce charge of Rs 50 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 5000);
}

#[test]
fn g8_emi_bounce_insufficient_funds_charge_without_of() {
    let p = payment(
        "EMI of Rs 4,500 was not debited; insufficient funds charge Rs 30 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 3000);
}

#[test]
fn g8_emi_bounce_charge_wording_variant() {
    let p = payment(
        "EMI of Rs 750 was not debited due to insufficient funds. Recovery charge of Rs 25 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 2500);
}

#[test]
fn g8_emi_bounce_without_charge_is_not_booked() {
    rejected(
        "EMI of Rs 1,200 was not debited due to insufficient funds. Reason recorded. Ref 123456789012",
    );
}

#[test]
fn g8_emi_bounce_with_charge_word_but_no_charge_amount_is_not_booked() {
    rejected(
        "EMI of Rs 750 was not debited due to insufficient funds. No bounce charge debited. Ref 123456789012",
    );
}

#[test]
fn g8_genuine_emi_debited_towards_loan_repayment_books_full_emi() {
    let p = payment("EMI of Rs 21,400 debited towards loan repayment. Ref 123456789012");
    assert_eq!(p.amount_paise, 2140000);
}

#[test]
fn g8_genuine_emi_debited_towards_loan_repayment_reverse_wording() {
    let p = payment("Rs 21,400 EMI debited towards loan repayment. Ref 123456789012");
    assert_eq!(p.amount_paise, 2140000);
}

// ── G9: prospective refund ──────────────────────────────────────────────────

#[test]
fn g9_refund_processed_will_reflect_is_not_booked() {
    rejected("Refund of Rs 250 processed. Amount will reflect in 3-5 days. Ref 123456789012");
}

#[test]
fn g9_refund_processed_amount_will_reflect_is_not_booked() {
    rejected("Refund of Rs 250 processed amount will reflect in 3-5 days. Ref 123456789012");
}

#[test]
fn g9_refund_processed_will_be_credited_is_not_booked() {
    rejected("Refund of Rs 250 processed. Amount will be credited in 3-5 days. Ref 123456789012");
}

#[test]
fn g9_refund_processed_without_credit_anchor_is_not_booked() {
    rejected("Refund of Rs 250 processed. No credit yet. Ref 123456789012");
}

#[test]
fn g9_refund_processed_but_not_yet_credited_is_not_booked() {
    rejected("Refund of Rs 250 processed. Amount not yet credited. Ref 123456789012");
}

#[test]
fn g9_refund_processed_plus_credited_is_income() {
    let p =
        payment("Refund of Rs 250 processed. Amount credited to your account. Ref 123456789012");
    assert_eq!(p.amount_paise, 25000);
    assert!(p.is_income);
}

#[test]
fn g9_refund_processed_plus_credited_amount_is_income() {
    let p = payment("Refund processed. Rs 250 credited to your A/c XX1234. Ref 123456789012");
    assert_eq!(p.amount_paise, 25000);
    assert!(p.is_income);
}

#[test]
fn g9_refund_processed_plus_deposited_to_account_is_income() {
    let p =
        payment("Refund of Rs 250 processed. Amount deposited into your account. Ref 123456789012");
    assert_eq!(p.amount_paise, 25000);
    assert!(p.is_income);
}

#[test]
fn g9_refund_initiated_is_not_booked() {
    rejected("Refund of Rs 250 initiated. Ref 123456789012");
}

// ── R1: simplify_debts checked arithmetic ───────────────────────────────────

fn named(names: &[&str], balances: &[i64]) -> Vec<(String, i64)> {
    names
        .iter()
        .zip(balances.iter().copied())
        .map(|(n, b)| ((*n).to_string(), b))
        .collect()
}

fn total_sum(balances: &[(String, i64)]) -> i128 {
    balances.iter().map(|(_, b)| i128::from(*b)).sum()
}

#[test]
fn r1_empty_and_zero_entries() {
    assert!(simplify_debts(&[]).is_empty());
    let zeros = named(&["A", "B"], &[0, 0]);
    assert!(simplify_debts(&zeros).is_empty());
}

#[test]
fn r1_i64_min_single_entry_returns_empty() {
    let balances = named(&["A"], &[i64::MIN]);
    assert!(simplify_debts(&balances).is_empty());
}

#[test]
fn r1_i64_min_max_one_returns_empty_no_panic() {
    let balances = named(&["A", "B", "C"], &[i64::MIN, i64::MAX, 1]);
    assert!(simplify_debts(&balances).is_empty());
}

#[test]
fn r1_i64_max_max_min_two_returns_empty_no_panic() {
    let balances = named(&["A", "B", "C", "D"], &[i64::MAX, i64::MAX, i64::MIN, 2]);
    assert!(simplify_debts(&balances).is_empty());
}

#[test]
fn r1_sum_overflow_positive_returns_empty_no_panic() {
    let balances = named(&["A", "B"], &[i64::MAX, i64::MAX]);
    assert!(simplify_debts(&balances).is_empty());
}

#[test]
fn r1_sum_overflow_negative_returns_empty_no_panic() {
    let balances = named(&["A", "B"], &[i64::MIN, i64::MIN]);
    assert!(simplify_debts(&balances).is_empty());
}

#[test]
fn r1_i64_min_plus_one_and_max_conserve_without_negation_overflow() {
    let balances = named(&["A", "B"], &[i64::MIN + 1, i64::MAX]);
    let out = simplify_debts(&balances);
    assert_eq!(total_sum(&balances), 0);
    let mut reconciled: std::collections::HashMap<String, i128> = std::collections::HashMap::new();
    for s in &out {
        assert!(s.amount_paise > 0, "positive settlements only: {s:?}");
        *reconciled.entry(s.debtor.clone()).or_insert(0) -= i128::from(s.amount_paise);
        *reconciled.entry(s.creditor.clone()).or_insert(0) += i128::from(s.amount_paise);
    }
    assert_eq!(reconciled.get("A"), Some(&-i128::from(i64::MAX)));
    assert_eq!(reconciled.get("B"), Some(&i128::from(i64::MAX)));
}

#[test]
fn r1_i64_max_creditor_and_debtor_conserve() {
    let balances = named(&["A", "B"], &[i64::MAX, -i64::MAX]);
    let out = simplify_debts(&balances);
    assert_eq!(
        out,
        vec![DebtSettlement {
            debtor: "B".to_string(),
            creditor: "A".to_string(),
            amount_paise: i64::MAX,
        }]
    );
}

#[test]
fn r1_nonzero_sum_returns_empty_no_panic() {
    let balances = named(&["A", "B"], &[i64::MAX, 1]);
    assert!(simplify_debts(&balances).is_empty());
}

#[test]
fn r1_negative_and_positive_normal_conservation() {
    let balances = named(&["A", "B", "C"], &[-1000, 500, 500]);
    let out = simplify_debts(&balances);
    assert_eq!(total_sum(&balances), 0);
    let mut reconciled: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    for s in &out {
        *reconciled.entry(s.debtor.clone()).or_insert(0) -= s.amount_paise;
        *reconciled.entry(s.creditor.clone()).or_insert(0) += s.amount_paise;
    }
    assert_eq!(reconciled.get("A"), Some(&-1000));
    assert_eq!(reconciled.get("B"), Some(&500));
    assert_eq!(reconciled.get("C"), Some(&500));
}

#[test]
fn r1_non_zero_sum_returns_empty() {
    let balances = named(&["A", "B"], &[-1000, 500]);
    assert!(simplify_debts(&balances).is_empty());
}
