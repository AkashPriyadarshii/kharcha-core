//! Currency-bearing spam / offer / promo pack (audit 2027-01-01).
//!
//! Real-world failure reported by the owner: messages that contain a currency
//! marker and numbers (cashback, sale, loan, credit-limit, SIP, recharge
//! offers) were being BOOKED as transactions. An amount is not evidence of a
//! completed payment.
//!
//! Booking-safety invariant: for clear promotional messages,
//! `parse_outcome(...).payment` MUST be `None` — they may be classified
//! `non_financial`, `upcoming`, `financial_unparsed` or `card_bill`, and the
//! app routes the uncertain ones to the review inbox, never the ledger.
//!
//! All strings are synthetic marketing copy.

use kharcha_core::parse_outcome;

/// Promo DLT header (-P): the sender gate alone must drop these.
const PROMO_SENDERS: &[&str] = &[
    "AD-HDFCBK-P",
    "VM-ZOMATO-P",
    "JD-AMAZON-P",
    "AD-TATANEUP-P",
    "CP-PAYTM-P",
];

/// Commercial/brand senders WITHOUT the -P suffix: the content gate must hold
/// even when the sender header looks transactional.
const BRAND_SENDERS: &[&str] = &[
    "HDFCBK",
    "ZOMATO",
    "AMAZON",
    "PAYTM",
    "TATANEUPASS",
    "ICICI",
];

const CLEAR_PROMOS: &[&str] = &[
    // Cashback / reward traps
    "Get 100% cashback up to Rs 100 on your first UPI transaction. T&C apply. Offer valid till 31-Dec.",
    "Congratulations! You have won Rs 500 cashback in the festive lucky draw. Claim now at http://example.in/win",
    "Scratch the card now and win up to ₹1,000. Cashback credited within 48 hours of offer completion.",
    "Refer your friends and earn ₹100 per successful referral. Unlimited rewards await!",
    "You have a reward of ₹251 waiting. Redeem your UPI reward before it expires tonight.",
    // Sales / discounts
    "Flat ₹200 OFF on orders above ₹999. Use code SAVE200 at checkout. Limited period offer.",
    "Zomato: 60% OFF up to ₹120 on food orders above ₹199. Use code FEAST60. Order now!",
    "Amazon Great Festival: minimum 50% off plus 10% instant discount up to ₹1,500 on cards.",
    "Order above ₹199 and get ₹75 off on your next food order. Code YUM75. T&C apply.",
    "Myntra End of Reason Sale: ₹500 off on orders above ₹2,499. Shop now!",
    // Loans / credit / BNPL
    "Pre-approved personal loan of ₹5,00,000 at 10.99% p.a. Zero processing*. Apply now!",
    "Dear customer, your loan of ₹3,00,000 is approved with no documents. Click to get money today.",
    "Your credit card limit can be increased to ₹2,50,000. Accept the offer in the app.",
    "Shop now for ₹10,000 and pay later in 3 easy EMIs. No cost EMI on select cards.",
    "Convert purchases above ₹3,000 into easy EMIs at 1.5% per month. SMS EMI to 56767.",
    // Insurance / investments / wallet
    "Pay just ₹999 per year for life cover of ₹50,00,000. Buy term insurance today.",
    "Start your SIP with just ₹500 per month in top-rated mutual funds. Invest now.",
    "Invest ₹1,00,000 in our Fixed Deposit at 7.50% p.a. Limited period rates.",
    "Add ₹1,000 to your wallet and get ₹50 extra. Offer valid once per user.",
    // Telecom / recharge
    "Recharge with ₹299 and get 2GB data per day plus unlimited calls for 28 days.",
    "Special recharge offer: ₹719 plan now at ₹649. Recharge before midnight.",
    // Bank marketing
    "HDFC Bank: Get 10% cashback up to ₹500 on online spends this weekend. T&C apply.",
    "Spend ₹2,00,000 this quarter and get your annual credit card fee reversed. Offer targeted.",
    "Upgrade to Platinum Debit Card with daily ATM limit ₹1,00,000. Apply via mobile banking.",
    // Prospective credit marketing (contains 'credited' but no completed payment)
    "Your ₹100 cashback will be credited to your UPI account after 3 successful transactions.",
    "Earn ₹50 cashback when you complete 3 payments of ₹500 or more within 30 days.",
];

