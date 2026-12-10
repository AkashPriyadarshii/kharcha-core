//! CR round-2 gap repros (pulls/1 threads): prospective hold payments,
//! same-clause settled EMI fees, balance figures as fee candidates,
//! mismatched adjacent fee labels, and statement-date due-date vetoes.

use kharcha_core::{parse_outcome, parse_upi_notification};

fn parsed(sms: &str) -> kharcha_core::ParsedPayment {
    parse_upi_notification(sms).unwrap_or_else(|| panic!("expected booking: {sms}"))
}

// CR src/non_transaction.rs:169 — "will be processed and then paid" must
// not bypass the authorised/on-hold guard; settled past payments book.
#[test]
fn prospective_payment_does_not_bypass_hold() {
    for sms in [
        "Rs 500 authorised on hold. Payment will be processed and then paid",
        "Rs 500 authorised on hold. Payment will be processed and then paid to Fernkart. Ref 123456789012",
    ] {
        assert!(parse_upi_notification(sms).is_none(), "{sms}");
    }
    for sms in [
        "Rs 500 authorised and paid to Fernkart. Ref 123456789012",
        "Rs 500 authorised but spent at Fernkart on Meridian Card. Ref 123456789012",
    ] {
        let p = parsed(sms);
        assert_eq!(p.amount_paise, 50000, "{sms}");
        assert!(!p.is_income, "{sms}");
    }
}

// CR src/parser.rs:436 — a settled fee sharing the failed-EMI clause books.
#[test]
fn settled_fee_sharing_failed_emi_clause_books() {
    let p = parsed("EMI of Rs 21,400 was not debited but return charge of Rs 590 was debited.");
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
    assert!(parse_upi_notification("EMI of Rs 21,400 was not debited. Ref 123456789012").is_none());
}

// CR src/parser.rs:453 — balance/limit figures are never fee candidates;
// an explicit fee amount still books.
#[test]
fn balance_figures_are_not_fee_candidates() {
    for sms in [
        "Debit failed for EMI Rs 21,400. Bounce fee debited from A/c XX1234 available balance Rs 4,000.",
        "Debit failed for EMI Rs 21,400. Bounce fee debited from A/c XX1234 available credit limit Rs 4,000.",
    ] {
        assert!(parse_upi_notification(sms).is_none(), "{sms}");
    }
    let p = parsed(
        "Debit failed for EMI Rs 21,400. Bounce fee of Rs 590 debited. Available balance Rs 4,000.",
    );
    assert_eq!(p.amount_paise, 59000);
    assert!(!p.is_income);
}

// CR src/parser.rs:1495 — an adjacent fee label carrying a different
// amount must not attach to the preceding debit.
#[test]
fn mismatched_adjacent_fee_label_does_not_attach() {
    assert!(
        parse_upi_notification(
            "Debit failed for EMI Rs 21,400. Rs 590 debited. Bounce charge for Rs 200 applied."
        )
        .is_none()
    );
    for fee in ["Bounce charge applied", "Bounce charge of Rs 590 applied"] {
        let p = parsed(&format!(
            "Debit failed for EMI Rs 21,400. Rs 590 debited. {fee}. Ref 123456789012"
        ));
        assert_eq!(p.amount_paise, 59000, "{fee}");
        assert!(!p.is_income, "{fee}");
    }
}

