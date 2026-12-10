//! K2-2 §2 card-bill extraction corpus: label-anchored total/min/due-date,
//! mask and bank. All bodies are invented generic shapes (no personal data);
//! fictional "Meridian" mirrors the existing never_book corpus style.
//! due_ms expectations are UTC-midnight epoch ms (hand-checked constants).

use kharcha_core::{CardBillExtract, ParseOutcome, parse_outcome, parse_upi_notification};

const NEUTRAL_SENDER: &str = "AD-MERIDNB-T";
const TS: i64 = 1_700_000_000_000;

fn outcome(body: &str) -> ParseOutcome {
    parse_outcome(body, NEUTRAL_SENDER, TS)
}

fn bill(body: &str) -> CardBillExtract {
    let o = outcome(body);
    assert_eq!(o.kind, "card_bill", "{body} -> {o:?}");
    assert!(o.payment.is_none(), "{body}");
    assert!(o.evidence_snippet.is_none(), "{body}");
    o.card_bill
        .unwrap_or_else(|| panic!("card_bill extract missing: {body}"))
}

#[test]
fn full_bill_total_min_due_and_mask() {
    let x = bill(
        "Your Meridian Card ending 4410 bill amount is Rs 8,750. Minimum due is Rs 950. Due date: 20-Nov-26.",
    );
    assert_eq!(x.total_due_paise, Some(875_000));
    assert_eq!(x.min_due_paise, Some(95_000));
    assert_eq!(x.due_ms, Some(1_795_132_800_000)); // 2026-11-20 UTC
    assert_eq!(x.account_mask.as_deref(), Some("4410"));
    assert_eq!(x.bank_name, None); // fictional issuer: never fabricate
}

#[test]
fn outstanding_total_min_due_pay_before_text_date_bank_and_mask() {
    let x = bill(
        "Total outstanding amount: Rs 12,500.00 on your Axis Bank credit card ending 9912. \
         Min due: Rs 1,250. Pay before 25 Aug 2026 to avoid a late fee.",
    );
    assert_eq!(x.total_due_paise, Some(1_250_000));
    assert_eq!(x.min_due_paise, Some(125_000));
    assert_eq!(x.due_ms, Some(1_787_616_000_000)); // 2026-08-25 UTC
    assert_eq!(x.account_mask.as_deref(), Some("9912"));
    assert_eq!(x.bank_name.as_deref(), Some("Axis"));
}

#[test]
fn bill_amount_of_inr_with_due_date_only_total_and_date() {
    let body = "Your Credit Card bill amount of INR 12,500.00 is generated. Due date: 15-Sep-2026.";
    let x = bill(body);
    assert_eq!(x.total_due_paise, Some(1_250_000));
    assert_eq!(x.min_due_paise, None);
    assert_eq!(x.due_ms, Some(1_789_430_400_000)); // 2026-09-15 UTC
    assert_eq!(x.account_mask, None);
    assert_eq!(x.bank_name, None);
    assert!(parse_upi_notification(body).is_none());
}

#[test]
fn never_book_sample_converts_to_extraction() {
    // never_book.rs bill sample: parse() stays None, figures now extract.
    // min label = "payment of at least", date label = "expected by".
    let body = "Your Meridian Card bill amount is Rs 8,750. A payment of at least Rs 950 \
                is expected by 20-Nov-26 to avoid a late fee.";
    let x = bill(body);
    assert_eq!(x.total_due_paise, Some(875_000));
    assert_eq!(x.min_due_paise, Some(95_000));
    assert_eq!(x.due_ms, Some(1_795_132_800_000)); // 2026-11-20 UTC
    assert!(parse_upi_notification(body).is_none());
}

#[test]
fn amount_exactness_paise_with_indian_grouping_and_decimals() {
    let x = bill(
        "Your credit card total bill amount of Rs 1,23,456.78 is due. Minimum due: Rs 7,654.32. \
         Pay before 31-Dec-2026 to avoid a late fee.",
    );
    assert_eq!(x.total_due_paise, Some(12_345_678));
    assert_eq!(x.min_due_paise, Some(765_432));
    assert_eq!(x.due_ms, Some(1_798_675_200_000)); // 2026-12-31 UTC
}

