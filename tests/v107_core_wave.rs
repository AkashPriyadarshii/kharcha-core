//! v1.0.7 Wave Core corpus: JioAutoPay direction (C1), staged signals
//! (C2), booking-gate hardening (C3), corpus gaps (C4), FFI caps (C5),
//! lazy lowercase (C6), batch outcomes (C7).
//! All SMS strings below are synthetic reconstructions; no real SMS data.

use kharcha_core::{parse, parse_outcome, parse_upi_notification};

// ---- C1: credited-to-merchant/biller must not book as income ----------

#[test]
fn jio_autopay_pair_debit_leg_books_expense_credited_leg_not_income() {
    // Debit leg (bank SMS): books expense.
    let debit = parse(
        "Rs.931.51 debited from A/c XX1234 towards MYJIO. Ref 123456789099",
        "AD-SBIINB-S",
        1_700_000_000_000,
    )
    .expect("debit leg books");
    assert_eq!(debit.payment.amount_paise, 93_151);
    assert!(!debit.payment.is_income);

    // Credited-to-biller leg (UPI AutoPay completion wording, no spend
    // verb, non-account target): must NOT book as income.
    let leg = parse_upi_notification(
        "Rs931.51 credited to JioAutoPay. AutoPay successful. Ref 123456789012",
    )
    .expect("credited-to-biller leg still parses as a spend-side capture");
    assert_eq!(leg.amount_paise, 93_151);
    assert!(!leg.is_income, "credited to <biller> is not user income");

    let outcome = parse_outcome(
        "Rs931.51 credited to JioAutoPay. AutoPay successful. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(outcome.kind, "debit");
}

#[test]
fn genuine_refund_to_account_still_books_income() {
    // Negative case: refund wording + account target credit for real.
    for sms in [
        "Rs931.51 refund credited to your account from Jio. Ref 123456789012",
        "Rs 931.51 refunded to your A/c XX1234. Ref 123456789012",
        "INR 450.00 credited to Credit Card XX9900 on 20-Sep-26 towards refund from SWIGGY. Avail Lmt: INR 1,12,750.00.",
    ] {
        let p = parse_upi_notification(sms)
            .unwrap_or_else(|| panic!("expected booking: {sms}"));
        assert!(p.is_income, "genuine refund must stay income: {sms}");
    }
}

#[test]
fn credited_to_wallet_and_to_you_still_book_income() {
    // Account-ish targets stay income (existing corpus shapes).
    let wallet =
        parse_upi_notification("Cashback of ₹50 credited to your Paytm wallet").unwrap();
    assert!(wallet.is_income);

    let to_you = parse_upi_notification("Rs 500 credited to you by Meena Kapoor. Ref 123456789012")
        .unwrap_or_else(|| panic!("expected booking"));
    assert!(to_you.is_income);

    // Deposited to a named bank (bullet mask) is the user's own account.
    let bank = parse_upi_notification(
        "₹2,500.00 received from Anita Roy. Deposited to Axis Bank ••••4321",
    )
    .unwrap_or_else(|| panic!("expected booking"));
    assert!(bank.is_income);
}

#[test]
fn credited_to_biller_with_payment_word_is_not_income() {
    let p = parse_upi_notification(
        "Rs 499 credited to FitPro Gym. Payment successful. Ref 123456789012",
    )
    .unwrap_or_else(|| panic!("expected booking"));
    assert_eq!(p.amount_paise, 49_900);
    assert!(!p.is_income);
}

// ---- C2: staged signals (info-only, no new kind, compat invariant) -----

#[test]
fn reversal_completed_credit_carries_reversal_info_reason() {
    let o = parse_outcome(
        "Rs 5000 reversed to your account. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "credit");
    assert!(o.info_reasons.contains(&"reversal".to_string()), "{o:?}");
    assert!(!o.review_reasons.contains(&"reversal".to_string()));
    // Compat invariant: info codes never feed needsReview.
    let p = o.payment.as_ref().expect("booked");
    let compat = o.confidence < 0.85 || !o.review_reasons.is_empty();
    assert_eq!(compat, p.payment.needs_review, "{o:?}");
}

#[test]
fn direction_ambiguous_info_when_receive_and_spend_verbs_coexist() {
    // "payment … is received …": both verb families present, resolved by
    // the biller-receipt override. Signal is staged as info (no deduction).
    let o = parse_outcome(
        "Dear Customer, payment of Rs. 931.51 is received for Airtel 9876543210. Download the payment receipt: https://airtel.in/r",
        "AD-AIRBIL-S",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "debit");
    assert!(
        o.info_reasons.contains(&"direction_ambiguous".to_string()),
        "{o:?}"
    );
}

#[test]
fn clean_debit_and_refund_carry_no_staged_signals() {
    let o = parse_outcome(
        "₹450 paid to Swiggy using UPI. UPI Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "debit");
    assert!(!o.info_reasons.contains(&"direction_ambiguous".to_string()));
    assert!(!o.info_reasons.contains(&"reversal".to_string()));

    // Refund wording is not reversal wording.
    let r = parse_outcome(
        "Rs 250 refunded to your account. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(r.kind, "credit");
    assert!(!r.info_reasons.contains(&"reversal".to_string()), "{r:?}");
}

// ---- C3: booking-gate hardening (sender trust wired into booking) ------

#[test]
fn bank_and_commercial_and_absent_senders_book_per_existing_rules() {
    let body = "INR 450.00 debited for SWIGGY. UPI Ref 123456789012";
    for sender in ["AD-HDFCBK-S", "AD-BLUEKART-T", "com.example.pay"] {
        let o = parse_outcome(body, sender, 1_700_000_000_000);
        assert_eq!(o.kind, "debit", "sender {sender}");
        assert!(o.payment.is_some(), "sender {sender}");
    }
    // Absent/blank sender: existing rules (direct-parser parity).
    let o = parse_outcome(body, "", 1_700_000_000_000);
    assert_eq!(o.kind, "debit");
    assert!(o.payment.is_some());
    assert!(parse(body, "", 1_700_000_000_000).is_some());
}

#[test]
fn untrusted_personal_number_hdfc_copy_never_books() {
    // Phishing copy: genuine-looking HDFC body from a personal number.
    let body = "INR 450.00 debited for SWIGGY. UPI Ref 123456789012";
    for sender in ["+919876543210", "9876543210", "+91 98765 43210", "56767"] {
        assert_eq!(
            kharcha_core::ffi::sender_trust_class(sender.to_string()),
            "untrusted",
            "sender {sender}"
        );
        assert!(
            parse(body, sender, 1_700_000_000_000).is_none(),
            "untrusted sender must never book: {sender}"
        );
        let o = parse_outcome(body, sender, 1_700_000_000_000);
        assert_eq!(o.kind, "financial_unparsed", "sender {sender}: {o:?}");
        assert!(o.payment.is_none(), "sender {sender}");
    }
}

#[test]
fn promo_sender_still_dropped_and_lookalike_dlt_is_commercial() {
    let body = "INR 450.00 debited for SWIGGY. UPI Ref 123456789012";
    let o = parse_outcome(body, "VM-PROMO-P", 1_700_000_000_000);
    assert_eq!(o.kind, "non_financial");
    assert!(o.review_reasons.contains(&"promotional_sender".to_string()));

    // Lookalike header is commercial (not bank, not untrusted): books.
    let o = parse_outcome(body, "AD-HDFCBKX-S", 1_700_000_000_000);
    assert_eq!(o.kind, "debit", "{o:?}");
}
