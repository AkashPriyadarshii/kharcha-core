//! Adversarial timing probes for the standard-regex migration: long
//! delimiter-less / digit-run bodies must complete quickly (linear-time
//! engine; finishing at all is the proof, the elapsed assert is generous),
//! plus behaviour pins for the post-match exclusion filters that replaced
//! the leading negative lookaheads.

use std::time::{Duration, Instant};

use kharcha_core::{is_non_transaction, parse_upi_notification};

fn parse_timed(text: &str) -> (kharcha_core::ParsedPayment, Duration) {
    let start = Instant::now();
    let parsed = parse_upi_notification(text).expect("should still parse");
    (parsed, start.elapsed())
}

#[test]
fn long_merchant_without_delimiter_completes_quickly() {
    let text = format!("Paid Rs 500 to {}", "a".repeat(5000));
    let (parsed, elapsed) = parse_timed(&text);
    assert_eq!(parsed.amount_paise, 50000);
    assert_eq!(parsed.merchant, "Unknown");
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn long_digit_run_recipient_completes_quickly() {
    let text = format!("Paid Rs 500 to {}@upi", "1".repeat(5000));
    let (parsed, elapsed) = parse_timed(&text);
    assert_eq!(parsed.merchant, "Unknown");
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn long_bank_narration_completes_quickly() {
    let text = format!(
        "Rs 500 debited from A/c XX1234 UPI/DR/123456789012/{} Avl Bal Rs 100",
        "ab".repeat(2500)
    );
    let (parsed, elapsed) = parse_timed(&text);
    assert!(parsed.merchant.chars().count() <= 70, "{}", parsed.merchant);
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn long_non_transaction_body_completes_quickly() {
    let text = format!("recharge {}", "a".repeat(5000));
    let start = Instant::now();
    assert!(!is_non_transaction(&text));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn credited_by_excluded_word_is_not_a_merchant() {
    let parsed = parse_upi_notification("Rs 500 credited by you to your account")
        .expect("income credit should parse");
    assert!(parsed.is_income);
    assert_eq!(parsed.merchant, "Unknown");
}

#[test]
fn excluded_first_credited_by_recovers_second_sender() {
    let text = "Rs 500 credited by your bank. \
        Amount credited by Rahul Verma via UPI. UPI Ref 123456789012";
    let parsed = parse_upi_notification(text).expect("income credit should parse");
    assert_eq!(parsed.merchant, "Rahul Verma");
}

#[test]
fn ten_digit_recipient_is_kept() {
    let parsed = parse_upi_notification("Paid Rs 500 to 9876543210 via UPI").expect("should parse");
    assert_eq!(parsed.merchant, "9876543210");
}

#[test]
fn seven_digit_recipient_is_rejected() {
    let parsed = parse_upi_notification("Paid Rs 500 to 1234567 via UPI").expect("should parse");
    assert_eq!(parsed.merchant, "Unknown");
}

#[test]
fn eleven_digit_handle_recipient_maps_to_unknown() {
    // The RECIPIENT `@` exception lets the guard pass, but clean_merchant's
    // generic-name filter (11+ digits) still maps the bare number to
    // Unknown — verified identical on the previous engine.
    let parsed =
        parse_upi_notification("Paid Rs 500 to 98765432101@okhdfc via UPI").expect("should parse");
    assert_eq!(parsed.merchant, "Unknown");
}

#[test]
fn eleven_digit_recipient_without_handle_is_rejected() {
    let parsed =
        parse_upi_notification("Paid Rs 500 to 12345678901 via UPI").expect("should parse");
    assert_eq!(parsed.merchant, "Unknown");
}

#[test]
fn yourself_is_not_excluded_by_your_word_boundary() {
    let parsed =
        parse_upi_notification("Paid Rs 500 to Yourself Kumar via UPI").expect("should parse");
    assert_eq!(parsed.merchant, "Yourself Kumar");
}

#[test]
fn direct_payee_excluded_word_is_not_a_merchant() {
    let parsed = parse_upi_notification("Transferred Rs 500 Via UPI Ref 123456789012")
        .expect("should parse");
    assert_eq!(parsed.merchant, "Unknown");
}
