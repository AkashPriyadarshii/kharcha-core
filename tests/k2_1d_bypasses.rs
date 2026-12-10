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

// HIGH: statement header + bill amount figure, then a real spend.
// The bill figure must be skipped; the spend (Rs 1,200) books.
#[test]
fn high_statement_generated_bill_amount_is_skipped() {
    let p = payment(
        "Statement generated. Bill amount is Rs 9,999, due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert_ne!(p.amount_paise, 999900);
    assert!(!p.is_income);
}

#[test]
fn high_statement_generated_bill_amount_skipped() {
    let p = payment(
        "Statement generated. Bill amount Rs 9,999 due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn high_statement_generated_total_bill_amount_skipped() {
    let p = payment(
        "Statement generated. Total bill amount Rs 9,999 due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn high_statement_generated_total_bill_amount_is_skipped() {
    let p = payment(
        "Statement generated. Total bill amount is Rs 9,999, due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn high_statement_generated_bill_amount_of_skipped() {
    let p = payment(
        "Statement generated. Bill amount of Rs 9,999 due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

// MED-1 partial: failed EMI debit that still booked its penalty/fee.
// The charge wording is penalty/fee (not the literal word "charge").
#[test]
fn med1_debit_failed_penalty_debited_books_penalty() {
    let p = payment("Debit failed for EMI Rs 21,400. Penalty of Rs 590 debited. Ref 123456789012");
    assert_eq!(p.amount_paise, 59000);
    assert_ne!(p.amount_paise, 2140000);
    assert!(!p.is_income);
}

#[test]
fn med1_debit_failed_fee_debited_books_fee() {
    let p = payment(
        "Debit failed for EMI of Rs 21,400 on your loan account due to insufficient funds. Fee of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn med1_debit_failed_penalty_charged_books_penalty() {
    let p = payment(
        "Debit failed for EMI of Rs 21,400 on your loan account due to insufficient funds. Penalty of Rs 590 charged. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn med1_debit_failed_fee_charged_books_fee() {
    let p = payment(
        "Debit failed for EMI of Rs 21,400 on your loan account due to insufficient funds. Fee of Rs 590 charged. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn med1_failed_to_debit_penalty_charged_books_penalty() {
    let p = payment(
        "Failed to debit EMI of Rs 21,400 on your loan account due to insufficient funds. Penalty of Rs 590 charged. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn med1_debit_failed_penal_charge_debited_books_charge() {
    let p = payment(
        "Debit failed for EMI of Rs 21,400 on your loan account due to insufficient funds. Penal charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

#[test]
fn med1_debit_failed_bare_no_settled_charge_not_booked() {
    rejected(
        "Debit failed for EMI of Rs 21,400 on your loan account due to insufficient funds. Ref 123456789012",
    );
}

#[test]
fn med1_debit_failed_penalty_without_settled_verb_not_booked() {
    rejected(
        "Debit failed for EMI of Rs 21,400 on your loan account due to insufficient funds. Penalty of Rs 590 is applicable. Ref 123456789012",
    );
}

// RESIDUAL MED: bill-amount header (no statement wording) followed by a
// completed spend — the spend books, the bill figure does not.
#[test]
fn residual_total_bill_amount_then_spend_books_spend() {
    let p = payment(
        "Total bill amount Rs 9,999 due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert_ne!(p.amount_paise, 999900);
    assert!(!p.is_income);
}

#[test]
fn residual_bill_amount_then_spend_books_spend() {
    let p = payment(
        "Bill amount Rs 9,999 due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn residual_total_bill_amount_is_then_spend_books_spend() {
    let p = payment(
        "Total bill amount is Rs 9,999, due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 120000);
    assert!(!p.is_income);
}

#[test]
fn residual_total_bill_amount_only_not_booked() {
    rejected(
        "Total bill amount Rs 9,999 due on 25th. Please pay your bill before the due date to avoid a late fee.",
    );
}

#[test]
fn residual_bill_amount_is_only_not_booked() {
    rejected("Bill amount is Rs 9,999 due on 25th. Pay your bill before due date.");
}

// LOW: the settled charge precedes the EMI bounce anchor. The charge
// (Rs 590) books; the failed EMI amount (Rs 21,400) must never be chosen.
#[test]
fn low_charge_debited_before_emi_anchor_books_charge() {
    let p = payment(
        "Rs 590 debited. EMI of Rs 21,400 couldn't be debited due to insufficient funds. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert_ne!(p.amount_paise, 2140000);
    assert!(!p.is_income);
}

#[test]
fn low_penalty_debited_before_emi_anchor_books_penalty() {
    let p = payment(
        "Penalty of Rs 590 debited. EMI of Rs 21,400 couldn't be debited due to insufficient funds. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert_ne!(p.amount_paise, 2140000);
    assert!(!p.is_income);
}

#[test]
fn low_charge_charged_before_emi_anchor_books_charge() {
    let p = payment(
        "Rs 590 charged. EMI of Rs 21,400 couldn't be debited due to insufficient funds. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert_ne!(p.amount_paise, 2140000);
    assert!(!p.is_income);
}

#[test]
fn low_emi_bounce_without_pre_anchor_charge_not_booked() {
    rejected("EMI of Rs 21,400 couldn't be debited due to insufficient funds. Ref 123456789012");
}
