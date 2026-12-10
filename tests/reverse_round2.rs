//! Round-2 clean-room corpus: direction kinds (investment vs loan),
//! card-spend typing, own-account transfer legs, generic corroboration
//! flagging, and DLT sender trust classes.
//! All SMS strings and sender IDs below are synthetic, invented for this
//! suite. Behaviour categories only, per clean-room reference behaviour.

use kharcha_core::dlt::{is_known_bank_sender, is_promotional_sender, sender_trust_class};
use kharcha_core::parse_upi_notification;

// ---- Area 1: investment wording outranks expense; loan repayment does not.

#[test]
fn sip_and_mutual_fund_debit_is_investment_not_plain_expense() {
    let p = parse_upi_notification(
        "Rs 15,000 debited from A/c XX7788 towards SIP in BlueKart Mutual Fund. Ref 445566778899",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 1_500_000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("INVESTMENT"));
}

#[test]
fn demat_broker_debit_is_investment() {
    let p = parse_upi_notification(
        "INR 42,500 paid to NorthPeak Capital demat account for share purchase. UPI Ref 998877665544",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 4_250_000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("INVESTMENT"));
}

#[test]
fn digital_gold_and_clearing_debits_are_investment() {
    let gold = parse_upi_notification(
        "Rs 2,000 debited towards digital gold purchase at FernMint. Ref 556677889900",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(gold.payment_method.as_deref(), Some("INVESTMENT"));

    let clearing = parse_upi_notification(
        "Rs 9,850 debited by NorthPeak Clearing Corporation towards margin. Ref 667788990011",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(clearing.payment_method.as_deref(), Some("INVESTMENT"));
}

#[test]
fn completed_ipo_allotment_debit_is_investment() {
    let p =
        parse_upi_notification("Rs 14,000 debited towards IPO allotment shares. Ref 778899001122")
            .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 1_400_000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("INVESTMENT"));
}

#[test]
fn loan_repayment_debit_stays_out_of_investment() {
    let p = parse_upi_notification(
        "Rs 18,200 debited towards loan repayment to NorthPeak Finance, loan account XX5566. Ref 889900112233",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 1_820_000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("INVESTMENT"));
}

#[test]
fn plain_credit_from_broker_stays_income_not_investment() {
    let p = parse_upi_notification(
        "INR 3,200 credited to A/c XX7788 as refund from NorthPeak Capital. Ref 990011223344",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert!(p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("INVESTMENT"));
}

// ---- Area 2: credit-card spends typed apart from debit-card spends.

#[test]
fn credit_card_spend_is_typed_credit_card() {
    let p = parse_upi_notification(
        "Rs 2,750 spent on Meridian Credit Card ending 4410 at Fernkart on 12-Oct-26. Avl Lmt Rs 60,000.",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 275_000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("CREDIT_CARD"));
}

#[test]
fn debit_card_spend_is_typed_debit_card() {
    let p = parse_upi_notification(
        "INR 1,100 spent on debit card ending 2211 at BlueKart. Avl Bal Rs 9,400.",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 110_000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("DEBIT_CARD"));
}

#[test]
fn credit_card_bill_payment_is_not_a_card_spend() {
    let p = parse_upi_notification(
        "Rs 25,000 debited from A/c XX7788 towards Meridian Credit Card bill payment. Ref 334455667788",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 2_500_000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("CREDIT_CARD"));
}

// ---- Area 3: own-account transfer legs (binary is_income kept; the leg
// facts ride payment_method + note so no API break is needed).

#[test]
fn self_transfer_marks_transfer_with_from_to_masks() {
    let p = parse_upi_notification(
        "Rs 7,500 transferred from your savings A/c XX1111 to your current A/c XX2222. Self transfer. Ref 667788990011",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 750_000);
    assert!(!p.is_income);
    assert_eq!(p.payment_method.as_deref(), Some("TRANSFER"));
    let note = p.note.as_deref().unwrap_or_default();
    assert!(
        note.contains("1111") && note.contains("2222"),
        "note: {note}"
    );
}

#[test]
fn dual_leg_debit_credit_own_transfer_is_not_income() {
    let p = parse_upi_notification(
        "INR 7,500 debited from A/c XX1111 and credited to A/c XX2222 towards own account transfer. Ref 667788990012",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 750_000);
    assert!(!p.is_income, "own-account leg must not book as income");
    assert_eq!(p.payment_method.as_deref(), Some("TRANSFER"));
}

#[test]
fn ordinary_salary_credit_is_not_a_transfer_leg() {
    let p = parse_upi_notification(
        "INR 5,000 credited to A/c XX1234 via IMPS from SALARY. UPI Ref 123456789012",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert!(p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

// ---- Area 4: generic corroboration (merchant / account mask / balance).
// Uncorroborated parses book but are flagged for review; one corroborating
// field clears the flag (weak-signal contextual/fallback flags unchanged).

#[test]
fn bare_amount_and_verb_without_corroboration_needs_review() {
    let p = parse_upi_notification("Rs 500 debited. Ref 123456789012")
        .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 50_000);
    assert_eq!(p.merchant, "Unknown");
    assert!(p.account_mask.is_none());
    assert!(p.balance_paise.is_none());
    assert!(p.needs_review);
}

#[test]
fn account_mask_alone_corroborates() {
    let p = parse_upi_notification("Rs 500 debited from A/c XX7788. Ref 123456789012")
        .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.account_mask.as_deref(), Some("7788"));
    assert!(!p.needs_review);
}

#[test]
fn balance_figure_alone_corroborates() {
    let p = parse_upi_notification("Rs 500 received. Avl Bal Rs 12,000.")
        .unwrap_or_else(|| panic!("expected payment"));
    assert!(p.is_income);
    assert_eq!(p.balance_paise, Some(1_200_000));
    assert!(!p.needs_review);
}

#[test]
fn merchant_alone_corroborates() {
    let p = parse_upi_notification("₹450 paid to BlueKart using UPI. Ref 123456789012")
        .unwrap_or_else(|| panic!("expected payment"));
    assert!(!p.is_income);
    assert!(!p.needs_review);
}

#[test]
fn bare_uncurrencied_amount_still_books_but_needs_review() {
    let p = parse_upi_notification("Paid 350 to BlueKart via UPI. Ref 112233445566")
        .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 35_000);
    assert!(p.needs_review);
}

#[test]
fn failed_uncorroborated_generic_is_never_booked() {
    assert!(
        parse_upi_notification("Payment of Rs 900 to BlueKart failed. Ref 123456789012").is_none()
    );
}

// ---- Area 5: DLT sender trust classes + exact bank-sender matching.

#[test]
fn promotional_shapes_are_dropped_at_the_gate() {
    for s in ["AD-BLUEKART-P", "vm-fernshop-p", " XY-BRAND-P "] {
        assert!(is_promotional_sender(s), "{s}");
    }
    for s in [
        "AD-BLUEKART-T",
        "AD-BLUEKART-S",
        "JD-GOVTIN-G",
        "9876543210",
        "com.example.pay",
        "",
    ] {
        assert!(!is_promotional_sender(s), "{s}");
    }
}

#[test]
fn bank_sender_matching_is_exact_core_not_substring() {
    assert!(is_known_bank_sender("AD-HDFCBK-S"));
    assert!(is_known_bank_sender("hdfcbk"));
    assert!(is_known_bank_sender("VM-ICICIB-T"));
    // Spoof-shaped senders merely containing a bank code must not claim it.
    assert!(!is_known_bank_sender("AD-HDFCBKX-S"));
    assert!(!is_known_bank_sender("XXHDFCBK"));
    assert!(!is_known_bank_sender("AD-MYNTRA-P"));
    assert!(!is_known_bank_sender("9876543210"));
    assert!(!is_known_bank_sender(""));
}

#[test]
fn sender_trust_classes_split_bank_commercial_untrusted() {
    assert_eq!(sender_trust_class("AD-HDFCBK-S"), "bank");
    assert_eq!(sender_trust_class("hdfcbk"), "bank");
    assert_eq!(sender_trust_class("AD-BLUEKART-T"), "commercial");
    assert_eq!(sender_trust_class("com.example.pay"), "commercial");
    // Promo headers, personal numbers and empty senders may not auto-book.
    assert_eq!(sender_trust_class("AD-BLUEKART-P"), "untrusted");
    assert_eq!(sender_trust_class("9876543210"), "untrusted");
    assert_eq!(sender_trust_class("+919876543210"), "untrusted");
    assert_eq!(sender_trust_class(""), "untrusted");
}

// ---- Stricter adversarial corpus (escalation pass): false-positive shapes
// that must NOT take the new kinds, plus sender/transfer corner shapes.

#[test]
fn sip_substring_merchant_is_not_investment() {
    // "Gossip" contains "sip" as a substring but not as a word.
    let p = parse_upi_notification("Rs 300 spent at Gossip Cafe. Ref 123456789012")
        .unwrap_or_else(|| panic!("expected payment"));
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("INVESTMENT"));
}

#[test]
fn loan_emi_debit_is_not_investment() {
    let p = parse_upi_notification(
        "Rs 21,400 debited as EMI towards home loan repayment to NorthPeak Finance. Ref 223344556677",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("INVESTMENT"));
}

#[test]
fn charged_to_credit_card_is_credit_card_spend() {
    let p = parse_upi_notification(
        "INR 999 charged to your Meridian Credit Card at Fernkart. Avl Lmt INR 40,000.",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 99_900);
    assert_eq!(p.payment_method.as_deref(), Some("CREDIT_CARD"));
}

#[test]
fn p2p_transfer_to_a_person_is_not_own_transfer() {
    // Destination account present, but the payee is a person, not own account.
    let p = parse_upi_notification(
        "Rs 4,000 transferred from your A/c XX1111 to your friend's A/c XX2222. Ref 667788990013",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 400_000);
    assert!(!p.is_income);
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

#[test]
fn same_mask_both_legs_is_not_marked_transfer() {
    let p = parse_upi_notification(
        "Rs 1,500 debited from A/c XX1111 and credited to A/c XX1111 towards own account transfer. Ref 667788990014",
    )
    .unwrap_or_else(|| panic!("expected payment"));
    assert_ne!(p.payment_method.as_deref(), Some("TRANSFER"));
}

#[test]
fn contextual_amount_stays_review_even_with_mask() {
    // Weak amount signal dominates: mask corroborates, but bare figure flags.
    let p = parse_upi_notification("Your A/c XX7788 debited by 500.00. Ref 123456789012")
        .unwrap_or_else(|| panic!("expected payment"));
    assert_eq!(p.amount_paise, 50_000);
    assert_eq!(p.account_mask.as_deref(), Some("7788"));
    assert!(p.needs_review);
}

#[test]
fn two_part_bank_sender_with_category_matches() {
    assert!(is_known_bank_sender("HDFCBK-T"));
    assert_eq!(sender_trust_class("HDFCBK-T"), "bank");
    assert_eq!(sender_trust_class("AD-HDFCBKX-S"), "commercial");
}

#[test]
fn numeric_and_spaced_number_senders_are_untrusted() {
    assert_eq!(sender_trust_class("56767"), "untrusted");
    assert_eq!(sender_trust_class("+91 98765 43210"), "untrusted");
}
