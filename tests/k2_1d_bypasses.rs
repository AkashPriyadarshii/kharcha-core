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

// GAP2 (CR fee-after-debit): amount + settled verb precede the charge
// label within the same clause ("Rs 590 debited as a bounce charge").
#[test]
fn gap2_debit_failed_amount_debited_as_bounce_charge_books_charge() {
    let p = payment(
        "Debit failed for EMI Rs 21,400. Rs 590 debited as a bounce charge. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert_ne!(p.amount_paise, 2140000);
    assert!(!p.is_income);
}

#[test]
fn gap2_debit_failed_amount_charged_as_bounce_fee_books_fee() {
    let p =
        payment("Debit failed for EMI Rs 21,400. Rs 590 charged as a bounce fee. Ref 123456789012");
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

// CR Minor (transfer destination ownership): a payment to a friend's
// account is an expense, never TRANSFER, even with savings/current words.
#[test]
fn transfer_to_friends_current_account_is_expense_not_transfer() {
    let p = payment(
        "Rs 500 transferred from your savings A/c XX1111 to your friend's current A/c XX2222. Ref 667788990015",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

// CR Minor (transfer note roles): masks bind to from/to clauses, not order.
#[test]
fn credited_to_savings_from_current_note_binds_mask_roles() {
    let p = payment(
        "Rs 500 credited to your savings A/c XX2222 from your current A/c XX1111. Ref 667788990016",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("TRANSFER"));
    assert_eq!(p.note.as_deref(), Some("from 1111 to 2222"));
}

#[test]
fn transfer_with_unclear_mask_roles_omits_directional_note() {
    let p = payment(
        "Rs 500 transferred between A/c XX1111 and A/c XX2222 towards own account transfer. Ref 667788990017",
    );
    assert_eq!(p.amount_paise, 50000);
    assert_eq!(p.payment_method.as_deref(), Some("TRANSFER"));
    assert_eq!(p.note, None);
}

// HIGH wrong-direction: credited INTO your account FROM a friend's account
// is income, never an own-account TRANSFER leg.
#[test]
fn credited_from_friends_account_to_yours_is_income_not_transfer() {
    let p = payment(
        "Rs 500 credited from your friend's A/c XX1111 to your savings A/c XX2222. Ref 667788990018",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

#[test]
fn credited_from_friend_account_no_your_source_is_income_not_transfer() {
    let p = payment(
        "Rs 500 credited from friend's A/c XX1111 to your savings A/c XX2222. Ref 667788990019",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

// MED post-mask possessive: destination account is the friend's via a
// tail after the mask, so the leg is an expense, never TRANSFER.
#[test]
fn transfer_to_your_current_account_of_your_friend_is_expense() {
    let p = payment(
        "Rs 500 transferred from your savings A/c XX1111 to your current A/c XX2222 of your friend Rahul. Ref 667788990020",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

#[test]
fn transfer_to_your_current_account_of_named_person_is_expense() {
    let p = payment(
        "Rs 500 transferred from your savings A/c XX1111 to your current A/c XX2222 of Rahul. Ref 667788990021",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

// LOW explicit self-transfer with 0-1 masks: kind TRANSFER, note None
// (masks not both bound); direction stays the conservative expense leg.
#[test]
fn self_transfer_label_zero_masks_is_transfer_kind() {
    let p = payment(
        "Rs 500 transferred to your own savings account as a self transfer. Ref 667788990022",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("TRANSFER"));
    assert_eq!(p.note, None);
}

#[test]
fn self_transfer_label_one_mask_is_transfer_kind_no_note() {
    let p = payment(
        "Rs 500 transferred from your savings A/c XX1111 to your own savings account. Self transfer. Ref 667788990023",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("TRANSFER"));
    assert_eq!(p.note, None);
}

// MED-LOW fee label in the immediately following sentence.
#[test]
fn debit_failed_amount_debited_bounce_charge_applied_next_sentence_books_charge() {
    let p = payment(
        "Debit failed for EMI Rs 21,400. Rs 590 debited. Bounce charge applied. Ref 123456789012",
    );
    assert_eq!(p.amount_paise, 59000);
    assert_ne!(p.amount_paise, 2140000);
    assert!(!p.is_income);
}

#[test]
fn debit_failed_amount_debited_bounce_charge_applicable_next_sentence_not_booked() {
    rejected(
        "Debit failed for EMI Rs 21,400. Rs 590 debited. Bounce charge applicable. Ref 123456789012",
    );
}

#[test]
fn low_emi_bounce_without_pre_anchor_charge_not_booked() {
    rejected("EMI of Rs 21,400 couldn't be debited due to insufficient funds. Ref 123456789012");
}

// R1: post-mask possessive tail in the NEXT sentence names the owner, so
// the leg is an expense to that person, never an own-account TRANSFER.
#[test]
fn transfer_next_sentence_named_owner_tail_is_expense_not_transfer() {
    let p = payment(
        "Rs 500 transferred from your savings A/c XX1111 to your current A/c XX2222. This is Rahul's account. Ref 667788990030",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

// R1: comma-tail possessive (`… A/c XX2222, Rahul's account`) likewise.
#[test]
fn transfer_comma_tail_named_owner_is_expense_not_transfer() {
    let p = payment(
        "Rs 500 transferred from your savings A/c XX1111 to your current A/c XX2222, Rahul's account. Ref 667788990031",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

// R2: amount-first self-transfer label with bound masks books as
// TRANSFER (label position-insensitive; no spend verb needed).
#[test]
fn amount_first_self_transfer_label_books_transfer() {
    let p = payment(
        "Rs 500 self transfer from your current A/c XX1111 to your savings XX2222. Ref 667788990032",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("TRANSFER"));
}

// R2: negated self-transfer label is ignored and a named-person
// destination possessive (`Rahul's current A/c`) blocks TRANSFER.
#[test]
fn negated_self_transfer_label_named_dest_is_expense_not_transfer() {
    let p = payment(
        "Rs 500 transferred from your savings A/c XX1111 to Rahul's current A/c XX2222. Self transfer not allowed. Ref 667788990033",
    );
    assert_eq!(p.amount_paise, 50000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}
