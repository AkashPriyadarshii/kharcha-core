//! K2-2 ParseOutcome corpus: kinds, confidence, evidence snippet (§1/§1c).
//! Corpus strings reuse money_truth / k2_1c / never_book shapes.

use kharcha_core::{ParseOutcome, parse_outcome};

fn outcome(body: &str) -> ParseOutcome {
    parse_outcome(body, "AD-HDFCBK-T", 1_700_000_000_000)
}

fn booked(body: &str) -> ParseOutcome {
    let o = outcome(body);
    assert!(
        o.payment.is_some(),
        "expected booked, got kind={} reasons={:?}: {body}",
        o.kind,
        o.review_reasons
    );
    o
}

#[test]
fn debit_and_credit_kinds_book_with_payment() {
    let d = booked("₹450 paid to Swiggy using UPI UPI Ref 123456789012");
    assert_eq!(d.kind, "debit");
    assert_eq!(d.payment.as_ref().unwrap().payment.amount_paise, 45000);
    assert!(!d.payment.as_ref().unwrap().payment.is_income);
    assert!(d.card_bill.is_none());
    assert!(d.evidence_snippet.is_some());

    let c = booked("Rs 5,000 received from Akash. UPI Ref 123456789012");
    assert_eq!(c.kind, "credit");
    assert!(c.payment.as_ref().unwrap().payment.is_income);
}

#[test]
fn bill_header_spend_books_spend_not_card_bill() {
    // MED-2 (k2_1c): parse-first preserves the spend.
    let o = booked(
        "Statement generated for your Meridian Card. Total due Rs 14,200. \
         Rs 1,200 spent at Chai Point on Meridian Card. Ref 123456789012",
    );
    assert_eq!(o.kind, "debit");
    assert_eq!(o.payment.as_ref().unwrap().payment.amount_paise, 120000);
}

#[test]
fn card_bill_notice_kind_without_payment_or_snippet() {
    for body in [
        "Your Meridian Card bill amount is Rs 8,750. A payment of at least Rs 950 is expected by 20-Nov-26 to avoid a late fee.",
        "Your Credit Card bill of INR 12,500.00 is generated. Due date: 15-SEP-26.",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "card_bill", "{body}");
        assert!(o.payment.is_none(), "{body}");
        assert!(o.evidence_snippet.is_none(), "{body}");
        assert!(
            o.review_reasons.contains(&"bill_notice".to_string()),
            "{body}"
        );
    }
    // Total assertion (not kind-only) for the bare `bill of` anchor shape.
    let o = outcome("Your Credit Card bill of INR 12,500.00 is generated. Due date: 15-SEP-26.");
    assert_eq!(o.kind, "card_bill", "{o:?}");
    assert_eq!(
        o.card_bill.as_ref().and_then(|c| c.total_due_paise),
        Some(1_250_000),
        "{o:?}"
    );
}

#[test]
fn prospective_refund_is_upcoming_not_booked() {
    let o =
        outcome("Refund of Rs 250 shall be credited to your account in 2 days. Ref 123456789012");
    assert_eq!(o.kind, "upcoming");
    assert!(o.payment.is_none());
    assert!(o.evidence_snippet.is_none());
    assert!(o.review_reasons.contains(&"prospective_refund".to_string()));
}

#[test]
fn scheduled_autopay_is_upcoming() {
    let o = outcome(
        "UPI AutoPay for Netflix India debit of Rs 499.00 is scheduled on 15/10/2026, 10:00. Please ensure sufficient balance in your account.",
    );
    assert_eq!(o.kind, "upcoming");
    assert!(o.payment.is_none());
    assert!(o.review_reasons.contains(&"upcoming_notice".to_string()));
}

#[test]
fn emi_bounce_charge_only_books_debit_with_reason() {
    let o = booked(
        "Failed to debit EMI of Rs 21,400 on your loan account due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
    );
    assert_eq!(o.kind, "debit");
    assert_eq!(o.payment.as_ref().unwrap().payment.amount_paise, 59000);
    // Informational, not a review reason: no deduction, no review flag.
    assert_eq!(o.confidence, 1.0);
    assert!(
        o.info_reasons.contains(&"bounce_charge_only".to_string()),
        "{:?}",
        o.info_reasons
    );
    assert!(o.review_reasons.is_empty(), "{:?}", o.review_reasons);
    assert!(!o.payment.as_ref().unwrap().payment.needs_review);
}

