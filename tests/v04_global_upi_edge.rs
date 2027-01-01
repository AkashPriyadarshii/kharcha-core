use kharcha_core::banks::global_banks::parse_global_bank_sms;
use kharcha_core::dlt::contains_otp;
use kharcha_core::outcome::parse_outcome;

#[test]
fn one_time_cafe_is_not_flagged_as_otp() {
    assert!(!contains_otp(
        "Rs 150 debited from A/c XX1234 at One Time Cafe"
    ));
    assert!(contains_otp(
        "Use One-Time Password 445566 for your purchase of Rs 999"
    ));
    assert!(contains_otp(
        "Your one time password is 123456. Do not share."
    ));
}

#[test]
fn upi_lite_topup_is_not_booked_as_expense() {
    let out = parse_outcome(
        "Your A/c XX9912 debited by Rs.1,000 on 12-Oct-26 towards UPI LITE top-up. Ref no 429212345678.",
        "VM-SBIUPI-S",
        1_700_000_000_000,
    );
    assert!(
        out.payment.is_none(),
        "UPI Lite top-up must not book as expense: {:?}",
        out.payment
    );
}

#[test]
fn axis_slash_dash_balance_keeps_real_debit() {
    let out = parse_outcome(
        "INR 500.00 debited from A/c XX1234 on 12-Jan-27 Info: UPI/501234567890/SWIGGY. Avl Bal INR 10000/-",
        "VM-AXISBK-S",
        1_700_000_000_000,
    );
    let tx = out.payment.expect("Axis debit with /- balance must book");
    assert_eq!(tx.payment.amount_paise, 50_000);
    assert!(!tx.payment.is_income);
}

#[test]
fn credit_line_alert_masks_available_limit() {
    let out = parse_outcome(
        "Rs.750.00 debited from Credit Line XX4321 at Zomato. Avl Lmt: Rs.49,250.00. Ref 501234567899",
        "AD-HDFCBK-S",
        1_700_000_000_000,
    );
    let tx = out.payment.expect("credit line spend must book");
    assert_eq!(tx.payment.amount_paise, 75_000);
    assert_ne!(tx.payment.amount_paise, 4_925_000);
}

#[test]
fn mpesa_sms_extracts_tx_amount_not_balance_or_fee() {
    let tx = parse_global_bank_sms(
        "MPESA",
        "QK12AB34CD Confirmed. Ksh1,500.00 sent to ACME SHOP on 15/1/27. New M-PESA balance is Ksh12,450.00. Transaction cost, Ksh27.00.",
    )
    .expect("M-Pesa debit must parse");
    assert_eq!(tx.amount_paise, 150_000);
    assert!(!tx.is_income);
    assert_eq!(tx.balance_paise, Some(1_245_000));
}
