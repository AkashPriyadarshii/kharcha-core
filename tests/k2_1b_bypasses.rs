use kharcha_core::parse_upi_notification;

fn payment(text: &str) -> kharcha_core::ParsedPayment {
    parse_upi_notification(text).unwrap_or_else(|| panic!("expected payment: {text}"))
}

fn rejected(text: &str) {
    assert!(
        parse_upi_notification(text).is_none(),
        "must not book: {text}"
    );
}

// G8: EMI bounce wording variants (could not / couldn't / cannot / can not)
#[test]
fn g8_emi_bounce_could_not_be_debited_books_charge() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account could not be debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn g8_emi_bounce_couldnt_be_debited_books_charge() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account couldn't be debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn g8_emi_bounce_cannot_be_debited_books_charge() {
    let p = payment(
        "EMI of Rs 5,000 cannot be debited due to mandate problem. Bounce charge of Rs 50 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 5000);
}

#[test]
fn g8_emi_bounce_can_not_be_debited_books_charge() {
    let p = payment(
        "EMI of Rs 5,000 can not be debited due to insufficient funds. Bounce charge of Rs 50 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 5000);
}

#[test]
fn g8_emi_bounce_could_not_be_debited_no_charge_not_booked() {
    rejected(
        "EMI of Rs 1,200 could not be debited due to insufficient funds. Reason recorded. Ref 123456789012",
    );
}

// G9: prospective refund with "expected in"/destination phrasing
#[test]
fn g9_refund_processed_into_account_expected_in_days_not_booked() {
    rejected(
        "Refund of Rs 250 processed into your bank account. Amount expected in 3 days. Ref 123456789012",
    );
}

#[test]
fn g9_refund_processed_to_account_expected_in_days_not_booked() {
    rejected(
        "Refund of Rs 250 processed to your account. Amount expected in 3 days. Ref 123456789012",
    );
}

#[test]
fn g9_refund_processed_expected_within_days_not_booked() {
    rejected(
        "Refund of Rs 250 processed. Amount expected within 5 business days. Ref 123456789012",
    );
}

#[test]
fn g9_refund_processed_expected_to_be_credited_not_booked() {
    rejected(
        "Refund of Rs 250 processed. Amount expected to be credited in 3 days. Ref 123456789012",
    );
}

#[test]
fn g9_refund_processed_to_account_without_completion_not_booked() {
    rejected("Refund of Rs 250 processed to your account. Ref 123456789012");
}

// MED: outstanding-amount notice mixed with completed spend
#[test]
fn med_outstanding_amount_then_spend_books_spend() {
    let p = payment(
        "Total outstanding amount Rs 14,200. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}
