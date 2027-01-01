//! Regression tests for v0.4 bank SMS pattern hardening.
//! All sample messages are masked/synthetic (no personal data).

use kharcha_core::parser::parse_upi_notification;

fn parsed(text: &str) -> kharcha_core::parser::ParsedPayment {
    parse_upi_notification(text).unwrap_or_else(|| panic!("expected parse for: {text}"))
}

#[test]
fn credit_limit_clauses_never_become_transaction_amount() {
    // Limit-only messages must not be picked up by fallback/contextual extractors.
    for msg in [
        "Credit card XX1234 spent alert. Avl Limit: Rs 48,750.00",
        "Your card XX1234 has a payment update. Avail Lmt: INR 1,12,300.00",
        "Card XX1234 debited alert. Available Limit is Rs. 62,762.76",
        "Credit card XX1234 paid alert. Avl. Limit INR 95,000.00",
    ] {
        assert!(
            parse_upi_notification(msg).is_none(),
            "credit limit should not book as transaction amount: {msg}"
        );
    }

    // Real spend alongside a credit-limit clause keeps the spend amount and balance.
    let p = parsed(
        "Alert: Rs 1,250.00 spent on HDFC Credit Card XX1234 at Swiggy. Avl Limit: Rs 48,750.00",
    );
    assert_eq!(p.amount_paise, 125_000);
    assert_eq!(p.balance_paise, Some(4_875_000));
    assert_eq!(p.merchant, "Swiggy");
}

#[test]
fn ad_atmsbi_s_rejects_terminal_id_and_extracts_transaction_number() {
    let p = parsed(
        "Dear Customer, transaction number 612345678901 for Rs.500.00 by SBI Debit Card 1234 done at 0012345678 on 01Jan27 at 12:34:56. Avl Bal Rs.10,000.00",
    );
    assert_eq!(p.amount_paise, 50_000);
    assert!(!p.is_income);
    assert_eq!(p.merchant, "Unknown");
    assert_eq!(p.upi_ref.as_deref(), Some("612345678901"));
    assert_eq!(p.balance_paise, Some(1_000_000));

    // UPI/P2P 10-digit numeric payee continues to be kept.
    let upi = parsed("Paid Rs 500 to 9876543210 via UPI. Ref 111122223333");
    assert_eq!(upi.merchant, "9876543210");
}

#[test]
fn ad_sbyono_s_stops_merchant_at_ac_and_dt() {
    let p = parsed(
        "Dear Customer, Rs.2,500.00 transferred to Ramesh Kumar Ac Xx1234 dt 01.01.27. Ref 612345678902",
    );
    assert_eq!(p.amount_paise, 250_000);
    assert!(!p.is_income);
    assert_eq!(p.merchant, "Ramesh Kumar");
    assert_eq!(p.upi_ref.as_deref(), Some("612345678902"));

    // Words containing "ac" or "dt" inside the name must not be truncated.
    let p2 = parsed("Paid Rs.1,000.00 to Academy DTDC dt 01.01.27 via UPI");
    assert_eq!(p2.merchant, "Academy DTDC");
}

#[test]
fn ax_cbssbi_s_allows_honorific_in_fallback_merchant() {
    let p = parsed(
        "Your A/c XX1234 is credited with Rs.1,500.00 on 01Jan27 from Mrs. Priya. Avl Bal Rs.12,345.00",
    );
    assert!(p.is_income);
    assert_eq!(p.amount_paise, 150_000);
    assert_eq!(p.merchant, "Priya");
    assert_eq!(p.balance_paise, Some(1_234_500));

    let p_mr = parsed("Rs 800 credited to A/c XX1234 from Mr. Sharma. Avl Bal Rs 5,000");
    assert_eq!(p_mr.merchant, "Sharma");

    let p_ms = parsed("Rs 800 credited to A/c XX1234 from Ms. Anita. Avl Bal Rs 5,000");
    assert_eq!(p_ms.merchant, "Anita");

    let p_dr = parsed("Rs 800 credited to A/c XX1234 from Dr. Rao. Avl Bal Rs 5,000");
    assert_eq!(p_dr.merchant, "Rao");
}

#[test]
fn upi_ref_bare_skips_voice_and_refund_reference_numbers() {
    let jio = parsed("Rs 599.00 paid for JioFixedVoice Number 912212345678 via UPI. Thank you.");
    assert_eq!(jio.amount_paise, 59_900);
    assert_eq!(jio.upi_ref, None);

    let refund = parsed(
        "Your refund of Rs.450.00 is credited to A/c XX1234. Refund reference 123456789012.",
    );
    assert!(refund.is_income);
    assert_eq!(refund.amount_paise, 45_000);
    assert_eq!(refund.upi_ref, None);

    // Real bare 12-digit UTR/ref near "ref" still extracts.
    let real = parsed("Rs 300.00 debited from A/c XX1234. Ref no is 429012345678");
    assert_eq!(real.upi_ref.as_deref(), Some("429012345678"));
}