/// Offers that embed a small real payment instruction (e.g. pay ₹1 to activate).
/// These are the hardest class: even if the parser books the token amount, it
/// must NOT treat it as a high-confidence normal purchase.
const PAY_INSTRUCTION_OFFERS: &[&str] = &[
    "Pay ₹1 using UPI to activate your cashback offer and unlock rewards up to ₹500.",
    "Complete a transaction of ₹10 to claim your ₹100 cashback. Offer ends Sunday.",
];

#[test]
fn clear_promos_never_book_with_promo_sender() {
    let mut failures = Vec::new();
    for (i, body) in CLEAR_PROMOS.iter().enumerate() {
        let sender = PROMO_SENDERS[i % PROMO_SENDERS.len()];
        let o = parse_outcome(body, sender, 1_700_000_000_000);
        if o.payment.is_some() {
            failures.push(format!(
                "PROMO SENDER FALSE BOOKING kind={} sender={sender} body={body}",
                o.kind
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}

#[test]
fn clear_promos_never_book_with_brand_sender() {
    let mut failures = Vec::new();
    for (i, body) in CLEAR_PROMOS.iter().enumerate() {
        let sender = BRAND_SENDERS[i % BRAND_SENDERS.len()];
        let o = parse_outcome(body, sender, 1_700_000_000_000);
        if o.payment.is_some() {
            failures.push(format!(
                "BRAND SENDER FALSE BOOKING kind={} sender={sender} reasons={:?} body={body}",
                o.kind, o.review_reasons
            ));
        }
    }
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}

#[test]
fn pay_instruction_offers_are_never_high_confidence_bookings() {
    for body in PAY_INSTRUCTION_OFFERS {
        let o = parse_outcome(body, "AD-PAYTM-T", 1_700_000_000_000);
        if let Some(tx) = &o.payment {
            assert!(
                tx.payment.needs_review || o.confidence < 0.85,
                "offer payment booked as confident txn: amount={} conf={} body={body}",
                tx.payment.amount_paise,
                o.confidence
            );
        }
        // None (routed to review/non-financial) is also acceptable.
    }
}

#[test]
fn genuine_payment_still_books_after_promo_pack() {
    // Guard against an over-broad promo gate swallowing real spends.
    let o = parse_outcome(
        "₹1,299 paid to Zomato Order 4821 using UPI. UPI Ref 339912345678",
        "VM-ZOMATO-T",
        1_700_000_000_000,
    );
    let p = o
        .payment
        .as_ref()
        .expect("real Zomato payment must still book");
    assert_eq!(p.payment.amount_paise, 129900);
    assert!(!p.payment.is_income);
}

#[test]
fn mandate_created_future_debit_is_not_booked() {
    let o = parse_outcome(
        "Mandate created for Rs 499 for Netflix. Amount will be debited on 15-Nov-26.",
        "VM-HDFCBK-T",
        1_700_000_000_000,
    );
    assert!(
        o.payment.is_none(),
        "future mandate debit must not book: kind={} payment={:?}",
        o.kind,
        o.payment
    );
}

#[test]
fn debit_with_receipt_sent_to_you_stays_debit() {
    let o = parse_outcome(
        "Rs 500 debited from A/c XX1234. Receipt sent to you via email.",
        "VM-HDFCBK-T",
        1_700_000_000_000,
    );
    let p = o.payment.as_ref().expect("real debit must still book");
    assert_eq!(p.payment.amount_paise, 50000);
    assert!(
        !p.payment.is_income,
        "receipt sent to you must not flip debit to credit"
    );
}

#[test]
fn mandate_modified_and_instant_discount_are_not_booked() {
    for body in [
        "Your UPI AutoPay mandate for Rs 499 has been modified.",
        "Get Rs 500 instant discount when you spend Rs 2,000 on HDFC card. T&C apply.",
    ] {
        let o = parse_outcome(body, "VM-HDFCBK-T", 1_700_000_000_000);
        assert!(
            o.payment.is_none(),
            "should not book: kind={} body={body}",
            o.kind
        );
    }
}
