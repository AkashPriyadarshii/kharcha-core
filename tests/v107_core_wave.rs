//! v1.0.7 Wave Core corpus: JioAutoPay direction (C1), staged signals
//! (C2), booking-gate hardening (C3), corpus gaps (C4), FFI caps (C5),
//! lazy lowercase (C6), batch outcomes (C7).
//! All SMS strings below are synthetic reconstructions; no real SMS data.

use kharcha_core::{parse, parse_outcome, parse_upi_notification};

// ---- C1: credited-to-merchant/biller must not book as income ----------

#[test]
fn jio_autopay_pair_debit_leg_books_expense_credited_leg_not_income() {
    // Debit leg (bank SMS): books expense.
    let debit = parse(
        "Rs.931.51 debited from A/c XX1234 towards MYJIO. Ref 123456789099",
        "AD-SBIINB-S",
        1_700_000_000_000,
    )
    .expect("debit leg books");
    assert_eq!(debit.payment.amount_paise, 93_151);
    assert!(!debit.payment.is_income);

    // Credited-to-biller leg (UPI AutoPay completion wording, no spend
    // verb, non-account target): must NOT book as income.
    let leg = parse_upi_notification(
        "Rs931.51 credited to JioAutoPay. AutoPay successful. Ref 123456789012",
    )
    .expect("credited-to-biller leg still parses as a spend-side capture");
    assert_eq!(leg.amount_paise, 93_151);
    assert!(!leg.is_income, "credited to <biller> is not user income");

    let outcome = parse_outcome(
        "Rs931.51 credited to JioAutoPay. AutoPay successful. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(outcome.kind, "debit");
}

#[test]
fn genuine_refund_to_account_still_books_income() {
    // Negative case: refund wording + account target credit for real.
    for sms in [
        "Rs931.51 refund credited to your account from Jio. Ref 123456789012",
        "Rs 931.51 refunded to your A/c XX1234. Ref 123456789012",
        "INR 450.00 credited to Credit Card XX9900 on 20-Sep-26 towards refund from SWIGGY. Avail Lmt: INR 1,12,750.00.",
    ] {
        let p = parse_upi_notification(sms).unwrap_or_else(|| panic!("expected booking: {sms}"));
        assert!(p.is_income, "genuine refund must stay income: {sms}");
    }
}

#[test]
fn credited_to_wallet_and_to_you_still_book_income() {
    // Account-ish targets stay income (existing corpus shapes).
    let wallet = parse_upi_notification("Cashback of ₹50 credited to your Paytm wallet").unwrap();
    assert!(wallet.is_income);

    let to_you = parse_upi_notification("Rs 500 credited to you by Meena Kapoor. Ref 123456789012")
        .unwrap_or_else(|| panic!("expected booking"));
    assert!(to_you.is_income);

    // Deposited to a named bank (bullet mask) is the user's own account.
    let bank = parse_upi_notification(
        "₹2,500.00 received from Anita Roy. Deposited to Axis Bank ••••4321",
    )
    .unwrap_or_else(|| panic!("expected booking"));
    assert!(bank.is_income);
}

#[test]
fn credited_to_biller_with_payment_word_is_not_income() {
    let p = parse_upi_notification(
        "Rs 499 credited to FitPro Gym. Payment successful. Ref 123456789012",
    )
    .unwrap_or_else(|| panic!("expected booking"));
    assert_eq!(p.amount_paise, 49_900);
    assert!(!p.is_income);
}

// ---- C2: staged signals (info-only, no new kind, compat invariant) -----

#[test]
fn reversal_completed_credit_carries_reversal_info_reason() {
    let o = parse_outcome(
        "Rs 5000 reversed to your account. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "credit");
    assert!(o.info_reasons.contains(&"reversal".to_string()), "{o:?}");
    assert!(!o.review_reasons.contains(&"reversal".to_string()));
    // Compat invariant: info codes never feed needsReview.
    let p = o.payment.as_ref().expect("booked");
    let compat = o.confidence < 0.85 || !o.review_reasons.is_empty();
    assert_eq!(compat, p.payment.needs_review, "{o:?}");
}

#[test]
fn direction_ambiguous_info_when_receive_and_spend_verbs_coexist() {
    // "payment … is received …": both verb families present, resolved by
    // the biller-receipt override. Signal is staged as info (no deduction).
    let o = parse_outcome(
        "Dear Customer, payment of Rs. 931.51 is received for Airtel 9876543210. Download the payment receipt: https://airtel.in/r",
        "AD-AIRBIL-S",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "debit");
    assert!(
        o.info_reasons.contains(&"direction_ambiguous".to_string()),
        "{o:?}"
    );
}

#[test]
fn clean_debit_and_refund_carry_no_staged_signals() {
    let o = parse_outcome(
        "₹450 paid to Swiggy using UPI. UPI Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "debit");
    assert!(!o.info_reasons.contains(&"direction_ambiguous".to_string()));
    assert!(!o.info_reasons.contains(&"reversal".to_string()));

    // Refund wording is not reversal wording.
    let r = parse_outcome(
        "Rs 250 refunded to your account. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(r.kind, "credit");
    assert!(!r.info_reasons.contains(&"reversal".to_string()), "{r:?}");
}

// ---- C3: booking-gate hardening (sender trust wired into booking) ------

#[test]
fn bank_and_commercial_and_absent_senders_book_per_existing_rules() {
    let body = "INR 450.00 debited for SWIGGY. UPI Ref 123456789012";
    for sender in ["AD-HDFCBK-S", "AD-BLUEKART-T", "com.example.pay"] {
        let o = parse_outcome(body, sender, 1_700_000_000_000);
        assert_eq!(o.kind, "debit", "sender {sender}");
        assert!(o.payment.is_some(), "sender {sender}");
    }
    // Absent/blank sender: existing rules (direct-parser parity).
    let o = parse_outcome(body, "", 1_700_000_000_000);
    assert_eq!(o.kind, "debit");
    assert!(o.payment.is_some());
    assert!(parse(body, "", 1_700_000_000_000).is_some());
}

#[test]
fn untrusted_personal_number_hdfc_copy_never_books() {
    // Phishing copy: genuine-looking HDFC body from a personal number.
    let body = "INR 450.00 debited for SWIGGY. UPI Ref 123456789012";
    for sender in ["+919876543210", "9876543210", "+91 98765 43210", "56767"] {
        assert_eq!(
            kharcha_core::ffi::sender_trust_class(sender.to_string()),
            "untrusted",
            "sender {sender}"
        );
        assert!(
            parse(body, sender, 1_700_000_000_000).is_none(),
            "untrusted sender must never book: {sender}"
        );
        let o = parse_outcome(body, sender, 1_700_000_000_000);
        assert_eq!(o.kind, "financial_unparsed", "sender {sender}: {o:?}");
        assert!(o.payment.is_none(), "sender {sender}");
    }
}

#[test]
fn promo_sender_still_dropped_and_lookalike_dlt_is_commercial() {
    let body = "INR 450.00 debited for SWIGGY. UPI Ref 123456789012";
    let o = parse_outcome(body, "VM-PROMO-P", 1_700_000_000_000);
    assert_eq!(o.kind, "non_financial");
    assert!(o.review_reasons.contains(&"promotional_sender".to_string()));

    // Lookalike header is commercial (not bank, not untrusted): books.
    let o = parse_outcome(body, "AD-HDFCBKX-S", 1_700_000_000_000);
    assert_eq!(o.kind, "debit", "{o:?}");
}

// ---- C4a: BOB balance-fragment-as-amount shapes (reconstructions) ------

#[test]
fn bob_balance_as_on_date_fragment_is_not_the_amount() {
    let p = parse_upi_notification(
        "Balance as on date Rs 1.36. Rs 430.00 credited to A/c XX7821 from SALARY. Ref 123456789012",
    )
    .expect("books");
    assert_eq!(p.amount_paise, 43_000);
    assert_eq!(p.balance_paise, Some(136));
    assert!(p.is_income);
}

#[test]
fn bob_closing_balance_as_on_date_is_not_the_amount() {
    let p = parse_upi_notification(
        "Your closing balance as on 18-Sep-26 is Rs 19,400.00. Rs 430.00 debited from A/c XX7821 to ZEPTO. Ref 123456789012",
    )
    .expect("books");
    assert_eq!(p.amount_paise, 43_000);
    assert_eq!(p.balance_paise, Some(1_940_000));
    assert!(!p.is_income);
}

#[test]
fn bob_parenthesised_balance_is_not_the_amount() {
    let p = parse_upi_notification(
        "Bal (INR 19,400.00). Rs 430.00 debited from A/c XX7821 to ZEPTO. Ref 123456789012",
    )
    .expect("books");
    assert_eq!(p.amount_paise, 43_000);
    assert_eq!(p.balance_paise, Some(1_940_000));
    assert!(!p.is_income);
}

#[test]
fn bob_tiny_credit_with_fragment_balance_flags_suspect() {
    // The observed ledger shape: Rs1.00 income, balance 136 paise.
    let body = "INR 1.00 credited to A/c XX7821 from SALARY. Avl Bal: Rs 1.36. Ref 123456789012";
    let p = parse_upi_notification(body).expect("books");
    assert_eq!(p.amount_paise, 100);
    assert_eq!(p.balance_paise, Some(136));
    assert!(p.is_income);
    let o = parse_outcome(body, "AD-BOBTXN-S", 1_700_000_000_000);
    assert!(
        o.info_reasons
            .contains(&"balance_fragment_suspect".to_string()),
        "{o:?}"
    );
}

#[test]
fn bob_tiny_credit_with_real_large_balance_books_without_suspect() {
    // Negative case: genuine Rs1 test credit, real balance. Must book
    // and must NOT raise the fragment suspect.
    let body = "Your A/c XX7821 is credited by Rs 1/-. Bal: Rs 1,36,500.00. Ref 123456789012";
    let p = parse_upi_notification(body).expect("books");
    assert_eq!(p.amount_paise, 100);
    assert_eq!(p.balance_paise, Some(13_650_000));
    assert!(p.is_income);
    let o = parse_outcome(body, "AD-BOBTXN-S", 1_700_000_000_000);
    assert_eq!(o.kind, "credit");
    assert!(
        !o.info_reasons
            .contains(&"balance_fragment_suspect".to_string())
    );
}

#[test]
fn bob_balance_available_prefix_is_not_the_amount() {
    let p = parse_upi_notification(
        "Available balance is 136.00 only. Rs 430.00 credited to A/c XX7821 from SALARY. Ref 123456789012",
    )
    .expect("books");
    assert_eq!(p.amount_paise, 43_000);
    assert_eq!(p.balance_paise, Some(13_600));
    assert!(p.is_income);
}

// ---- C4b: Bihar merchant-truncation signal (bank narration only) -------

#[test]
fn bihar_truncated_narration_merchant_flags_suspect() {
    for merchant in [
        "Bihar School Exa",
        "Bihar School Ex",
        "Bihar School E",
        "Bihar School",
    ] {
        let body = format!(
            "A/c XX7821 debited for INR 430.00 on 18-Sep-26 by UPI/426190283719/{merchant}. Ref 123456789012"
        );
        let o = parse_outcome(&body, "AD-BOBTXN-S", 1_700_000_000_000);
        assert_eq!(o.kind, "debit", "{merchant}: {o:?}");
        assert!(
            o.info_reasons
                .contains(&"merchant_truncated_suspect".to_string()),
            "{merchant}: {o:?}"
        );
    }
}

#[test]
fn short_narration_and_non_narration_merchants_do_not_flag_truncation() {
    // Genuine short narration merchant (6 chars): below the suspect band.
    let o = parse_outcome(
        "A/c XX7821 debited for INR 430.00 on 18-Sep-26 by UPI/426190283719/SWIGGY. Ref 123456789012",
        "AD-BOBTXN-S",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "debit", "{o:?}");
    assert!(
        !o.info_reasons
            .contains(&"merchant_truncated_suspect".to_string())
    );

    // 11-char narration merchant: below the band.
    let o = parse_outcome(
        "A/c XX7821 debited for INR 430.00 on 18-Sep-26 by UPI/426190283719/Bihar Schoo. Ref 123456789012",
        "AD-BOBTXN-S",
        1_700_000_000_000,
    );
    assert!(
        !o.info_reasons
            .contains(&"merchant_truncated_suspect".to_string()),
        "{o:?}"
    );

    // 14-char merchant, but not bank-narration sourced: no flag.
    let o = parse_outcome(
        "₹450 paid to NorthPeak Mart using UPI. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "debit", "{o:?}");
    assert!(
        !o.info_reasons
            .contains(&"merchant_truncated_suspect".to_string()),
        "{o:?}"
    );
}

// ---- C4c: Airtel pair completed (sender paths + flag + deferred pair) --

#[test]
fn airtel_pair_sender_paths_flag_and_deferred_pair_insert() {
    let ts = 1_700_000_000_000;
    // Leg 1: debit SMS on the Airtel sender header.
    let leg1 = parse(
        "Rs 931.51 debited from A/c XX4321 towards Airtel DTH recharge. Ref 111122223333",
        "AD-AIRTEL-S",
        ts,
    )
    .expect("debit leg books");
    assert_eq!(leg1.payment.amount_paise, 93_151);
    assert!(!leg1.payment.is_income);

    // Leg 2: biller receipt on its own sender header (single-message test
    // existed in cr_round2_gaps; sender path + flag completed here).
    let o = parse_outcome(
        "Dear Customer, payment of Rs. 931.51 is received for Airtel 9876543210. Download the payment receipt: https://airtel.in/r",
        "AD-AIRBIL-S",
        ts,
    );
    assert_eq!(o.kind, "debit", "{o:?}");
    let leg2 = o.payment.clone().expect("receipt leg books as expense");
    assert_eq!(leg2.sender, "AD-AIRBIL-S");
    assert_eq!(leg2.payment.amount_paise, 93_151);
    assert!(!leg2.payment.is_income);
    assert!(
        o.info_reasons.contains(&"direction_ambiguous".to_string()),
        "{o:?}"
    );

    // Pair hard-skip is deferred (C1): opposite refs/merchants mean
    // dedupe inserts the second leg today. Pinned so the deferred
    // discriminator work has an explicit behaviour to change.
    let existing = vec![kharcha_core::ExistingRow {
        upi_ref: leg1.payment.upi_ref.clone(),
        amount_paise: leg1.payment.amount_paise,
        is_income: leg1.payment.is_income,
        txn_ms: leg1.timestamp_ms,
        is_deleted: false,
        content_hash: Some(leg1.content_hash),
    }];
    assert_eq!(
        kharcha_core::decide_capture(
            leg2.payment.upi_ref.as_deref(),
            leg2.payment.amount_paise,
            leg2.payment.is_income,
            leg2.timestamp_ms,
            Some(leg2.content_hash),
            &existing,
        ),
        kharcha_core::CaptureDecision::Insert
    );
}

// ---- C4d: failed-vs-reversed expansion ---------------------------------

#[test]
fn atm_failure_then_reversal_books_credit_with_reversal_info() {
    let o = parse_outcome(
        "Rs 5,000 withdrawn at ATM failed. Rs 5,000 reversed to your A/c XX1234. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "credit", "{o:?}");
    let p = o.payment.as_ref().expect("books");
    assert_eq!(p.payment.amount_paise, 500_000);
    assert!(p.payment.is_income);
    assert!(o.info_reasons.contains(&"reversal".to_string()), "{o:?}");
}

#[test]
fn failed_payment_then_reversed_amount_books_credit_not_expense() {
    let p = parse_upi_notification(
        "Payment of Rs 2,000 failed due to network issue. Rs 2,000 reversed to your account. Ref 123456789012",
    )
    .expect("books");
    assert_eq!(p.amount_paise, 200_000);
    assert!(
        p.is_income,
        "reversed-to-account must credit despite spend words"
    );
}

#[test]
fn partial_reversal_books_its_own_credit_amount() {
    // Pair-cancel is deferred: a partial reversal books as its own
    // credit for the reversed amount, never the original debit amount.
    let p = parse_upi_notification(
        "Partial reversal: Rs 2,000 reversed to your A/c XX1234 against Rs 5,000 debit. Ref 123456789012",
    )
    .expect("books");
    assert_eq!(p.amount_paise, 200_000);
    assert!(p.is_income);
}

#[test]
fn neft_reversal_credited_books_income_with_reversal_info() {
    let o = parse_outcome(
        "NEFT reversal: Rs 7,500 credited to A/c XX7788. Ref 123456789012",
        "AD-HDFCBK-T",
        1_700_000_000_000,
    );
    assert_eq!(o.kind, "credit", "{o:?}");
    assert!(o.info_reasons.contains(&"reversal".to_string()), "{o:?}");
}

// ---- C5: FFI input caps (reject, never panic/hang) ----------------------

#[test]
fn ffi_oversize_sender_is_rejected_not_booked() {
    let big_sender = "A".repeat(16 * 1024 + 1);
    let body = "INR 450.00 debited for SWIGGY. UPI Ref 123456789012";
    assert_eq!(
        kharcha_core::ffi::sender_trust_class(big_sender.clone()),
        "untrusted"
    );
    assert!(!kharcha_core::ffi::is_known_bank_sender(big_sender.clone()));
    assert!(!kharcha_core::ffi::is_promotional_dlt_sender(
        big_sender.clone()
    ));
    assert!(
        kharcha_core::ffi::parse_capture(body.to_string(), big_sender.clone(), 1_700_000_000_000)
            .is_none()
    );
    assert!(parse(body, &big_sender, 1_700_000_000_000).is_none());
    let o =
        kharcha_core::ffi::parse_capture_outcome(body.to_string(), big_sender, 1_700_000_000_000);
    assert_eq!(o.kind, "non_financial", "{o:?}");
    assert!(o.review_reasons.contains(&"oversize".to_string()), "{o:?}");
    assert!(o.payment.is_none());
}

#[test]
fn ffi_oversize_text_exports_fail_closed() {
    let big = "x".repeat(16 * 1024 + 1);
    // is_spam: oversize text is treated as spam (fail-closed), not scanned.
    assert!(kharcha_core::ffi::is_spam(big.clone()));
    assert_eq!(kharcha_core::ffi::normalize_merchant_text(big.clone()), "");
    assert_eq!(kharcha_core::ffi::parse_amount(Some(big.clone())), None);
    assert_eq!(
        kharcha_core::ffi::encode_inbox_line(
            "pkg".to_string(),
            big.clone(),
            "2026-01-01".to_string()
        ),
        ""
    );
    assert_eq!(
        kharcha_core::ffi::encode_inbox_line(big, "text".to_string(), "2026-01-01".to_string()),
        ""
    );
}

#[test]
fn ffi_oversize_vec_exports_fail_closed() {
    use kharcha_core::ffi::{BalanceInput, CaptureInput};
    // simplify_debts: >10k balances would hit the O(n^2) loop. Alternating
    // signs so the uncapped path would return real settlements.
    let balances: Vec<BalanceInput> = (0..10_001)
        .map(|i| BalanceInput {
            name: format!("p{i}"),
            net_balance_paise: if i % 2 == 0 { 100 } else { -100 },
        })
        .collect();
    assert!(kharcha_core::ffi::simplify_debts(balances).is_empty());

    // detect_recurring: >10k inputs rejected. Monthly spacing so the
    // uncapped path would return a real subscription.
    let txns: Vec<kharcha_core::RecurringInput> = (0..10_001)
        .map(|i| kharcha_core::RecurringInput {
            merchant: "Netflix".to_string(),
            amount_paise: 49900,
            timestamp_ms: i * 30 * 86_400_000,
        })
        .collect();
    assert!(kharcha_core::ffi::detect_recurring_subscriptions(txns).is_empty());

    // categorize: >10k rules rejected.
    let rules: Vec<kharcha_core::Rule> = (0..10_001)
        .map(|_| kharcha_core::Rule::new("swiggy", "builtin", 1))
        .collect();
    assert!(kharcha_core::ffi::categorize_merchant("Swiggy".to_string(), rules).is_none());

    // smart rules: >10k rules rejected.
    let smart: Vec<kharcha_core::SmartRule> = (0..10_001)
        .map(|_| kharcha_core::SmartRule {
            id: "r".to_string(),
            condition: kharcha_core::RuleCondition::Contains {
                text: "swiggy".to_string(),
            },
            category: None,
            normalized_merchant: None,
            priority: 1,
        })
        .collect();
    assert!(kharcha_core::ffi::apply_smart_rules("Swiggy".to_string(), smart).is_none());

    // check_capture: >10k existing rows fail closed (Skip, never Insert).
    let existing: Vec<kharcha_core::ExistingRow> = (0..10_001)
        .map(|_| kharcha_core::ExistingRow {
            upi_ref: None,
            amount_paise: 100,
            is_income: false,
            txn_ms: 1000,
            is_deleted: false,
            content_hash: None,
        })
        .collect();
    assert_eq!(
        kharcha_core::ffi::check_capture(
            Some("ABC12345".to_string()),
            45000,
            false,
            2000,
            Some(7),
            existing,
        ),
        kharcha_core::CaptureDecision::Skip {
            backfill_ref: false
        }
    );

    // apply_filter: >10k rows rejected.
    let rows: Vec<kharcha_core::TxRow> = (0..10_001)
        .map(|_| kharcha_core::TxRow {
            id: 1,
            amount_paise: 10000,
            merchant: "Zomato".to_string(),
            category_id: Some(1),
            payment_method: "upi".to_string(),
            is_income: false,
            txn_ms: 5,
            note: None,
            upi_ref: None,
        })
        .collect();
    let f = kharcha_core::TransactionFilter::default();
    assert!(kharcha_core::ffi::apply_filter(f, rows).is_empty());

    // parse_captures count cap remains (tail None, length preserved).
    // Only the head item parses (keeps this suite fast); tail is "hi".
    let items: Vec<CaptureInput> = (0..10_001)
        .map(|i| CaptureInput {
            body: if i == 0 {
                "₹450 paid to Swiggy".to_string()
            } else {
                "hi".to_string()
            },
            sender: "gpay".to_string(),
            timestamp_ms: 1,
        })
        .collect();
    let out = kharcha_core::ffi::parse_captures(items);
    assert_eq!(out.len(), 10_001);
    assert!(out[0].is_some());
    assert!(out[10_000].is_none());
}

// ---- C6: lazy lowercase guard (behavior-identical characterization) ----

#[test]
fn messaging_promo_guard_is_case_insensitive_without_sender_lowercasing() {
    // Promo guard fires for mixed/upper case sender + body (direct parser
    // books the same body, so the engine guard is what rejects it).
    let body = "RS 50 CREDITED TO YOUR WALLET FROM BIGBASKET";
    assert!(parse_upi_notification(body).is_some());
    assert!(parse(body, "WhAtSaPp", 0).is_none());
    assert!(parse(body, "WHATSAPP", 0).is_none());
    assert!(parse(body, "xtelegramx", 0).is_none());

    // Banking anchor (Ref present) bypasses the guard, any case.
    let anchored = "Rs 50 credited to your wallet. Avl BAL Rs 100. Ref 123456789012";
    assert!(
        parse(anchored, "wHaTsApP", 0).is_some(),
        "anchored credit books"
    );

    // Non-messaging sender: guard never applies.
    assert!(parse(body, "AD-HDFCBK-S", 0).is_some());
}

// ---- C7: batch outcomes FFI (kinds preserved, incl. card_bill) ---------

#[test]
fn batch_outcomes_preserve_kinds_incl_card_bill() {
    let ts = 1_700_000_000_000;
    let items = vec![
        kharcha_core::ffi::CaptureInput {
            body: "₹450 paid to Swiggy using UPI. UPI Ref 123456789012".to_string(),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
        kharcha_core::ffi::CaptureInput {
            body: "INR 5,000 credited to A/c XX1234 via IMPS from SALARY. UPI Ref 123456789012"
                .to_string(),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
        kharcha_core::ffi::CaptureInput {
            body: "Your Credit Card bill of INR 12,500.00 is generated. Due date: 15-SEP-26."
                .to_string(),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
        kharcha_core::ffi::CaptureInput {
            body: "Refund of Rs 250 shall be credited to your account in 2 days. Ref 123456789012"
                .to_string(),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
        kharcha_core::ffi::CaptureInput {
            body: "just saying hi".to_string(),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
    ];
    let out = kharcha_core::ffi::parse_capture_outcomes(items.clone());
    assert_eq!(out.len(), 5);
    let kinds: Vec<&str> = out.iter().map(|o| o.kind.as_str()).collect();
    assert_eq!(
        kinds,
        ["debit", "credit", "card_bill", "upcoming", "non_financial"]
    );
    let bill = out[2].card_bill.as_ref().expect("card bill extract");
    assert_eq!(bill.total_due_paise, Some(1_250_000));
    // Per-item parity with the single-item export.
    for (item, got) in items.iter().zip(&out) {
        let single = kharcha_core::ffi::parse_capture_outcome(
            item.body.clone(),
            item.sender.clone(),
            item.timestamp_ms,
        );
        assert_eq!(*got, single, "body: {}", item.body);
    }
}

#[test]
fn batch_outcomes_oversize_item_does_not_poison_neighbours() {
    let ts = 1_700_000_000_000;
    let items = vec![
        kharcha_core::ffi::CaptureInput {
            body: "₹450 paid to Swiggy using UPI".to_string(),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
        kharcha_core::ffi::CaptureInput {
            body: "x".repeat(16 * 1024 + 1),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
        kharcha_core::ffi::CaptureInput {
            body: "₹250 paid to Zomato using UPI".to_string(),
            sender: "AD-HDFCBK-T".to_string(),
            timestamp_ms: ts,
        },
    ];
    let out = kharcha_core::ffi::parse_capture_outcomes(items);
    assert_eq!(out[0].kind, "debit");
    assert_eq!(out[1].kind, "non_financial");
    assert!(out[1].review_reasons.contains(&"oversize".to_string()));
    assert_eq!(out[2].kind, "debit");
}

#[test]
fn batch_outcomes_count_cap_tail_is_oversize_length_preserved() {
    let ts = 1_700_000_000_000;
    let mut items = vec![kharcha_core::ffi::CaptureInput {
        body: "₹450 paid to Swiggy using UPI".to_string(),
        sender: "AD-HDFCBK-T".to_string(),
        timestamp_ms: ts,
    }];
    items.extend((0..10_000).map(|_| kharcha_core::ffi::CaptureInput {
        body: String::new(),
        sender: "AD-HDFCBK-T".to_string(),
        timestamp_ms: ts,
    }));
    let out = kharcha_core::ffi::parse_capture_outcomes(items);
    assert_eq!(out.len(), 10_001);
    assert_eq!(out[0].kind, "debit");
    assert_eq!(out[10_000].kind, "non_financial");
    assert!(out[10_000].review_reasons.contains(&"oversize".to_string()));
}

#[test]
fn promo_mentioning_reversed_does_not_book_credit() {
    for sms in [
        "Congratulations! Rs 1,000 cashback reversed to your wallet. Claim now.",
        // Declined + merely prospective reversal: no money has moved.
        "Transaction declined. Rs 1,000 will be reversed to your card. Try again.",
    ] {
        assert!(
            parse_upi_notification(sms).is_none(),
            "promo must not book: {sms}"
        );
        let o = parse_outcome(sms, "VM-PROMO-P", 1_700_000_000_000);
        assert!(o.payment.is_none(), "promo must not book: {sms}: {o:?}");
    }
}
