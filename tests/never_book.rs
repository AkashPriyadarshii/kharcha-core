//! Slice E corpus: never-book shapes + limit-figure masking.
//! All SMS strings below are synthetic, invented for this suite.

use kharcha_core::{is_non_transaction, parse_upi_notification};

fn never_booked(text: &str) {
    assert!(is_non_transaction(text), "gate should reject: {text}");
    assert!(
        parse_upi_notification(text).is_none(),
        "must not book: {text}"
    );
}

#[test]
fn bill_and_minimum_due_reminder_without_completed_verb_is_not_booked() {
    // (a) No debited/paid/spent verb — a payment is merely expected.
    never_booked(
        "Your Meridian Card bill amount is Rs 8,750. A payment of at least Rs 950 is expected by 20-Nov-26 to avoid a late fee.",
    );
}

#[test]
fn convert_bill_to_emi_offer_is_not_booked() {
    // (b) Offer wording around a past purchase; nothing moves now.
    never_booked(
        "You can convert your purchase of Rs 22,000 on Meridian Card into EMI at a low monthly rate. Reply EMI to know offers.",
    );
}

#[test]
fn asba_ipo_block_is_not_booked_as_expense() {
    // (c) Funds are earmarked/blocked, not debited.
    never_booked(
        "A payment of Rs 25,000 is blocked towards your ASBA IPO application in A/c XX7788. The amount stays on hold till allotment.",
    );
}

#[test]
fn reward_voucher_delivery_is_not_booked() {
    // (d) Delivery of a voucher — no money moved.
    never_booked(
        "Your Rs 500 voucher has been delivered to your account wallet. Use it on your next payment.",
    );
}

#[test]
fn credited_to_beneficiary_report_is_not_double_income() {
    // (e) Delivery report for an outgoing transfer already booked at send.
    never_booked(
        "Rs 5,000 credited to beneficiary Meena Kapoor towards your UPI transfer. Ref 123456789012. Delivery report from your bank.",
    );
    never_booked("Rs 5,000 credited to the beneficiary account XX5678. Ref 123456789012.");
}

#[test]
fn balance_only_message_never_produces_a_transaction() {
    // (f) Balance wording, no transaction verb: non-txn path, never a
    // zero-amount (or balance-amount) booking.
    let text =
        "Account balance enquiry: Available balance in A/c XX7788 is Rs 18,430 as of 12-Oct-26.";
    never_booked(text);
}

#[test]
fn mandate_and_future_auto_debit_intimation_is_not_booked() {
    // (g) Instruction registered; no debit has happened yet.
    never_booked(
        "Auto-debit instruction registered for Rs 699 towards FitPro Gym. First debit on 03-Jan-27 from card ending 2211. No payment has been taken yet.",
    );
}

#[test]
fn limit_figure_before_txn_is_never_the_amount() {
    // (h) Available-limit figure stated first, in words the old balance
    // prefix did not recognise ("limit is", "Balance available").
    let p = parse_upi_notification(
        "Your available credit limit is Rs 85,000. Rs 1,200 was spent at Chai Point on Meridian Card ending 4410 on 12-Oct-26.",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);

    let p2 = parse_upi_notification(
        "Balance available Rs 52,000. Rs 340 debited from A/c XX1234 to Zomato. Ref 123456789012",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p2.amount_paise, 34000);
    assert!(!p2.is_income);
}

#[test]
fn lookalike_real_payments_still_book() {
    // Executed mandate debit (not a future intimation).
    let p = parse_upi_notification(
        "Rs 499.00 debited from A/c XX1234 towards Netflix UPI AutoPay UMN: 1234567890. Ref 623829102812.",
    )
    .unwrap();
    assert_eq!(p.amount_paise, 49900);
    assert!(!p.is_income);

    // Money actually credited TO us (not a beneficiary delivery report).
    let p2 = parse_upi_notification(
        "INR 5,000 credited to A/c XX1234 via IMPS from SALARY. UPI Ref 123456789012",
    )
    .unwrap();
    assert_eq!(p2.amount_paise, 500000);
    assert!(p2.is_income);

    // Real spend mentioning a voucher.
    let p3 = parse_upi_notification("Paid Rs 200 to Swiggy using voucher. UPI Ref 123456789012")
        .unwrap();
    assert_eq!(p3.amount_paise, 20000);
    assert!(!p3.is_income);

    // Card spend followed by the limit footer: amount stays the spend.
    let p4 = parse_upi_notification(
        "Rs 1,200 spent on Meridian Card ending 4410 at Chai Point. Avl Lmt: Rs 85,000.",
    )
    .unwrap();
    assert_eq!(p4.amount_paise, 120000);
}
