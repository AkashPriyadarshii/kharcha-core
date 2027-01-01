use kharcha_core::dlt::{
    NotificationSource, SenderTrust, contains_otp, notification_source, sender_trust_class_v2,
};
use kharcha_core::outcome::{CaptureChannel, CaptureInputV2, EvidencePolicy, parse_outcome_v2};

#[test]
fn sender_trust_v2_matches_expected_classes() {
    assert_eq!(sender_trust_class_v2("AD-HDFCBK-S"), SenderTrust::Bank);
    assert_eq!(
        sender_trust_class_v2("VM-ZOMATO-T"),
        SenderTrust::Commercial
    );
    assert_eq!(sender_trust_class_v2("AD-MYNTRA-P"), SenderTrust::Untrusted);
    assert_eq!(sender_trust_class_v2("9876543210"), SenderTrust::Untrusted);
    assert_eq!(sender_trust_class_v2(""), SenderTrust::Untrusted);
}

#[test]
fn notification_source_classifies_known_packages() {
    assert_eq!(
        notification_source("com.google.android.apps.nbu.paisa.user"),
        Some(NotificationSource::Upi)
    );
    assert_eq!(
        notification_source("com.snapwork.hdfc"),
        Some(NotificationSource::Bank)
    );
    assert_eq!(
        notification_source("com.dreamplug.androidapp"),
        Some(NotificationSource::Card)
    );
    assert_eq!(
        notification_source("com.application.zomato"),
        Some(NotificationSource::Ecommerce)
    );
    assert_eq!(notification_source("com.random.unknown"), None);
}

#[test]
fn contains_otp_catches_standard_phrases() {
    assert!(contains_otp(
        "Your OTP for Rs 500 transaction is 123456. Do not share."
    ));
    assert!(contains_otp("Use verification code 889911 to login"));
    assert!(!contains_otp("Rs 500 debited from A/c XX1234 to Zomato"));
}

#[test]
fn parse_outcome_v2_merges_gpay_title_only_notification() {
    let input = CaptureInputV2 {
        body: "Tap to view.".to_string(),
        sender: String::new(),
        timestamp_ms: 1_700_000_000_000,
        channel: CaptureChannel::Notification {
            package: "com.google.android.apps.nbu.paisa.user".to_string(),
            title: "₹150 paid to Chai Corner".to_string(),
            big_text: String::new(),
        },
        evidence_policy: EvidencePolicy::Full,
    };
    let out = parse_outcome_v2(&input);
    let tx = out.payment.expect("title-only GPay payment must book");
    assert_eq!(tx.payment.amount_paise, 15000);
    assert!(!tx.payment.is_income);
}

#[test]
fn evidence_policy_controls_snippet_and_redacts_digits() {
    let base = |policy| CaptureInputV2 {
        body: "Rs 500 debited from A/c XX1234 to Zomato. UPI Ref 339912345678".to_string(),
        sender: "VM-HDFCBK-T".to_string(),
        timestamp_ms: 1_700_000_000_000,
        channel: CaptureChannel::Sms,
        evidence_policy: policy,
    };

    let off = parse_outcome_v2(&base(EvidencePolicy::Off));
    assert_eq!(off.evidence_snippet, None);

    let redacted = parse_outcome_v2(&base(EvidencePolicy::RedactedOnly));
    let rs = redacted.evidence_snippet.expect("redacted snippet present");
    assert!(!rs.contains("339912345678"), "digits must be masked: {rs}");
    assert!(rs.contains('*'));

    let full = parse_outcome_v2(&base(EvidencePolicy::Full));
    assert!(full.evidence_snippet.unwrap().contains("Zomato"));
}

#[test]
fn zero_width_split_secret_suppresses_snippet() {
    let input = CaptureInputV2 {
        body: "Rs 500 debited from A/c XX1234 to Zomato. O\u{200B}T\u{200C}P 123456".to_string(),
        sender: "VM-HDFCBK-T".to_string(),
        timestamp_ms: 1_700_000_000_000,
        channel: CaptureChannel::Sms,
        evidence_policy: EvidencePolicy::Full,
    };
    let out = parse_outcome_v2(&input);
    assert!(out.evidence_snippet.is_none());
    assert!(out.info_reasons.contains(&"secret_context".to_string()));
}

#[test]
fn real_world_dlt_templates_behave_correctly() {
    use kharcha_core::outcome::parse_outcome;

    // Airtel Bank regulatory/service notice carrying "Rs 100" must not book.
    let notice = parse_outcome(
        "Important: Effective 1 Jan 27, SMS alerts will be sent only for txns above Rs 100. No charges will apply for these SMSs.",
        "AX-AIRBNK-S",
        1_700_000_000_000,
    );
    assert!(
        notice.payment.is_none(),
        "SMS alert threshold notice must not book: {:?}",
        notice.payment
    );

    // BOB UPI debit via BOBSMS must book as debit.
    let bob_dr = parse_outcome(
        "Rs.500.00 Dr. from A/C XXXXXX1234 and Cr. to shop@axl. Ref:123456789012. AvlBal:Rs1000.00. Not you? Call 1800-BOB",
        "JX-BOBSMS-S",
        1_700_000_000_000,
    );
    let tx = bob_dr.payment.expect("BOBSMS debit must book");
    assert_eq!(tx.payment.amount_paise, 50000);
    assert!(!tx.payment.is_income);

    // BOB UPI credit via BOBSMS must book as credit.
    let bob_cr = parse_outcome(
        "Dear BOB UPI User: Your account is credited with INR 250.00 on 01-01-27 10:00:00 PM by UPI Ref No 123456789012; AvlBal: Rs1250.00 - BOB",
        "AD-BOBSMS-S",
        1_700_000_000_000,
    );
    let tx = bob_cr.payment.expect("BOBSMS credit must book");
    assert_eq!(tx.payment.amount_paise, 25000);
    assert!(tx.payment.is_income);

    // Swiggy refund reference notice must NOT book as income.
    let swiggy_ref = parse_outcome(
        "Dear Swiggy customer, your refund reference number for Rs 250 is 1234-5678-R1. https://r.swiggy.com/refunds",
        "TX-SWIGGY-S",
        1_700_000_000_000,
    );
    assert!(
        swiggy_ref.payment.is_none(),
        "refund reference notice must not book: {:?}",
        swiggy_ref.payment
    );

    // Biller payment confirmations must NEVER book as income.
    for (sender, body) in [
        (
            "JX-JioPay-S",
            "Dear Customer, Payment of Rs. 999.00 for your JioHome connection through UPI Payments has been received on 01-Jan-27.",
        ),
        (
            "JA-JIOFBR-S",
            "Dear Customer, We have received a payment of Rs. 999.00 for your JioFiber connection via UPI Payments on 01-Jan-27. Please ignore to continue enjoying JioFiber services.",
        ),
        (
            "JX-PIGIMS-S",
            "Dear User, Payment of Rs. 500.00 received against Bill No. 12/34 on 01/01/27 10:00:00 AM. IGIMS Patna",
        ),
    ] {
        let out = parse_outcome(body, sender, 1_700_000_000_000);
        if let Some(p) = out.payment {
            assert!(
                !p.payment.is_income,
                "biller receipt must never book as income for {sender}: {:?}",
                p.payment
            );
        }
    }
}