#[test]
fn amount_without_verb_is_financial_unparsed() {
    let o = outcome("Your account XX1234 shows Rs 5,000 today.");
    assert_eq!(o.kind, "financial_unparsed");
    assert!(o.payment.is_none());
    assert!(o.evidence_snippet.is_none());
}

#[test]
fn otp_promo_oversize_and_chat_are_non_financial() {
    for body in [
        "OTP for Rs 4,999 at Amazon is 123456",
        "Your one-time passcode for payment of Rs 2,500 at Flipkart is 654321.",
        "Account balance enquiry: Available balance in A/c XX7788 is Rs 18,430 as of 12-Oct-26.",
        "just saying hi, see you at lunch",
        "",
    ] {
        let o = outcome(body);
        assert_eq!(o.kind, "non_financial", "{body}");
        assert!(o.payment.is_none(), "{body}");
        assert!(o.evidence_snippet.is_none(), "{body}");
    }
    // Oversize body and promotional sender short-circuit before parsing.
    let big = format!("₹450 paid to Swiggy {}", "x".repeat(17_000));
    let o = outcome(&big);
    assert_eq!(o.kind, "non_financial");
    assert!(o.review_reasons.contains(&"oversize".to_string()));

    let o = parse_outcome("₹450 paid to Swiggy using UPI", "VM-PROMO-P", 1);
    assert_eq!(o.kind, "non_financial");
    assert!(o.review_reasons.contains(&"promotional_sender".to_string()));
    assert!(o.payment.is_none());
}

#[test]
fn snippet_is_single_line_and_collapsed() {
    let o = booked("₹450   paid\n\tto  Swiggy using UPI\r\nUPI Ref 123456789012  ");
    let s = o.evidence_snippet.expect("booked snippet");
    assert!(
        !s.contains('\n') && !s.contains('\r') && !s.contains('\t'),
        "{s:?}"
    );
    assert!(!s.contains("  "), "{s:?}");
    assert_eq!(s, s.trim(), "{s:?}");
    assert!(s.chars().all(|c| !c.is_control()), "{s:?}");
}

#[test]
fn snippet_truncates_at_120_scalars_on_multibyte_boundary() {
    // Emoji-heavy booked body: truncation must land on a char boundary.
    let body = format!(
        "₹450 paid to Swiggy {} UPI Ref 123456789012",
        "😀".repeat(200)
    );
    let o = booked(&body);
    let s = o.evidence_snippet.expect("booked snippet");
    assert_eq!(s.chars().count(), 120, "{s:?}");
    assert!(!s.contains('\u{FFFD}'), "{s:?}");
    // Mixed-width run: rupee sign (3 bytes) + ascii past the cap.
    let body2 = format!(
        "Paid Rs 200 to Swiggy ₹₹₹₹ {} Ref 123456789012",
        "é".repeat(200)
    );
    let s2 = booked(&body2).evidence_snippet.expect("booked snippet");
    assert_eq!(s2.chars().count(), 120);
    assert!(!s2.contains('\u{FFFD}'));
}

#[test]
fn booked_sms_with_secret_context_drops_snippet_to_none() {
    // CVV wording the legacy parser tolerates (not in the OTP spam regex):
    // the booking stands, but the snippet must drop to None (never scrub).
    let o = booked(
        "Paid Rs 200 to Swiggy using UPI. CVV verified on card ending 4410. Ref 123456789012",
    );
    assert_eq!(o.kind, "debit");
    assert!(o.evidence_snippet.is_none(), "{:?}", o.evidence_snippet);
    // Secret context is informational: review_reasons stay the booked trio.
    assert_eq!(o.confidence, 1.0);
    assert!(
        o.info_reasons.contains(&"secret_context".to_string()),
        "{:?}",
        o.info_reasons
    );
    assert!(o.review_reasons.is_empty(), "{:?}", o.review_reasons);
    assert!(!o.payment.as_ref().unwrap().payment.needs_review);

    // Classic OTP SMS never books, so it can never carry a snippet either.
    let o = outcome(
        "OTP for transaction of INR 450.00 at Zomato is 928301. Do not share OTP with anyone.",
    );
    assert_eq!(o.kind, "non_financial");
    assert!(o.evidence_snippet.is_none());
    assert!(o.info_reasons.contains(&"secret_context".to_string()));
    assert!(!o.review_reasons.contains(&"secret_context".to_string()));
}

