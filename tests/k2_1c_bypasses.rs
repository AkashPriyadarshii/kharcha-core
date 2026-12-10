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

// HIGH-1: EMI bounce negation variants — book ONLY the bounce charge (Rs 590).
#[test]
fn high1_emi_bounce_curly_couldnt_books_charge_only() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account couldn’t be debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn high1_emi_bounce_couldnt_no_apostrophe_books_charge_only() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account couldnt be debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn high1_emi_unable_to_debit_books_charge_only() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account was unable to debit due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn high1_emi_bounce_could_not_be_successfully_debited_books_charge_only() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account could not be successfully debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn high1_emi_bare_not_debited_books_charge_only() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account not debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn high1_emi_returned_unpaid_books_return_charge_only() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account returned unpaid. Return charge Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn high1_emi_bounce_cant_be_debited_books_charge_only() {
    let p = payment(
        "EMI of Rs 21,400 on your loan account can't be debited due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn high1_emi_bounce_curly_no_charge_not_booked() {
    rejected(
        "EMI of Rs 1,200 on your loan account couldn’t be debited due to insufficient funds. Reason recorded. Ref 123456789012",
    );
}

// HIGH-2: prospective refunds must not book as income.
#[test]
fn high2_refund_shall_be_credited_not_booked() {
    rejected("Refund of Rs 250 shall be credited to your account in 2 days. Ref 123456789012");
}

#[test]
fn high2_refund_expected_shortly_not_booked() {
    rejected("Refund of Rs 250 expected shortly. Ref 123456789012");
}

#[test]
fn high2_refund_shall_be_reflected_not_booked() {
    rejected("Refund of Rs 250 shall be reflected in your account in 2 days. Ref 123456789012");
}

#[test]
fn high2_refund_expected_soon_not_booked() {
    rejected("Refund of Rs 250 expected soon. Ref 123456789012");
}

// MED-1: legitimate bounce charge alongside failed-debit wording.
#[test]
fn med1_failed_to_debit_emi_books_charge() {
    let p = payment(
        "Failed to debit EMI of Rs 21,400 on your loan account due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn med1_debit_failed_emi_books_charge() {
    let p = payment(
        "Debit failed for EMI of Rs 21,400 on your loan account due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

// MED-2: bill header followed by a completed spend — book the spend (Rs 1,200).
#[test]
fn med2_amount_payable_then_spend_books_spend() {
    let p = payment(
        "Amount payable Rs 14,200. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn med2_bill_amount_payable_is_due_then_spend_books_spend() {
    let p = payment(
        "Bill amount payable Rs 14,200 is due on 25-Nov-26. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn med2_minimum_due_then_spend_books_spend() {
    let p = payment(
        "Minimum due Rs 5,000. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn med2_statement_generated_then_spend_books_spend() {
    let p = payment(
        "Statement generated for your Meridian Card. Total due Rs 14,200. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}