#[test]
fn partial_total_and_due_date_only() {
    let x = bill("Payment reminder: Your credit card total due Rs 4,500. Due on 05/11/2026.");
    assert_eq!(x.total_due_paise, Some(450_000));
    assert_eq!(x.min_due_paise, None);
    assert_eq!(x.due_ms, Some(1_793_836_800_000)); // 2026-11-05 UTC (DD/MM/YYYY)
    assert_eq!(x.account_mask, None);
}

#[test]
fn partial_total_and_min_no_date() {
    let x = bill(
        "Your e-statement for your credit card is generated. Outstanding amount Rs 20,000. \
         Minimum due Rs 2,000.",
    );
    assert_eq!(x.total_due_paise, Some(2_000_000));
    assert_eq!(x.min_due_paise, Some(200_000));
    assert_eq!(x.due_ms, None);
}

#[test]
fn date_format_variants_normalize_to_same_utc_midnight() {
    // Memo formats DD-Mon-YY | DD-MMM-YYYY | DD/MM/YYYY plus the hyphenated
    // numeric and space/ordinal textual spellings of the same calendar date.
    for d in [
        "25-08-2026",
        "25/08/2026",
        "25-Aug-2026",
        "25 Aug 2026",
        "25th Aug 2026",
        "25-August-2026",
        "25-Aug-26",
        "25/08/26",
    ] {
        let body = format!("Your credit card total due Rs 1,000. Due date: {d}.");
        let x = bill(&body);
        assert_eq!(x.total_due_paise, Some(100_000), "{d}");
        assert_eq!(x.due_ms, Some(1_787_616_000_000), "{d}"); // 2026-08-25 UTC
    }
}

#[test]
fn invalid_calendar_dates_yield_none_but_amounts_stand() {
    for d in [
        "31-Feb-2026",
        "29-Feb-2026",
        "32-Aug-2026",
        "25/13/2026",
        "00-Aug-2026",
    ] {
        let body = format!("Your credit card total due Rs 1,000. Due date: {d}.");
        let x = bill(&body);
        assert_eq!(x.total_due_paise, Some(100_000), "{d}");
        assert_eq!(x.due_ms, None, "{d}");
    }
    // Leap day in a leap year is valid.
    let x = bill("Your credit card total due Rs 1,000. Due date: 29-Feb-2028.");
    assert_eq!(x.due_ms, Some(1_835_395_200_000)); // 2028-02-29 UTC
}

#[test]
fn yearless_due_mentions_never_fabricate_a_date() {
    // "25th" / "25 Aug" carry no year: no month/year to anchor, so due_ms
    // stays None (validated-else-None per memo) while the amount extracts.
    for body in [
        "Your credit card bill amount Rs 9,999 due on 25th. Please pay your bill before the due date to avoid a late fee.",
        "Your credit card total due Rs 1,000. Pay before 25th.",
        "Your credit card total due Rs 1,000. Pay before 25 Aug to avoid a late fee.",
    ] {
        let x = bill(body);
        assert!(x.total_due_paise.is_some(), "{body}");
        assert_eq!(x.due_ms, None, "{body}");
    }
}

#[test]
fn bare_amount_after_label_separator_is_anchored() {
    let x = bill("Your credit card total due: 4500. Minimum due: 450. Due date: 10-Oct-2026.");
    assert_eq!(x.total_due_paise, Some(450_000));
    assert_eq!(x.min_due_paise, Some(45_000));
    assert_eq!(x.due_ms, Some(1_791_590_400_000)); // 2026-10-10 UTC
}

#[test]
fn amount_before_minimum_due_label_reversed_anchor() {
    let x =
        bill("Rs 950 minimum due. Your credit card total due: Rs 8,750. Pay before 25 Aug 2026.");
    assert_eq!(x.total_due_paise, Some(875_000));
    assert_eq!(x.min_due_paise, Some(95_000));
    assert_eq!(x.due_ms, Some(1_787_616_000_000));
}

#[test]
fn minimum_amount_due_never_fills_total() {
    let x = bill("Your credit card minimum amount due: Rs 950. Pay before 10-Oct-2026.");
    assert_eq!(x.min_due_paise, Some(95_000));
    assert_eq!(x.total_due_paise, None);
    assert_eq!(x.due_ms, Some(1_791_590_400_000));
}

#[test]
fn min_above_total_is_dropped_by_guard() {
    let x =
        bill("Your credit card total due Rs 1,000. Minimum due Rs 1,500. Due date: 10-Oct-2026.");
    assert_eq!(x.total_due_paise, Some(100_000));
    assert_eq!(x.min_due_paise, None); // guard min <= total
    assert_eq!(x.due_ms, Some(1_791_590_400_000));
}

