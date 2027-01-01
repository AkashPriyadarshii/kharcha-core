use kharcha_core::engine::resolve_bank_from_sender;
use kharcha_core::ffi::{detect_currency, detect_fx_pair, minor_unit_decimals};
use kharcha_core::outcome::parse_outcome;

#[test]
fn dlt_sender_spoofs_never_resolve_to_banks() {
    assert_eq!(resolve_bank_from_sender("VM-FEDEX-S"), None);
    assert_eq!(resolve_bank_from_sender("AD-BOBBLE-S"), None);
    assert_eq!(resolve_bank_from_sender("VK-AUBERG-T"), None);
    assert_eq!(resolve_bank_from_sender("JD-ICIPRU-T"), None);

    // Kasikornbank (KBANK) must NOT resolve to Kotak.
    assert_ne!(resolve_bank_from_sender("KBANK"), Some("Kotak"));
    assert_eq!(resolve_bank_from_sender("KBANK"), Some("Kasikornbank"));

    // Legit senders still resolve cleanly.
    assert_eq!(resolve_bank_from_sender("AD-HDFCBK-S"), Some("HDFC"));
    assert_eq!(resolve_bank_from_sender("VM-ICICIB-T"), Some("ICICI"));
    assert_eq!(
        resolve_bank_from_sender("AX-AIRBNK-S"),
        Some("Airtel Payments Bank")
    );
    assert_eq!(resolve_bank_from_sender("VM-SCAPIA-T"), Some("Scapia"));
}

#[test]
fn scouted_non_transaction_traps_never_book() {
    for (sender, body) in [
        (
            "VM-HDFCBK-T",
            "Your weekly spend summary: you spent Rs.7,320.00 on your HDFC card.",
        ),
        (
            "AD-ICICIB-S",
            "You have spent Rs.45,000 on your ICICI card this month.",
        ),
        (
            "VM-ZOMATO-S",
            "Paid too much for dinner? Get Rs.100 off your next order.",
        ),
        (
            "AD-AMAZON-S",
            "We have sent you a coupon worth Rs.500 for your next purchase.",
        ),
        (
            "AD-HDFCBK-S",
            "Cheque no. 123456 for Rs.25,000.00 deposited on 12-Jan-27 returned unpaid.",
        ),
        (
            "VM-AXISBK-S",
            "Auto debit of Rs.999.00 not processed as bill already paid.",
        ),
    ] {
        let out = parse_outcome(body, sender, 1_700_000_000_000);
        assert!(
            out.payment.is_none(),
            "non-txn trap booked for {sender}: {:?} | {body}",
            out.payment
        );
    }
}

#[test]
fn currency_ffi_helpers_enforce_caps_and_decimals() {
    assert_eq!(detect_currency("Paid USD 42.50 at Acme".to_string()), "USD");
    assert_eq!(detect_currency("No currency marker".to_string()), "INR");
    assert_eq!(
        detect_fx_pair("Spent AED 100.00 (INR 2,250.00) on card".to_string()),
        Some(vec!["AED".to_string(), "INR".to_string()])
    );
    assert_eq!(minor_unit_decimals("JPY".to_string()), 0);
    assert_eq!(minor_unit_decimals("KWD".to_string()), 3);
    assert_eq!(minor_unit_decimals("INR".to_string()), 2);

    // Oversize input falls back cleanly under C5 cap.
    let huge = "USD ".repeat(5_000);
    assert_eq!(detect_currency(huge.clone()), "INR");
    assert_eq!(detect_fx_pair(huge), None);
}
