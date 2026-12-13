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