#[test]
fn unanchored_and_limit_amounts_never_fill_fields() {
    // Limit-trap + unanchored cycle spends: no total/min label, no due label.
    let x = bill(
        "Statement generated for your card ending 4410. Available credit limit is Rs 85,000. \
         Total spends this cycle Rs 12,000.",
    );
    assert_eq!(x.total_due_paise, None);
    assert_eq!(x.min_due_paise, None);
    assert_eq!(x.due_ms, None);
    assert_eq!(x.account_mask.as_deref(), Some("4410"));
}

#[test]
fn statement_date_is_not_taken_as_due_date() {
    // Only label-anchored ("due on") dates count; the generated-on date must
    // not leak into due_ms.
    let x = bill(
        "Statement generated on 01-Aug-2026 for your card. Total due Rs 5,000, \
         minimum due Rs 500. Due on 25-Aug-2026.",
    );
    assert_eq!(x.total_due_paise, Some(500_000));
    assert_eq!(x.min_due_paise, Some(50_000));
    assert_eq!(x.due_ms, Some(1_787_616_000_000)); // 25th, not the 1st
}

#[test]
fn mask_variants() {
    let x = bill(
        "Your credit card XX8812 bill is generated. Total due Rs 3,000. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.account_mask.as_deref(), Some("8812"));

    let x = bill(
        "Your SBI Credit Card ending 3341 bill amount is Rs 9,000. Minimum due Rs 900. \
         Due date: 10-Oct-2026.",
    );
    assert_eq!(x.account_mask.as_deref(), Some("3341"));
    assert_eq!(x.bank_name.as_deref(), Some("SBI"));
    assert_eq!(x.total_due_paise, Some(900_000));
}

#[test]
fn bank_from_text_when_sender_is_neutral() {
    let x = bill(
        "Your HDFC Bank credit card ending 4410 has a total outstanding amount of Rs 6,000. \
         Minimum due Rs 600. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.bank_name.as_deref(), Some("HDFC"));
    assert_eq!(x.total_due_paise, Some(600_000));
    assert_eq!(x.account_mask.as_deref(), Some("4410"));
}

#[test]
fn bank_from_sender_context_when_text_names_no_bank() {
    let o = parse_outcome(
        "Your credit card total due is Rs 3,000. Minimum due Rs 300. Due date: 10-Oct-2026.",
        "AD-ICICIB-T",
        TS,
    );
    assert_eq!(o.kind, "card_bill", "{o:?}");
    let x = o.card_bill.expect("card_bill extract");
    assert_eq!(x.bank_name.as_deref(), Some("ICICI"));
    assert_eq!(x.total_due_paise, Some(300_000));
}

#[test]
fn booked_spends_and_non_bills_keep_card_bill_none() {
    // Plain spend alert with a limit footer (limit-trap stays debit-only).
    let o =
        outcome("Rs 1,200 spent on Meridian Card ending 4410 at Chai Point. Avl Lmt: Rs 85,000.");
    assert_eq!(o.kind, "debit", "{o:?}");
    assert!(o.card_bill.is_none(), "{o:?}");

    // MED-2 / k2_1d bill-header spends: parse-first books the spend.
    for body in [
        "Statement generated. Bill amount is Rs 9,999, due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
        "Statement generated for your Meridian Card. Total due Rs 14,200. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
        "Total bill amount Rs 9,999 due on 25th. Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "debit", "{body} -> {o:?}");
        assert_eq!(
            o.payment.as_ref().unwrap().payment.amount_paise,
            120_000,
            "{body}"
        );
        assert!(o.card_bill.is_none(), "{body}");
    }

    // Plain UPI debit/credit.
    for body in [
        "₹450 paid to Swiggy using UPI UPI Ref 123456789012",
        "Rs 5,000 received from Akash. UPI Ref 123456789012",
    ] {
        let o = outcome(body);
        assert!(o.card_bill.is_none(), "{body} -> {o:?}");
        assert!(o.payment.is_some(), "{body}");
    }
}

#[test]
fn promo_offer_and_otp_and_promo_sender_keep_card_bill_none() {
    let o = outcome(
        "Great news! Your credit limit on Card ending 4410 has been increased to Rs 2,50,000. Click to confirm.",
    );
    assert_eq!(o.kind, "non_financial", "{o:?}");
    assert!(o.card_bill.is_none());

    let o = outcome("OTP for Rs 4,999 at Amazon is 123456");
    assert_eq!(o.kind, "non_financial", "{o:?}");
    assert!(o.card_bill.is_none());

    // Bill-shaped text from a promotional (-P) sender short-circuits.
    let o = parse_outcome(
        "Your credit card total due is Rs 3,000. Due date: 10-Oct-2026.",
        "VM-PROMO-P",
        TS,
    );
    assert_eq!(o.kind, "non_financial", "{o:?}");
    assert!(o.card_bill.is_none());
}

#[test]
fn promo_bill_bodies_are_never_card_bill() {
    // Pure-promo inputs (D1 sentence-scoping): promo markers share the
    // bill sentence, so no genuine bill sentence remains. Mixed forms
    // (promo sentence + genuine bill sentence) now extract — see
    // strong_promo_sentence_does_not_veto_genuine_bill_sentence_d1.
    for body in [
        "Special offer, your credit card bill amount is Rs 999, minimum due Rs 99, apply now!",
        "You are pre-approved, your credit card bill amount is Rs 999, minimum due Rs 99, apply now!",
        "Great news, your credit card limit has been increased, credit card bill amount is Rs 999, minimum due Rs 99.",
        "Earn cashback on your credit card bill amount of Rs 999, minimum due Rs 99, apply now!",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "non_financial", "{body} -> {o:?}");
        assert!(o.card_bill.is_none(), "{body} -> {o:?}");
        assert!(o.payment.is_none(), "{body}");
    }
}

#[test]
fn bare_at_least_and_credit_limit_clause_do_not_fill_min_or_total() {
    // Bare "at least" (no pay/payment qualifier) must not anchor the minimum;
    // the later qualified label wins.
    let x = bill(
        "Your credit card bill amount is Rs 5,000. Get at least Rs 50,000 credit limit. \
         Minimum due is Rs 500. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(500_000));
    assert_eq!(x.min_due_paise, Some(50_000));

    // Qualified anchor whose own clause names a credit limit is skipped.
    let x = bill(
        "Your credit card bill amount is Rs 5,000. Pay at least Rs 50,000 credit limit. \
         Minimum due Rs 500. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.min_due_paise, Some(50_000));

    // Same clause-exclusion for an "earn" clause (promo-gate phrase
    // "earn cashback" itself is covered by promo_bill_bodies_are_never_card_bill).
    let x = bill(
        "Your credit card bill amount is Rs 5,000. Pay at least Rs 999 and earn reward points. \
         Minimum due Rs 500. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.min_due_paise, Some(50_000));
}

#[test]
fn bill_of_and_bare_outstanding_credit_limit_do_not_fill_total() {
    let x = bill(
        "Your credit card bill of Rs 85,000 credit limit is shown. Total due Rs 1,000. \
         Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(100_000));

    let x = bill(
        "Your credit card outstanding Rs 85,000 credit limit is shown. Total due Rs 1,000. \
         Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(100_000));
}

#[test]
fn bare_space_amounts_never_fill_fields() {
    let x = bill("Your credit card total due 4500. Minimum due 450. Due date: 10-Oct-2026.");
    assert_eq!(x.total_due_paise, None);
    assert_eq!(x.min_due_paise, None);
    assert_eq!(x.due_ms, Some(1_791_590_400_000)); // 2026-10-10 UTC

    let x = bill(
        "Your credit card total due 3 bills shown. Minimum due is Rs 100. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, None);
    assert_eq!(x.min_due_paise, Some(10_000));
}

#[test]
fn non_card_bills_are_not_card_bill() {
    for body in [
        "Your electricity bill amount is Rs 1,450. Due date: 10-Oct-2026.",
        "Your home loan bill amount is Rs 9,999. Minimum due Rs 999. Due date: 10-Oct-2026.",
        "Your gas bill total due Rs 850. Due date: 10-Oct-2026.",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "financial_unparsed", "{body} -> {o:?}");
        assert!(o.card_bill.is_none(), "{body} -> {o:?}");
        assert!(o.payment.is_none(), "{body}");
    }
}

#[test]
fn mask_long_digit_group_truncates_to_last_four() {
    let x = bill(
        "Your credit card ending in 1234567812345678 has a bill amount of Rs 1,000. \
         Minimum due Rs 100. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.account_mask.as_deref(), Some("5678"));
    assert_eq!(x.total_due_paise, Some(100_000));
}

#[test]
fn mask_bare_years_are_not_masks() {
    let x = bill(
        "HDFC Bank 2026 credit card bill amount is Rs 1,000. Minimum due Rs 100. \
         Due date: 10-Oct-2026.",
    );
    assert_eq!(x.account_mask, None, "{x:?}");

    let x = bill(
        "Your credit card 2026 bill amount is Rs 1,000. Minimum due Rs 100. \
         Due date: 10-Oct-2026.",
    );
    assert_eq!(x.account_mask, None, "{x:?}");
}

#[test]
fn mask_bullet_requires_card_context_but_keeps_anchored_form() {
    // Anchored form kept: bullet mask with card context.
    let x = bill(
        "Your credit card bill amount is Rs 1,000. Minimum due Rs 100. \
         Due date: 10-Oct-2026. Card \u{2022}\u{2022}4410.",
    );
    assert_eq!(x.account_mask.as_deref(), Some("4410"));

    // Bullet digits with no card context and no ending anchor: not a card
    // bill at all, so no mask is populated.
    let o = outcome(
        "Bill amount is Rs 1,000. Minimum due Rs 100. Due date: 10-Oct-2026. \
         \u{2022}\u{2022}2026.",
    );
    assert_ne!(o.kind, "card_bill", "{o:?}");
    assert!(o.card_bill.is_none(), "{o:?}");
}

#[test]
fn statement_date_after_due_is_skipped_for_pay_by_date() {
    let x = bill(
        "Your credit card total due Rs 500 on 01-Aug-2026 statement date, pay by 25-Aug-2026.",
    );
    assert_eq!(x.total_due_paise, Some(50_000));
    assert_eq!(x.due_ms, Some(1_787_616_000_000)); // 2026-08-25 UTC, not 01-Aug

    let x = bill(
        "Your credit card total due Rs 500. Due on 01-Aug-2026 statement date. \
         Pay by 25-Aug-2026.",
    );
    assert_eq!(x.due_ms, Some(1_787_616_000_000));
}

#[test]
fn promo_openers_with_bill_amounts_are_never_card_bill_d1() {
    // Pure-promo inputs (D1 sentence-scoping): the promo marker shares
    // the bill sentence (comma-joined), unlike the mixed opener+genuine
    // shapes covered by strong_promo_sentence_does_not_veto_genuine_bill_sentence_d1.
    for body in [
        "Claim your reward now, your credit card bill amount is Rs 999, minimum due Rs 99.",
        "Congratulations, you won a prize, your credit card bill amount is Rs 999, minimum due Rs 99.",
        "Limited period deal, your credit card bill amount is Rs 999, minimum due Rs 99.",
        "Limited period offer, your credit card bill amount is Rs 999, minimum due Rs 99.",
        "Your credit card bill amount is Rs 999, minimum due Rs 99, ApplyNow!",
        "Your credit card bill amount is Rs 999, minimum due Rs 99, apply now!",
        "Your credit card bill amount is Rs 999, minimum due Rs 99, apply-now!",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "non_financial", "{body} -> {o:?}");
        assert!(o.card_bill.is_none(), "{body} -> {o:?}");
        assert!(o.payment.is_none(), "{body}");
    }
}

#[test]
fn limit_clause_crossing_comma_vetoes_min_anchor_d2a() {
    let x = bill(
        "Your credit card bill amount is Rs 5,000. Pay at least Rs 50,000, your new credit limit. \
         Minimum due Rs 500. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(500_000));
    assert_eq!(x.min_due_paise, Some(50_000));

    let x = bill(
        "Your credit card bill amount is Rs 5,000. Pay at least Rs 50,000, earn cashback rewards. \
         Minimum due Rs 500. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.min_due_paise, Some(50_000));
}

#[test]
fn earn_cashback_sentence_does_not_veto_genuine_bill_sentence_d2b() {
    let x = bill(
        "Earn cashback on every credit card spend! Your credit card bill amount is Rs 5,000. \
         Minimum due Rs 500. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(500_000));
    assert_eq!(x.min_due_paise, Some(50_000));
    assert_eq!(x.due_ms, Some(1_791_590_400_000)); // 2026-10-10 UTC

    // Amount inside the promo sentence itself stays excluded; the genuine
    // anchored sentences after it still extract.
    let x = bill(
        "Earn cashback on your credit card bill amount of Rs 999! \
         Your credit card total due Rs 5,000. Minimum due Rs 500. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(500_000));
    assert_eq!(x.min_due_paise, Some(50_000));
}

#[test]
fn credit_card_bill_of_is_a_total_anchor_d2c() {
    let x = bill("Your Credit Card bill of INR 12,500 is generated. Due date: 15-Sep-2026.");
    assert_eq!(x.total_due_paise, Some(1_250_000));
    assert_eq!(x.due_ms, Some(1_789_430_400_000)); // 2026-09-15 UTC

    let x = bill("Your card bill of Rs 2,500 is generated. Due date: 15-Sep-2026.");
    assert_eq!(x.total_due_paise, Some(250_000));

    // Bare `bill of` with a credit-limit figure and no card-bill wording in
    // its clause is not a total anchor.
    let x = bill(
        "Your bill of Rs 85,000 credit limit is shown. Total due Rs 1,000. \
         Due date: 10-Oct-2026. Your credit card statement is ready.",
    );
    assert_eq!(x.total_due_paise, Some(100_000));
}

#[test]
fn payment_due_date_then_amount_is_total_d3() {
    // Explicitly-reported expectation change: this shape encoded total=None
    // in `bare_space_amounts_never_fill_fields`; the amount after
    // label+date is anchored and must now capture.
    let x =
        bill("Your credit card payment due 25-Aug-2026 Rs 1,000 is shown. Minimum due is Rs 100.");
    assert_eq!(x.total_due_paise, Some(100_000));
    assert_eq!(x.min_due_paise, Some(10_000));
    assert_eq!(x.due_ms, Some(1_787_616_000_000)); // 2026-08-25 UTC
}

#[test]
fn standalone_payment_due_date_then_amount_reaches_card_bill() {
    let x = bill("Your credit card payment due 25-Aug-2026 Rs 1,000.");
    assert_eq!(x.total_due_paise, Some(100_000));
    assert_eq!(x.min_due_paise, None);
    assert_eq!(x.due_ms, Some(1_787_616_000_000));
}

#[test]
fn standalone_extractor_amount_labels_reach_card_bill() {
    for label in [
        "minimum payable",
        "min\tpayable",
        "minimum payment",
        "payment of at least",
        "pay at least",
    ] {
        let x = bill(&format!("For your credit card, {label} Rs 100."));
        assert_eq!(x.min_due_paise, Some(10_000), "{label}");
        assert_eq!(x.total_due_paise, None, "{label}");
    }

    for label in ["amount payable", "payable amount", "total bill"] {
        let x = bill(&format!("Your credit card {label}: Rs 1,000."));
        assert_eq!(x.total_due_paise, Some(100_000), "{label}");
        assert_eq!(x.min_due_paise, None, "{label}");
    }
}

#[test]
fn bare_card_payment_portal_and_scorecard_are_not_card_context_d4() {
    for body in [
        "Your electricity bill amount is Rs 1,450. Pay via card payment. Due date: 10-Oct-2026.",
        "Your electricity bill amount is Rs 1,450. Pay via card portal. Due date: 10-Oct-2026.",
        "Your loan scorecard bill amount is Rs 9,999. Minimum due Rs 999. Due date: 10-Oct-2026.",
        "Your electricity bill amount is Rs 1,450. Account number 123456789012. Due date: 10-Oct-2026.",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "financial_unparsed", "{body} -> {o:?}");
        assert!(o.card_bill.is_none(), "{body} -> {o:?}");
        assert!(o.payment.is_none(), "{body}");
    }
}

#[test]
fn plain_long_ending_without_in_with_or_mask_chars_is_not_a_mask_d5() {
    let x = bill(
        "Your credit card ending 123456789012 bill amount is Rs 1,000. \
         Minimum due Rs 100. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(100_000));
    assert_eq!(x.account_mask, None, "{x:?}");

    let x = bill(
        "Your credit card bill amount is Rs 1,000. Account ending 123456789012. \
         Minimum due Rs 100. Due date: 10-Oct-2026.",
    );
    assert_eq!(x.total_due_paise, Some(100_000));
    assert_eq!(x.account_mask, None, "{x:?}");
}

#[test]
fn statement_date_after_comma_is_not_due_date_d6() {
    let x = bill(
        "Your credit card total due Rs 500 on 01-Aug-2026, statement date noted, \
         pay by 25-Aug-2026.",
    );
    assert_eq!(x.total_due_paise, Some(50_000));
    assert_eq!(x.due_ms, Some(1_787_616_000_000)); // 2026-08-25 UTC, not 01-Aug

    let x = bill("Your credit card total due Rs 500 on 01-Aug-2026, statement date noted.");
    assert_eq!(x.total_due_paise, Some(50_000));
    assert_eq!(x.due_ms, None);
}

#[test]
fn strong_promo_sentence_does_not_veto_genuine_bill_sentence_d1() {
    // Reviewer R3 repro: strong promo opener sentence, genuine bill sentence.
    let x = bill(
        "Claim your reward points today. Your credit card bill amount is Rs 999, \
         minimum due Rs 99, due on 25-Aug-2026.",
    );
    assert_eq!(x.total_due_paise, Some(99_900));
    assert_eq!(x.min_due_paise, Some(9_900));
    assert_eq!(x.due_ms, Some(1_787_616_000_000)); // 2026-08-25 UTC

    // Limit-increased sentence must not veto a later genuine bill sentence.
    let x = bill(
        "Rs 1,500.50 credit limit increased. Your credit card bill amount is Rs 999, \
         minimum due Rs 99, due on 25-Aug-2026.",
    );
    assert_eq!(x.total_due_paise, Some(99_900));
    assert_eq!(x.min_due_paise, Some(9_900));
    assert_eq!(x.due_ms, Some(1_787_616_000_000));

    // Promo sentence after the genuine bill sentences is likewise excluded.
    let x = bill(
        "Your credit card bill amount is Rs 999. Minimum due Rs 99. \
         Claim your reward points today, apply now!",
    );
    assert_eq!(x.total_due_paise, Some(99_900));
    assert_eq!(x.min_due_paise, Some(9_900));
}

#[test]
fn pure_promo_and_pure_limit_increased_stay_non_financial_d1() {
    for body in [
        // No genuine bill sentence: promo markers share the bill sentence.
        "Claim your reward points today, your credit card bill amount is Rs 999, \
         minimum due Rs 99, due on 25-Aug-2026.",
        "Your credit card bill amount is Rs 999, your credit limit has been \
         increased to Rs 2,50,000.",
        "Great news! Your credit limit on Card ending 4410 has been increased \
         to Rs 2,50,000. Click to confirm.",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "non_financial", "{body} -> {o:?}");
        assert!(o.card_bill.is_none(), "{body} -> {o:?}");
        assert!(o.payment.is_none(), "{body}");
    }
}

#[test]
fn dual_bill_card_sentence_wins_over_electricity_sentence_r4() {
    let x = bill(
        "Your electricity bill amount is Rs 1,450. Due date: 30-Aug-2026. \
         Your credit card bill amount is Rs 999. Minimum due is Rs 99. \
         Due date: 25-Aug-2026.",
    );
    assert_eq!(x.total_due_paise, Some(99_900));
    assert_eq!(x.min_due_paise, Some(9_900));
    assert_eq!(x.due_ms, Some(1_787_616_000_000)); // 2026-08-25 UTC, not 30-Aug
}

#[test]
fn electricity_via_card_and_gas_mask_are_not_card_bill_d4() {
    for body in [
        "Your electricity bill amount is Rs 1,450 via your card. Due date: 10-Oct-2026.",
        "Your gas bill total due Rs 850. Card ending 1234. Due date: 10-Oct-2026.",
        "Your gas bill amount is Rs 850 via card ending 1234. Due date: 10-Oct-2026.",
        "Your loan bill amount is Rs 9,999. Pay via credit card. Due date: 10-Oct-2026.",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "financial_unparsed", "{body} -> {o:?}");
        assert!(o.card_bill.is_none(), "{body} -> {o:?}");
        assert!(o.payment.is_none(), "{body}");
    }

    // Control: explicit credit-card phrase + mask still qualifies.
    let x = bill(
        "Your credit card bill amount is Rs 1,000. Minimum due Rs 100. \
         Due date: 10-Oct-2026. Card ending 1234.",
    );
    assert_eq!(x.total_due_paise, Some(100_000));
    assert_eq!(x.min_due_paise, Some(10_000));
    assert_eq!(x.due_ms, Some(1_791_590_400_000)); // 2026-10-10 UTC
    assert_eq!(x.account_mask.as_deref(), Some("1234"));
}
