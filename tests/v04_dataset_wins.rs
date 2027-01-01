use kharcha_core::outcome::parse_outcome;

#[test]
fn parses_union_bank_colon_currency_separator() {
    let out = parse_outcome(
        "A/c *9172 Debited for Rs:50.00 on 11-08-2026 19:44:40 by Mob Bk ref no 123456789007 Avl Bal Rs:1870.55. -Union Bank",
        "AD-UNIONB-S",
        1_700_000_000_000,
    );
    let tx = out.payment.expect("Union Bank Rs:50.00 debit must book");
    assert_eq!(tx.payment.amount_paise, 5_000);
    assert!(!tx.payment.is_income);
    assert_eq!(tx.payment.account_mask.as_deref(), Some("9172"));
}

#[test]
fn rejects_loyalty_bonus_and_recharge_promo_traps() {
    for (sender, body) in [
        (
            "VM-BRANDS-S",
            "Rs.250 credited as FREE UNLIMITED Cash Points in your account to shop at UNLIMITED Fashion Store.",
        ),
        (
            "AD-WALLET-S",
            "Rs.51 Welcome Bonus CREDITED! Sign up for wallet now to unlock rewards.",
        ),
        (
            "JD-LOANAD-S",
            "Your A/c can be credited with Rs.3,99,999* Instant transfer! Secure and hassle-free Loan.",
        ),
        (
            "AX-TELECM-S",
            "Rs299 recharged! Enjoy Unlimited Calls+4GB/Day. Valid for 28 Days. Your 1 yr OTT subscription credited! To activate, click example.invalid",
        ),
    ] {
        let out = parse_outcome(body, sender, 1_700_000_000_000);
        assert!(
            out.payment.is_none(),
            "spam/promo trap booked for {sender}: {:?} | {body}",
            out.payment
        );
    }
}

#[test]
fn parses_spaced_account_mask_and_credit_with_has_sent() {
    let spaced = parse_outcome(
        "Rs.500.00 debited from A/c XX XX 1234 at Swiggy. UPI Ref 634212345611",
        "AD-HDFCBK-S",
        1_700_000_000_000,
    );
    let tx = spaced.payment.expect("spaced mask debit must book");
    assert_eq!(tx.payment.account_mask.as_deref(), Some("1234"));
    assert_eq!(tx.payment.amount_paise, 50_000);

    let credit = parse_outcome(
        "RAHUL SHARMA has sent Rs.500.00 to your A/c XX1234. Amount credited on 08-12-26. UPI Ref 634212345612",
        "VM-SBIUPI-S",
        1_700_000_000_000,
    );
    let ctx = credit.payment.expect("has sent to your A/c must book");
    assert!(ctx.payment.is_income, "incoming P2P credit must be income");
    assert_eq!(ctx.payment.amount_paise, 50_000);
}

#[test]
fn preserves_vpa_starting_with_x() {
    let out = parse_outcome(
        "Rs.250.00 debited from A/c XX1234 to x99@oksbi on 12-01-27. UPI Ref 634212345613",
        "VM-HDFCBK-S",
        1_700_000_000_000,
    );
    let tx = out.payment.expect("x99@oksbi debit must book");
    assert_eq!(tx.payment.amount_paise, 25_000);
    assert_ne!(tx.payment.merchant, "Unknown");
}

#[test]
fn real_debits_with_loan_or_loyalty_footer_still_book() {
    for (sender, body, amt) in [
        (
            "AD-HDFCBK-S",
            "Rs 5,000 debited from A/c XX1234 towards Personal Loan EMI. Ref 634212345620",
            500_000,
        ),
        (
            "VM-HDFCBK-S",
            "Rs 500 spent on HDFC Card XX1234 at Swiggy. You earned 10 cash points.",
            50_000,
        ),
    ] {
        let out = parse_outcome(body, sender, 1_700_000_000_000);
        let tx = out.payment.expect("real debit must not be dropped");
        assert_eq!(tx.payment.amount_paise, amt);
        assert!(!tx.payment.is_income);
    }
}