#[test]
fn confidence_formula_tiers_and_reasons() {
    // Strong anchors: currency amount + named merchant + ref → 1.0, no reasons.
    let strong = booked("₹450 paid to Swiggy using UPI UPI Ref 123456789012");
    assert_eq!(strong.confidence, 1.0);
    assert!(
        strong.review_reasons.is_empty(),
        "{:?}",
        strong.review_reasons
    );
    assert!(!strong.payment.as_ref().unwrap().payment.needs_review);

    // Bare amount+verb, no merchant/mask/balance corroboration → -0.25.
    let bare = booked("Rs 500 debited. Ref 123456789012");
    assert_eq!(bare.confidence, 0.75, "{:?}", bare.review_reasons);
    assert!(bare.review_reasons.contains(&"uncorroborated".to_string()));
    assert!(bare.payment.as_ref().unwrap().payment.needs_review);

    // Contextual amount (no currency symbol) → -0.15 on top of any other terms.
    let ctx = booked("Paid 450 to Swiggy via UPI. Ref 123456789012");
    assert!(
        ctx.review_reasons
            .contains(&"contextual_amount".to_string()),
        "{:?}",
        ctx.review_reasons
    );
    assert!(ctx.confidence < strong.confidence);
    assert!(ctx.confidence <= 0.85);

    for o in [&strong, &bare, &ctx] {
        assert!((0.0..=1.0).contains(&o.confidence), "{}", o.confidence);
    }
    // Compat: needsReview ≈ confidence < 0.85 || reasons non-empty (booked trio).
    for o in [&strong, &bare, &ctx] {
        let compat = o.confidence < 0.85 || !o.review_reasons.is_empty();
        assert_eq!(
            compat,
            o.payment.as_ref().unwrap().payment.needs_review,
            "{o:?}"
        );
    }
    // Non-booked tiers stay in range.
    for body in [
        "Your Credit Card bill of INR 12,500.00 is generated. Due date: 15-SEP-26.",
        "Refund of Rs 250 shall be credited to your account in 2 days. Ref 123456789012",
        "Your account XX1234 shows Rs 5,000 today.",
        "hello there",
    ] {
        let o = outcome(body);
        assert!(
            (0.0..=1.0).contains(&o.confidence),
            "{body} -> {}",
            o.confidence
        );
    }
}

#[test]
fn wrapper_parity_payment_matches_parse_capture() {
    for body in [
        "₹450 paid to Swiggy using UPI UPI Ref 123456789012",
        "Rs 5,000 received from Akash. UPI Ref 123456789012",
        "Failed to debit EMI of Rs 21,400 on your loan account due to insufficient funds. Bounce charge of Rs 590 debited. Ref 123456789012",
        "OTP for Rs 4,999 at Amazon is 123456",
        "Your Credit Card bill of INR 12,500.00 is generated. Due date: 15-SEP-26.",
        "just saying hi",
    ] {
        let o = kharcha_core::ffi::parse_capture_outcome(
            body.to_string(),
            "AD-HDFCBK-T".to_string(),
            1_700_000_000_000,
        );
        let legacy = kharcha_core::ffi::parse_capture(
            body.to_string(),
            "AD-HDFCBK-T".to_string(),
            1_700_000_000_000,
        );
        assert_eq!(o.payment, legacy, "{body}");
        assert_eq!(
            o.kind == "debit" || o.kind == "credit",
            legacy.is_some(),
            "{body}"
        );
    }
}