// CR src/parser.rs:601 — a statement date in its own sentence must not
// veto the due date; the comma case still labels (and vetoes) its date.
#[test]
fn separate_statement_date_sentence_preserves_due_date() {
    let outcome = parse_outcome(
        "Your credit card total due Rs 500. Due on 25-Aug-2026. Statement date: 01-Aug-2026.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(outcome.kind, "card_bill");
    assert_eq!(outcome.card_bill.unwrap().due_ms, Some(1_787_616_000_000));

    let outcome = parse_outcome(
        "Your credit card total due Rs 500 on 01-Aug-2026, statement date noted.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(outcome.kind, "card_bill");
    assert_eq!(outcome.card_bill.unwrap().due_ms, None);
}

// Verifier residual item6: an explicit "Due on" date followed by a comma
// statement mention with no second date figure keeps the due date; the
// bare/no-comma statement-date vetoes above stay intact.
#[test]
fn explicit_due_on_comma_statement_mention_keeps_due_date() {
    let outcome = parse_outcome(
        "Your credit card total due Rs 500. Due on 25-Aug-2026, statement date noted.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(outcome.kind, "card_bill");
    assert_eq!(outcome.card_bill.unwrap().due_ms, Some(1_787_616_000_000));
}

#[test]
fn paid_minimum_payment_confirmation_books() {
    let p =
        parsed("Minimum payment of Rs 100 was paid on your credit card XX1234. Ref 123456789012");
    assert_eq!(p.amount_paise, 10_000);
    assert!(!p.is_income);

    let bill = parse_outcome(
        "For your credit card, minimum payment Rs 100.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(bill.kind, "card_bill");
    assert!(bill.payment.is_none());
}

#[test]
fn inr_dot_triggers_financial_unparsed_and_amounts() {
    let o = parse_outcome("Account alert: INR. 500", "AD-MERIDNB-T", 1_700_000_000_000);
    assert_eq!(o.kind, "financial_unparsed");
}

#[test]
fn completed_debit_gap_allows_now_adverb() {
    let p = parsed(
        "Debit failed for EMI of Rs 21,400. Rs 590 has now been debited. Bounce charge applied.",
    );
    assert_eq!(p.amount_paise, 59_000);
    assert!(!p.is_income);
}

#[test]
fn card_bill_rejects_year_first_bare_date_as_amount() {
    let o = parse_outcome(
        "Your credit card total due 2026-08-25. Minimum due Rs 100.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "card_bill");
    let bill = o.card_bill.unwrap();
    assert_eq!(bill.total_due_paise, None);
    assert_eq!(bill.min_due_paise, Some(10_000));
}

#[test]
fn extract_due_ms_reads_full_year_past_24_char_window() {
    let o = parse_outcome(
        "Your credit card total due Rs 500. Payment due on September 25, 2026.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "card_bill");
    assert_eq!(o.card_bill.unwrap().due_ms, Some(1_790_294_400_000));
}

#[test]
fn comma_cutoff_requires_valid_month_first_date() {
    let o = parse_outcome(
        "Your credit card total due Rs 500. Due on Aug 32, 26, statement date noted.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "card_bill");
    assert_eq!(o.card_bill.unwrap().due_ms, None);
}

#[test]
fn semicolon_statement_date_does_not_veto_due_date() {
    let o = parse_outcome(
        "Your credit card total due Rs 500. Due on 25-Aug-2026; Statement date: 01-Aug-2026.",
        "AD-MERIDNB-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "card_bill");
    assert_eq!(o.card_bill.unwrap().due_ms, Some(1_787_616_000_000));
}

#[test]
fn card_bill_excludes_funding_instruction_bank() {
    for sms in [
        "Your HDFC credit card bill of Rs 5,000 is due on 25-Aug-2026. Pay from your Axis Bank account.",
        "Pay from your Axis Bank account for your HDFC credit card bill of Rs 5,000. Due on 25-Aug-2026.",
        "Your credit card bill of Rs 5,000 is due on 25-Aug-2026. Pay from your Axis Bank account.",
    ] {
        let o = parse_outcome(sms, "AD-HDFCBK-T", 1_700_000_000_000);
        assert_eq!(o.kind, "card_bill", "{sms}");
        assert_eq!(
            o.card_bill.unwrap().bank_name.as_deref(),
            Some("HDFC"),
            "{sms}"
        );
    }
}

#[test]
fn trailing_inr_mismatch_in_adjacent_fee_label_is_rejected() {
    assert!(
        parse_upi_notification(
            "Debit failed for EMI Rs 21,400. Rs 590 debited. Bounce charge of 900 INR applied."
        )
        .is_none()
    );
    let p =
        parsed("Debit failed for EMI Rs 21,400. Rs 590 debited. Bounce charge of 590 INR applied.");
    assert_eq!(p.amount_paise, 59_000);
    assert!(!p.is_income);
}

#[test]
fn biller_payment_receipt_is_not_income() {
    let p = parsed(
        "Dear Customer, payment of Rs. 931.51 is received for Airtel 9876543210. Download the payment receipt: https://airtel.in/r",
    );
    assert_eq!(p.amount_paise, 93_151);
    assert!(!p.is_income);
}

#[test]
fn salutations_and_cta_fragments_filter_to_unknown_merchant() {
    for sms in [
        "Paid Rs 500 to Mrs. Ref 123456789012",
        "Paid Rs 500 to Download the. Ref 123456789012",
        "Paid Rs 500 to Click here. Ref 123456789012",
    ] {
        let p = parsed(sms);
        assert_eq!(p.merchant, "Unknown", "{sms}");
    }
}
