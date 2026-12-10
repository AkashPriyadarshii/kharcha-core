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