/// Booked template with a secret-context sentence injected (reviewer repro
/// family): whatever books, the snippet must drop to None (never a partial
/// scrub) and `secret_context` must land in `info_reasons` only.
#[test]
fn secret_context_variants_drop_snippet_to_none() {
    for secret in [
        // Whitespace / separator variants the old single-space substrings missed.
        "verification\tcode 482910",
        "verification  code 482910",
        "verification-code 482910",
        "security-code 482910",
        "pass-code 482910",
        "authentication-code 482910",
        // Missing lexicon entries.
        "PIN 1234",
        "UPI PIN 1234",
        "password 123456",
        "Password: hunter2",
        "passwd 123456",
        "token 928301",
        "authentication code 482910",
        "O.T.P 482910",
        "O T P 482910",
        // Regressions: shapes already gated must stay gated.
        "OTP 482910",
        "OTP123456",
        "passcode 123456",
        "verification code 482910",
        "CVV 123",
        "MPIN 1234",
        "TPIN 1234",
        "one time password 123456",
        "one-time password 123456",
        "secret code 482910",
        "2fa code 482910",
        "auth code 482910",
    ] {
        let body = format!("Paid Rs 200 to Swiggy using UPI. {secret}. Ref 123456789012");
        let o = outcome(&body);
        assert!(o.evidence_snippet.is_none(), "{secret}: {body}");
        assert!(
            o.info_reasons.contains(&"secret_context".to_string()),
            "{secret}: info={:?} review={:?} kind={}",
            o.info_reasons,
            o.review_reasons,
            o.kind
        );
        assert!(
            !o.review_reasons.contains(&"secret_context".to_string()),
            "{secret}: review={:?}",
            o.review_reasons
        );
    }
}

#[test]
fn footpath_cafe_booked_keeps_snippet() {
    // `otp` inside `Footpath` is a substring false positive under the old
    // gate; token-boundary matching must keep the snippet.
    let o = booked("Paid Rs 200 to Footpath Cafe using UPI. Ref 123456789012");
    assert_eq!(o.kind, "debit");
    assert!(o.evidence_snippet.is_some(), "{:?}", o.evidence_snippet);
    assert!(!o.info_reasons.contains(&"secret_context".to_string()));
}

#[test]
fn income_fallback_merchant_sets_flag_and_deducts() {
    let o =
        booked("Rs 900 received for services rendered by Client Services Ltd. Ref 123456789012");
    assert_eq!(o.kind, "credit", "{o:?}");
    assert_eq!(
        o.payment.as_ref().unwrap().payment.merchant,
        "Services rendered"
    );
    assert_eq!(o.confidence, 0.80, "{:?}", o.review_reasons);
    assert!(
        o.review_reasons.contains(&"fallback_merchant".to_string()),
        "{:?}",
        o.review_reasons
    );
    assert!(o.payment.as_ref().unwrap().payment.needs_review);
}

#[test]
fn letter_spaced_long_secrets_drop_snippet_to_none() {
    for secret in [
        "p a s s w o r d 123456",
        "p a s s c o d e 123456",
        "t o k e n 928301",
        "p a s s w d 123456",
        "p a s s w o r d 1 2 3 4 5 6",
    ] {
        let body = format!("Paid Rs 200 to Swiggy using UPI. {secret}. Ref 123456789012");
        let o = booked(&body);
        assert!(o.evidence_snippet.is_none(), "{secret}: {body}");
        assert!(
            o.info_reasons.contains(&"secret_context".to_string()),
            "{secret}: info={:?} kind={}",
            o.info_reasons,
            o.kind
        );
    }
}

#[test]
fn spaced_initials_controls_keep_snippet() {
    for body in [
        "Paid Rs 200 to A B C Store using UPI. Ref 123456789012",
        "Paid Rs 200 to Footpath Cafe using UPI. Ref 123456789012",
        "Paid Rs 200 to Potato Cafe using UPI. Ref 123456789012",
    ] {
        let o = booked(body);
        assert!(
            o.evidence_snippet.is_some(),
            "{body}: {:?}",
            o.evidence_snippet
        );
        assert!(
            !o.info_reasons.contains(&"secret_context".to_string()),
            "{body}: {:?}",
            o.info_reasons
        );
    }
}

#[test]
fn secret_context_alongside_trio_splits_reason_fields() {
    // Uncorroborated bare debit + CVV wording: trio in review_reasons,
    // secret in info_reasons, compat formula reads review_reasons only.
    let o = booked("Rs 500 debited. CVV verified on card. Ref 123456789012");
    assert_eq!(o.confidence, 0.75, "{:?}", o.review_reasons);
    assert_eq!(o.review_reasons, vec!["uncorroborated".to_string()]);
    assert_eq!(o.info_reasons, vec!["secret_context".to_string()]);
    assert!(o.evidence_snippet.is_none());
    assert!(o.payment.as_ref().unwrap().payment.needs_review);
}
