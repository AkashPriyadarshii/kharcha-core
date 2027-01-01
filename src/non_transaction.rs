//! Spam rejection. Port of `_nonTransactionRe` + `isNonTransaction` in
//! `lib/core/upi_parser.dart`: recharge/promo/OTP/request/failure texts
//! return None before parsing.
//!
//! Pattern notes (parity with Dart `RegExp`, `caseSensitive: false`, non-unicode):
//! - ASCII parity is mechanical: every `\d`→`[0-9]`, every `\s`→`[ \t\n\x0B\f\r]`
//!   (Dart's ASCII whitespace set). `\b` stays Unicode-aware — the only
//!   divergence, and only when non-ASCII word chars touch ASCII keywords;
//!   the parity corpus is real-world SMS (ASCII) and proves the behavior.
//! - Otherwise patterns are verbatim from the Dart source so the two files
//!   stay diffable, except for the beneficiary delivery report rule below.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// Case-insensitive prefix; single place to change.
pub(crate) const ASCII_CI: &str = "(?i:";

fn non_bill_pattern() -> &'static Regex {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            "(?i:",
            r#"\b(?:"#,
            // 1. Telecom Recharge: confirmations, promos, plans, validity, data packs
            r#"recharge (?:of|for|plan|pack|offer|done|successful|processed|is|credited|with|now|soon|your|immediately)|"#,
            r#"recharge.*(?:successful|done|processed|validity|number|mobile|prepaid)|"#,
            r#"successful recharge|recharge successful|recharge done|"#,
            r#"recharge ending|recharge will end|recharge expires|recharge expired|plan expires|plan expiring|"#,
            r#"validity expires|validity expiring|validity ending|pack expires|pack expiring|pack will expire|"#,
            r#"please recharge|plz recharge|to continue services|to enjoy unlimited|plan has expired|"#,
            r#"data pack|daily data|talktime|unlimited 5g|prepaid account|"#,
            r#"for your (?:jio|airtel|vi|vodafone|idea|bsnl) (?:number|mobile)|"#,
            r#"on (?:your )?(?:jio|airtel|vi|vodafone|idea|bsnl) (?:number|mobile)|"#,
            r#"(?:jio|airtel|vi|bsnl) prepaid|"#,
            r#"benefits:[ \t\n\x0B\f\r]*[0-9]|"#,
            // 3. OTP & Security verification codes
            r#"otp[0-9]*\b|motp\b|totp\b|one[- \t\n\x0B\f\r]+time[- \t\n\x0B\f\r]+(?:password|passcode)|passcode|verification code|verification pin|security code|secret code|secret pin|2fa code|confirmation code|transaction password|do not share|never share|"#,
            r#"is your code|your code is|auth code|use code [0-9]|pin for txn|"#,
            // 4. Marketing promos, Loan offers, Rewards, Gamification, Lottery, Referral & Investment spam
            r#"pre-approved|pre approved|loan offer|apply for loan|instant loan of|personal loan of|"#,
            r#"eligible for .*?(?:loan|credit)|loan sanctioned|approved loan|get a loan|quick cash|instant cash|"#,
            r#"zero paperwork|instant disbursal|"#,
            r#"convert (?:your )?(?:recent )?(?:spend|purchase|bill)|convert to emi|into (?:easy )?emis?|into [0-9]+ (?:easy )?emis|"#,
            r#"credit limit of|limit (?:has been )?increased|limit enhancement|credit limit upgrade|increased to (?:rs|inr|₹)|"#,
            r#"win up to|stand a chance to win|congratulations you won|congratulations!|congratulations\b|"#,
            r#"claim (?:your )?(?:reward|cashback|bonus|gift|prize)|claim now|"#,
            r#"flat off|supercoins|reward points|coins credited|coins earned|free delivery|shop for|save extra|enjoy flat|use code|"#,
            r#"scratch card|scratch now|tap to scratch|mystery reward|mystery box|spin the wheel|spin to win|spin now|jackpot|unlocked (?:a )?(?:reward|mystery)|"#,
            r#"cashback waiting for you|cashback offer|special offer|"#,
            r#"refer and earn|refer & earn|invite and earn|invite & earn|refer a friend|"#,
            r#"voucher of (?:rs|inr|₹)|"#,
            r#"voucher (?:has been |have been |is )?(?:delivered|issued)|reward voucher (?:delivered|issued)|"#,
            // ASBA/IPO: funds earmarked/blocked, not debited (Slice E).
            r#"asba|blocked towards|funds? (?:is |are )?blocked|ipo application|"#,
            // Balance-only enquiries: no transaction verb, never a booking.
            r#"balance enquiry|balance inquiry|"#,
            // Premortem: "received Rs 100 cashback voucher" promos carry receive
            // verbs but move no money. Plain "voucher" is NOT enough to void a
            // message (audit #6): "Paid ₹200 to Swiggy using voucher" and "INR
            // 500 debited for Amazon voucher purchase" are real spends. Only
            // voucher tied to promo context gets rejected.
            r#"received[ \t\n\x0B\f\r]*(?:a |the )?(?:rs\.?|inr|₹)?[ \t\n\x0B\f\r]*[0-9,.]*[ \t\n\x0B\f\r]*cashback[ \t\n\x0B\f\r]*voucher|(?:win|won|claim|earn|grab|get)[ \t\n\x0B\f\r]*.*voucher|voucher[ \t\n\x0B\f\r]*(?:of|worth|credited|added|received)|(?:credited|received|added)[ \t\n\x0B\f\r]*.*?voucher|"#,
            r#"invest in|invest rs|start investing|trade now|"#,
            r#"e-kyc|kyc update|kyc pending|kyc blocked|kyc suspended|account blocked|account suspended|"#,
            r#"electricity.*disconnected|disconnected tonight|power.*disconnected|"#,
            r#"fastag|toll.*due|challan|parivahan|"#,
            // 5. Payment requests & Collect requests & Pending/Initiated (not completed payments)
            r#"requesting payment|requested payment|payment request|has requested|collect request|money request|request received|"#,
            r#"approve request|autopay request|mandate request|request to pay|request of (?:rs|inr|₹)|"#,
            r#"pay now or decline|approve or decline|approve before|requested from you|requested approval|"#,
            r#"approval request|tap to approve|approve in app|"#,
            r#"upi lite top-up|lite top-up|towards upi lite|"#,
            r#"requested\b|standing instruction|mandate created|mandate paused|mandate revoked|autopay scheduled|auto-pay scheduled|autopay reminder|auto-pay reminder|upcoming autopay|upcoming auto-pay|upcoming debit|upcoming mandate|mandate reminder|"#,
            r#"pre-debit|pre debit|predebit|pre-transaction notification|"#,
            r#"\bpending\b|\binitiated\b|in progress|processing payment|\bprocessing\b|scheduled for|scheduled on|scheduled to be (?:debited|deducted|charged)|due to be (?:debited|deducted|charged)|"#,
            r#"will be debited|will be deducted|will be charged|will be credited|"#,
            // Beneficiary delivery reports + future mandate instructions (Slice E):
            // the send-side credit is already booked; a registered mandate /
            // first future debit has moved no money yet.
            r#"credited to (?:the )?beneficiary|"#,
            r#"auto-debit instruction|instruction registered|first debit on|e-mandate (?:set|registered|created)|mandate (?:set up|registered)|"#,
            // 6. Failed, Declined, Blocked & Attempted transactions
            r#"attempted (?:txn|transaction)|blocked by bank|was blocked|blocked due to|"#,
            r#"failed|declined|unsuccessful|cancelled|canceled|could not be processed|timed out|aborted|rejected|"#,
            // 7. Orders & Deliveries & Security/Auth (not payment transfers)
            r#"out for delivery|order placed|order confirmed|item dispatched|shipment|tracking id|"#,
            r#"refund initiated|refund will reflect|refund reference (?:number|no|id)|"#,
            r#"sms alerts? will be sent|"#,
            r#"to avoid charges|avoid penalty|maintain (?:minimum|average) (?:monthly )?balance|"#,
            r#"spend summary|monthly spend summary|weekly spend summary|total spent this (?:month|week|year)|you have spent (?:[^.\r\n]|\.[0-9]){0,60} this (?:month|week|year)|"#,
            r#"paid too much|coupon worth|"#,
            r#"cheque (?:[^\r\n]){0,80} returned unpaid|"#,
            r#"not processed as bill already paid|auto[- ]?debit (?:[^\r\n]){0,60} not processed|"#,
            r#"logged in from|login alert|device registered|pin reset|linked successfully"#,
            r#")\b)"#,
        ))
        .expect("static non-transaction pattern")
    });
    &RE
}

fn bill_reminder_pattern() -> &'static Regex {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i:\b(?:",
            r"is due|due date|due on|bill generated|bill due|overdue|payment reminder|reminder:|total due|min due|minimum due|",
            r"bill of (?:rs|inr|₹)|bill amount of|pay before|pay your bill|outstanding bill|",
            r"outstanding amount|payable amount|amount payable|minimum amount due|total amount due|",
            r"bill amount is|minimum payable|min payable|pay at least|payment of at least|",
            r"statement for|statement generated|statement is generated|e-statement",
            r")\b)",
        ))
        .expect("static bill reminder pattern")
    });
    &RE
}

fn word_tokens(text: &str) -> Vec<&str> {
    // Keep straight and curly (U+2019) apostrophes inside tokens so
    // "couldn't"/"couldn’t" stay one token for negation checks.
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '\'' && c != '’')
        .filter(|t| !t.is_empty())
        .collect()
}

fn token_is_negation(tok: &str) -> bool {
    tok == "not" || tok == "no" || tok == "without" || tok.ends_with("n't") || tok.ends_with("n’t")
}

fn is_post_paid_token(tokens: &[&str], idx: usize) -> bool {
    tokens[idx] == "paid" && idx > 0 && tokens[idx - 1] == "post"
}

fn has_unnegated_word(text: &str, word: &str) -> bool {
    let tokens = word_tokens(text);
    tokens.iter().enumerate().any(|(i, tok)| {
        *tok == word
            && !is_post_paid_token(&tokens, i)
            && !tokens[..i]
                .iter()
                .rev()
                .take(3)
                .any(|prior| token_is_negation(prior))
    })
}

fn has_hold_state(text: &str) -> bool {
    [
        "authorised",
        "authorized",
        "pre-auth",
        "preauth",
        "pre-authorised",
        "pre-authorized",
        "pre auth",
        "pre authorised",
        "pre authorized",
        "on hold",
        "awaiting",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn clause_has_prospective_passive(tokens: &[&str]) -> bool {
    // "will be processed and then paid": the prospective passive opens the
    // clause far more than three tokens before the settled verb.
    tokens.windows(2).any(|w| {
        matches!(
            (w[0], w[1]),
            ("will", "be") | ("shall", "be") | ("to", "be")
        )
    })
}

fn has_settled_verb(text: &str) -> bool {
    // Sentence-scoped: a hold may accompany a completed payment, but
    // "will be paid", "not yet paid", and a prospective passive anywhere
    // earlier in the same sentence ("will be processed and then paid")
    // are not evidence of settlement.
    for (s, e) in sentence_ranges(text) {
        let tokens = word_tokens(&text[s..e]);
        for (i, tok) in tokens.iter().enumerate() {
            let is_paid = *tok == "paid";
            if (!is_paid && !matches!(*tok, "debited" | "spent" | "charged"))
                || is_post_paid_token(&tokens, i)
            {
                continue;
            }
            let vetoed = tokens[..i].iter().rev().take(3).any(|prior| {
                token_is_negation(prior)
                    || (is_paid
                        && (token_is_prospective_marker(prior)
                            || matches!(
                                *prior,
                                "if" | "may" | "might" | "must" | "should" | "could" | "would"
                            )))
            });
            if !vetoed && !clause_has_prospective_passive(&tokens[..i]) {
                return true;
            }
        }
    }
    false
}

fn token_is_prospective_marker(tok: &str) -> bool {
    // "Shall/will/expected be credited (or paid)" describes future money movement.
    matches!(tok, "be" | "being" | "shall" | "will" | "expected")
}

fn has_completed_refund_credit(text: &str) -> bool {
    let tokens = word_tokens(text);
    ["credited", "deposited", "received", "refunded"]
        .iter()
        .any(|verb| {
            tokens.iter().enumerate().any(|(i, tok)| {
                *tok == *verb
                    && !tokens[..i]
                        .iter()
                        .rev()
                        .take(3)
                        .any(|prior| token_is_negation(prior) || token_is_prospective_marker(prior))
            })
        })
}

pub(crate) fn has_completed_word(text: &str, verbs: &[&str]) -> bool {
    let tokens = word_tokens(text);
    tokens.iter().enumerate().any(|(i, tok)| {
        verbs.contains(tok)
            && !is_post_paid_token(&tokens, i)
            && !tokens[..i]
                .iter()
                .rev()
                .take(3)
                .any(|prior| token_is_negation(prior) || token_is_prospective_marker(prior))
    })
}

/// Sentence-scoped edge non-transaction categories:
/// - convert-to-EMI invitations quoting past spend
/// - IPO / ASBA fund-blocking holds
/// - reward e-voucher delivery notices (not purchases)
/// - pre-approved loan ads
fn is_edge_non_tx_sentence(lc: &str) -> bool {
    let is_emi_invite = (lc.contains("convert")
        && (lc.contains("into emi") || lc.contains("into easy emi") || lc.contains("to emi")))
        || lc.contains("eligible to convert");
    let is_ipo_asba_hold = lc.contains("asba")
        || lc.contains("ipo application")
        || (lc.contains("blocked") && (lc.contains("ipo") || lc.contains("asba")));
    let is_voucher_delivery =
        (lc.contains("e-voucher") || lc.contains("evoucher") || lc.contains("voucher"))
            && (lc.contains("delivered")
                || lc.contains("dispatched")
                || lc.contains("sent to your")
                || lc.contains("redeemable")
                || lc.contains("worth"))
            && !lc.contains("purchase")
            && !lc.contains("bought");
    let has_loan_ad_signal = lc.contains("offer")
        || lc.contains("apply")
        || lc.contains("up to")
        || lc.contains("eligible")
        || lc.contains("avail")
        || lc.contains("approved loan");
    let is_pre_approved_loan = lc.contains("pre-approved")
        || lc.contains("pre approved")
        || lc.contains("preapproved")
        || (lc.contains("loan")
            && has_loan_ad_signal
            && (lc.contains("loan offer")
                || lc.contains("instant loan")
                || lc.contains("personal loan")
                || lc.contains("approved loan")));
    let is_loyalty_promo = lc.contains("cash points")
        || lc.contains("welcome bonus")
        || lc.contains("welcome cash")
        || lc.contains("can be credited")
        || lc.contains("recharged")
        || lc.contains("subscription credited");
    is_emi_invite
        || is_ipo_asba_hold
        || is_voucher_delivery
        || is_pre_approved_loan
        || is_loyalty_promo
}

fn has_completed_fee_debit(text: &str) -> bool {
    // Keep currency abbreviations and punctuation within amounts intact.
    static CLAUSE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:\b(?:rs|inr)\.|[0-9]+(?:[.,][0-9]+)+|[^.!?,;\r\n])+")
            .expect("static fee clause pattern")
    });
    let clauses: Vec<&str> = CLAUSE.find_iter(text).map(|m| m.as_str()).collect();
    let has_fee_label = |tokens: &[&str]| {
        tokens.iter().any(|t| {
            matches!(
                *t,
                "charge" | "charges" | "penalty" | "penalties" | "penal" | "fee" | "fees"
            )
        })
    };
    let has_currency = |clause: &str, tokens: &[&str]| {
        tokens.contains(&"rs") || tokens.contains(&"inr") || clause.contains('₹')
    };
    let same_clause = clauses.iter().any(|clause| {
        let tokens = word_tokens(clause);
        has_currency(clause, &tokens)
            && has_fee_label(&tokens)
            && has_completed_word(clause, &["debited", "charged"])
    });
    // Adjacent-clause settled fee (GAP2): amount + completed debit in one
    // clause, charge label + settled verb (`applied`/`debited`/`charged`)
    // in the immediately following clause. A merely `applicable` label
    // clause has no settled verb and still fails, preserving the CR
    // same-clause rejections for cross-clause fee mixing.
    let adjacent_clause = clauses.windows(2).any(|pair| {
        let first_tokens = word_tokens(pair[0]);
        let second_tokens = word_tokens(pair[1]);
        has_currency(pair[0], &first_tokens)
            && has_completed_word(pair[0], &["debited", "charged"])
            && has_fee_label(&second_tokens)
            && has_completed_word(pair[1], &["applied", "debited", "charged"])
    });
    same_clause || adjacent_clause
}

fn has_strong_bill_reminder(text: &str) -> bool {
    [
        "is due",
        "due date",
        "due on",
        "pay before",
        "pay your bill",
        "overdue",
        "payment reminder",
        "minimum due",
        "min due",
        "pay at least",
        "payment of at least",
        "bill generated",
        "statement for",
        "statement generated",
        "e-statement",
        "convert to emi",
        "into emi",
    ]
    .iter()
    .any(|m| text.contains(m))
}

/// Sentence ranges (start,end) split on `.` `;` `!` `?` newline. A `.`
/// between digits (decimal) or after an amount abbreviation (`Rs.450`,
/// `Rs. 450`) is not a boundary.
pub(crate) fn sentence_ranges(text: &str) -> Vec<(usize, usize)> {
    fn is_boundary(text: &str, idx: usize, c: char) -> bool {
        match c {
            ';' | '!' | '?' | '\n' => true,
            '.' => {
                let prev = text[..idx].chars().next_back();
                let next = text[idx + 1..].chars().next();
                if prev.is_some_and(|p| p.is_ascii_digit())
                    && next.is_some_and(|n| n.is_ascii_digit())
                {
                    return false;
                }
                if prev.is_some_and(|p| p.is_alphabetic())
                    && next.is_some_and(|n| n.is_ascii_digit())
                {
                    return false;
                }
                let word: String = text[..idx]
                    .chars()
                    .rev()
                    .take_while(|ch| ch.is_ascii_alphabetic())
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
                    .to_lowercase();
                if matches!(word.as_str(), "rs" | "inr" | "no" | "mr" | "dr")
                    && let Some(f) = text[idx + 1..].chars().find(|ch| !ch.is_whitespace())
                    && (f.is_ascii_digit() || f == '₹')
                {
                    return false;
                }
                true
            }
            _ => false,
        }
    }
    let mut ranges = Vec::new();
    let mut start = 0usize;
    for (idx, c) in text.char_indices() {
        if is_boundary(text, idx, c) {
            let end = idx + c.len_utf8();
            ranges.push((start, end));
            start = end;
        }
    }
    if start < text.len() {
        ranges.push((start, text.len()));
    }
    ranges
}

/// Strong promotional-content markers for bill-shaped texts (defect: offer
/// bodies carrying bill labels must never extract as card bills):
/// claim/congratulations/limited-period openers, apply-now CTAs (incl.
/// glued/hyphenated forms), pre-approved, limit-increased, any offer
/// wording. Applied SENTENCE-scoped by `strip_strong_promo_sentences`: a
/// promo sentence is excluded from extraction while genuine anchored bill
/// sentences elsewhere in the same SMS still extract. A bare
/// earn-cashback mention is deliberately NOT strong: it is excluded
/// per-sentence during extraction (parser clause veto), so a genuine
/// anchored bill sentence later in the same SMS still extracts as
/// `card_bill`. The full compiled set above cannot be reused here because
/// it also matches every genuine bill label.
pub(crate) fn is_strong_promotional_content(text: &str) -> bool {
    let lc = text.to_lowercase();
    if lc.contains("pre-approved")
        || lc.contains("pre approved")
        || lc.contains("limit increased")
        || lc.contains("limit has been increased")
        || (lc.contains("limit") && lc.contains("increased"))
    {
        return true;
    }
    let tokens = word_tokens(&lc);
    if tokens
        .iter()
        .any(|t| matches!(*t, "applynow" | "preapproved"))
    {
        return true;
    }
    if tokens.windows(2).any(|w| w[0] == "apply" && w[1] == "now") {
        return true;
    }
    if tokens.contains(&"congratulations") {
        return true;
    }
    if tokens.windows(2).any(|w| {
        (w[0] == "you" || w[0] == "you've" || w[0] == "you’ve" || w[0] == "have") && w[1] == "won"
    }) {
        return true;
    }
    if tokens.windows(3).any(|w| {
        w[0] == "claim"
            && w[1] == "your"
            && matches!(
                w[2],
                "reward" | "rewards" | "cashback" | "bonus" | "gift" | "prize"
            )
    }) {
        return true;
    }
    if tokens
        .windows(2)
        .any(|w| w[0] == "claim" && matches!(w[1], "reward" | "rewards"))
    {
        return true;
    }
    if tokens.windows(3).any(|w| {
        w[0] == "limited"
            && w[1] == "period"
            && matches!(w[2], "offer" | "offers" | "deal" | "deals")
    }) {
        return true;
    }
    tokens.iter().any(|t| matches!(*t, "offer" | "offers"))
}

/// Removes strong-promo sentences (see above) from `text`, keeping genuine
/// sentences verbatim. Returns the cleaned text and whether any sentence
/// was stripped. The outcome layer gates/extracts on the cleaned text, so
/// figures inside promo sentences never anchor a bill while genuine
/// anchored bill sentences in the same SMS still do.
pub(crate) fn strip_strong_promo_sentences(text: &str) -> (String, bool) {
    let mut kept = String::with_capacity(text.len());
    let mut stripped = false;
    for (s, e) in sentence_ranges(text) {
        let sentence = &text[s..e];
        if is_strong_promotional_content(sentence) {
            stripped = true;
            continue;
        }
        kept.push_str(sentence);
        kept.push(' ');
    }
    (kept, stripped)
}

pub(crate) fn is_bill_notice_only(text: &str) -> bool {
    // Amount labels that can identify a notice without a separate due-date
    // or statement header. Match the extractor's ASCII whitespace.
    static EXTRA_AMOUNT_LABELS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"\b(?:(?:payment[ \t\n\x0B\f\r]+due|amount[ \t\n\x0B\f\r]+payable|payable[ \t\n\x0B\f\r]+amount|total[ \t\n\x0B\f\r]+bill)",
            r"|(?:minimum|min)[ \t\n\x0B\f\r]+payable|minimum[ \t\n\x0B\f\r]+payment",
            r"|(?:pay|payment[ \t\n\x0B\f\r]+of)[ \t\n\x0B\f\r]+at[ \t\n\x0B\f\r]+least)\b",
        ))
        .expect("static bill amount labels")
    });
    let has_bill_marker = [
        "outstanding amount",
        "outstanding",
        "total due",
        "amount due",
        "minimum due",
        "min due",
        "bill due",
        "bill amount",
        "bill of",
        "statement for",
        "statement generated",
        "e-statement",
        "payment reminder",
        "is due",
        "due date",
        "due on",
        "pay before",
        "pay your bill",
        "overdue",
    ]
    .iter()
    .any(|m| text.contains(m))
        || EXTRA_AMOUNT_LABELS.is_match(text);
    if !has_bill_marker {
        return false;
    }
    // Standalone bill reminder signals: no completed spend/charge settlement.
    let has_settled = ["spent", "debited", "charged", "paid"]
        .iter()
        .any(|v| has_unnegated_word(text, v));
    let has_merchant_anchor =
        text.contains(" at ") || text.contains(" to ") || text.contains(" from ");
    let is_paid_min_payment = text.contains("minimum payment") && has_unnegated_word(text, "paid");
    // If it has a settled spend verb and a merchant anchor, it's likely a
    // spend alert that merely includes an outstanding/balance header; do not
    // treat as a bill-only notice (lets parser decide, which already guards
    // balance/limit figures). Paid minimum-payment confirmations also settle
    // without an at/to/from anchor. Keep strong reminder cues as bill-only.
    !(has_settled && (has_merchant_anchor || is_paid_min_payment)) || has_strong_bill_reminder(text)
}

fn spend_alert_with_bill_header(text: &str) -> bool {
    // Tradeoff (MED-2): amount-payable / minimum-due / statement headers no
    // longer veto a completed spend merely because they also carry strong
    // reminder wording ("is due", "statement generated"). A settled spend
    // verb + merchant anchor below wins and the parser books the spend
    // figure (bill figures are balance-prefixed there). Bill-only notices
    // have no settled spend, so they still reject via `is_bill_notice_only`
    // / the bill reminder pattern.
    let has_bill_header = [
        "outstanding amount",
        "outstanding",
        "total due",
        "amount due",
        "amount payable",
        "payable amount",
        "minimum due",
        "min due",
        "bill amount",
        "total bill amount",
        "statement generated",
        "statement for",
        "e-statement",
    ]
    .iter()
    .any(|m| text.contains(m));
    if !has_bill_header {
        return false;
    }
    let has_settled = ["spent", "debited", "charged", "paid"]
        .iter()
        .any(|v| has_unnegated_word(text, v));
    let has_merchant_anchor =
        text.contains(" at ") || text.contains(" to ") || text.contains(" from ");
    has_settled && has_merchant_anchor
}

pub(crate) fn is_prospective_refund(text: &str) -> bool {
    if !text.contains("refund") {
        return false;
    }
    let future_reflect = [
        "will reflect",
        "will be reflected",
        "will be credited",
        "will be deposited",
        "will be added",
        "shall be credited",
        "shall be reflected",
        "shall be deposited",
        "shall be added",
        "will hit",
        "will reach",
        "will show",
        "expected shortly",
        "expected soon",
        "expected in",
        "expected within",
        "expected to be credited",
        "expected to be reflected",
        "expected to be deposited",
        "expected to reflect",
        "expected to credit",
        "to be credited in",
        "to be reflected in",
    ]
    .iter()
    .any(|phrase| text.contains(phrase));
    if future_reflect {
        // Prospective timing/expectation means not booked, even if text also
        // says "processed to/into account" (destination anchor must not void
        // a prospective veto unless a completed credit verb is present).
        return !has_completed_refund_credit(text);
    }
    let has_destination_anchor = text.contains("processed to your bank")
        || text.contains("processed into your bank")
        || text.contains("processed to bank")
        || text.contains("processed into bank");
    // "processed" alone is not a completed credit. Narrow legacy anchor:
    // "processed to/into your bank" (real credit confirmations) stays bookable
    // when no prospective timing exists; generic "processed to your account"
    // without a completed credit verb is treated as prospective/incomplete.
    let explicit_not_credited = text.contains("not yet credited")
        || text.contains("not credited")
        || text.contains("no credit yet");
    if has_destination_anchor {
        return explicit_not_credited && !has_completed_refund_credit(text);
    }
    text.contains("processed") && !has_completed_refund_credit(text)
}

/// Secret-context gate for the evidence snippet (outcome §1c builder
/// defence): any OTP/passcode/verification/PIN/password/token/CVV/MPIN/TPIN
/// context drops the snippet to None — never a partial scrub. Evaluated on
/// NORMALIZED text before the snippet collapses whitespace (a raw
/// single-space substring misses `verification\tcode`, doubled spaces and
/// hyphenated forms, which the collapse would then leak): lowercase,
/// `-`/`_` → space, `.` between alphanumerics dropped (`o.t.p` → `otp`,
/// `u.p.i` → `upi`), then tokenized on non-alphanumerics and matched with
/// word boundaries — so `otp` inside `Footpath` no longer hits, while
/// spaced-out initials (`O T P`) still do. A false positive only loses the
/// excerpt. The OTP family overlaps the compiled pattern's group 3 above.
pub(crate) fn has_secret_context(text: &str) -> bool {
    let lc = text.to_lowercase();
    let chars: Vec<char> = lc.chars().collect();
    let mut normalized = String::with_capacity(lc.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '.'
            && i > 0
            && chars[i - 1].is_alphanumeric()
            && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric())
        {
            continue;
        }
        normalized.push(if c == '-' || c == '_' { ' ' } else { c });
    }
    let tokens: Vec<&str> = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    // Single-token keywords; a trailing digit run is ignored so glued
    // forms like `OTP123456` hit exactly as the compiled pattern's
    // `otp[0-9]*` does, while `footpath`/`pincode` never match.
    const SINGLE: [&str; 11] = [
        "otp", "motp", "totp", "passcode", "password", "passwd", "pin", "cvv", "mpin", "tpin",
        "token",
    ];
    if tokens.iter().any(|t| {
        SINGLE
            .iter()
            .any(|kw| t.trim_end_matches(|c: char| c.is_ascii_digit()) == *kw)
    }) {
        return true;
    }
    // Consecutive-token phrases (separator-proof: any of space/tab/hyphen
    // between the words tokenizes identically).
    const PHRASES: [&[&str]; 16] = [
        &["pass", "code"],
        &["verification", "code"],
        &["verification", "pin"],
        &["security", "code"],
        &["secret", "code"],
        &["secret", "pin"],
        &["authentication", "code"],
        &["auth", "code"],
        &["upi", "pin"],
        &["one", "time", "password"],
        &["one", "time", "passcode"],
        &["2fa", "code"],
        &["confirmation", "code"],
        &["transaction", "password"],
        &["do", "not", "share"],
        &["never", "share"],
    ];
    if PHRASES.iter().any(|phrase| {
        tokens
            .windows(phrase.len())
            .any(|w| w.iter().zip(phrase.iter()).all(|(t, p)| t == p))
    }) {
        return true;
    }
    // Spaced-out initials: runs of single-char tokens spelling a keyword.
    for n in [3usize, 4] {
        if tokens.len() >= n {
            for w in tokens.windows(n) {
                if w.iter().all(|t| t.chars().count() == 1) {
                    let joined: String = w.concat();
                    if ["otp", "pin", "cvv", "mpin", "tpin"].contains(&joined.as_str()) {
                        return true;
                    }
                }
            }
        }
    }
    // Spaced-out long keywords: maximal runs of >=3 single-char tokens,
    // concatenated and matched exactly (trailing digits stripped, so a
    // fully spaced `p a s s w o r d 1 2 3` still hits `password`).
    const SPACED_SECRETS: [&str; 9] = [
        "otp", "pin", "cvv", "mpin", "tpin", "password", "passwd", "passcode", "token",
    ];
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].chars().count() == 1 {
            let start = i;
            while i < tokens.len() && tokens[i].chars().count() == 1 {
                i += 1;
            }
            if i - start >= 3 {
                let run: String = tokens[start..i].concat();
                let stripped = run.trim_end_matches(|c: char| c.is_ascii_digit());
                if SPACED_SECRETS
                    .iter()
                    .any(|kw| run == *kw || stripped == *kw)
                {
                    return true;
                }
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Upcoming/pre-debit markers (the compiled pattern's group 5, lines
/// above): money is scheduled or in flight, nothing has moved yet.
/// `text` is expected already-lowercased by the caller.
pub(crate) fn is_upcoming_notice(lc: &str) -> bool {
    if [
        "autopay scheduled",
        "auto-pay scheduled",
        "autopay reminder",
        "auto-pay reminder",
        "upcoming autopay",
        "upcoming auto-pay",
        "upcoming debit",
        "upcoming mandate",
        "first debit on",
        "mandate reminder",
        "mandate created",
        "mandate modified",
        "mandate updated",
        "mandate paused",
        "mandate revoked",
        "pre-debit",
        "pre debit",
        "predebit",
        "pre-transaction notification",
        "scheduled for",
        "scheduled on",
        "scheduled to be debited",
        "scheduled to be deducted",
        "scheduled to be charged",
        "due to be debited",
        "due to be deducted",
        "due to be charged",
        "will be debited",
        "will be deducted",
        "will be charged",
        "will be credited",
        "in progress",
        "processing payment",
    ]
    .iter()
    .any(|m| lc.contains(m))
    {
        return true;
    }
    let tokens = word_tokens(lc);
    tokens.contains(&"pending") || tokens.contains(&"initiated") || tokens.contains(&"processing")
}

fn is_invisible_control(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{FEFF}'
    )
}

fn normalize_digit(c: char) -> Option<char> {
    match c {
        '\u{0660}'..='\u{0669}' => Some(char::from(b'0' + (c as u32 - 0x0660) as u8)),
        '\u{06F0}'..='\u{06F9}' => Some(char::from(b'0' + (c as u32 - 0x06F0) as u8)),
        _ => None,
    }
}

/// Strips zero-width/BiDi control characters and normalizes Arabic-Indic
/// and Persian digits to ASCII `'0'..='9'`. Borrows `s` without allocating
/// when no such character is present.
pub(crate) fn strip_invisible_and_normalize_digits(s: &str) -> Cow<'_, str> {
    if !s
        .chars()
        .any(|c| is_invisible_control(c) || normalize_digit(c).is_some())
    {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if is_invisible_control(c) {
            continue;
        }
        out.push(normalize_digit(c).unwrap_or(c));
    }
    Cow::Owned(out)
}

/// True if `text` is a non-transaction message. The pattern is static and
/// covered by the tests below.
pub fn is_non_transaction(text: &str) -> bool {
    let normalized = strip_invisible_and_normalize_digits(text);
    let t = normalized.trim();
    let lc = t.to_lowercase();
    if lc.contains("mandate created")
        && has_completed_word(&lc, &["debited", "credited", "deducted", "charged"])
    {
        return false;
    }
    // MED-1: a failed EMI debit that still booked its bounce charge is a
    // real expense (the charge), not a failed transaction. Requires EMI +
    // failed-debit wording and a completed debit in the fee clause.
    let tokens = word_tokens(&lc);
    let is_emi_failed_charge = tokens.contains(&"emi")
        && (lc.contains("failed to debit") || lc.contains("debit failed"))
        && has_completed_fee_debit(&lc);
    if is_emi_failed_charge {
        return false;
    }
    // C4: a failed attempt followed by a COMPLETED reversal to the user's
    // own account is real money-in (the reversal leg), not a failed
    // transaction. Requires a failure word, an unnegated/unprospected
    // `reversed`/`reversal`, and an own-account target — promo copy
    // ("cashback reversed to your wallet. Claim now") has neither the
    // failure word nor (usually) the account target, and stays gated.
    let has_failed_word = [
        "failed",
        "declined",
        "unsuccessful",
        "cancelled",
        "canceled",
        "aborted",
        "rejected",
    ]
    .iter()
    .any(|w| tokens.contains(w));
    let has_completed_reversal = has_completed_word(&lc, &["reversed", "reversal"])
        && (lc.contains("to your account") || lc.contains("to your a/c"));
    if has_failed_word && has_completed_reversal {
        return false;
    }
    // Conditional reward / fee-reversal marketing quotes money that moves
    // only IF the user acts ("100% cashback up to Rs 100 on your first UPI
    // transaction", "Earn Rs 50 cashback when you complete 3 payments",
    // "Spend Rs 2,00,000 this quarter and get the annual fee reversed").
    // These are offer ceilings/thresholds, not completed payments, and the
    // parser's amount+direction fallback otherwise books them (even as
    // income via "reversed"). Reject only when the WHOLE message has no
    // completed money verb, so a mixed message ("Paid Rs 150 on Swiggy.
    // Earn up to Rs 20 cashback...") keeps its real payment sentence.
    // Prospective wording ("cashback will be credited") is also caught by
    // the upcoming gates below.
    let reward_topic = lc.contains("cashback")
        || lc.contains("cash back")
        || tokens.contains(&"reward")
        || tokens.contains(&"rewards")
        || tokens.contains(&"bonus")
        || tokens.contains(&"voucher")
        || lc.contains("discount")
        || (lc.contains("fee") && (lc.contains("reversed") || lc.contains("reversal")));
    let marketing_shape = lc.contains("up to")
        || lc.contains('%')
        || lc.contains("offer")
        || lc.contains("t&c")
        || lc.contains("terms and conditions")
        || tokens.contains(&"earn")
        || tokens.contains(&"claim")
        || tokens.contains(&"won")
        || lc.contains("when you")
        || lc.contains("after you")
        || lc.contains("on completing")
        || lc.contains("targeted")
        || lc.contains("valid till")
        || lc.contains("valid until")
        || lc.contains("use code")
        || lc.contains("discount")
        || (tokens.contains(&"spend") && tokens.contains(&"get"));
    if reward_topic
        && marketing_shape
        && !has_completed_word(
            &lc,
            &[
                "paid",
                "debited",
                "sent",
                "spent",
                "transferred",
                "withdrawn",
                "charged",
                "credited",
                "received",
                "refunded",
                "deposited",
            ],
        )
    {
        return true;
    }
    if has_hold_state(&lc) && !has_settled_verb(&lc) {
        return true;
    }
    if is_prospective_refund(&lc) {
        return true;
    }
    // Sentence-scoped edge gates (convert-to-EMI invite, IPO/ASBA hold,
    // reward e-voucher delivery, pre-approved loan ad). A completed payment
    // in another sentence survives footer promos; other non-promo sentences
    // are still checked against `non_bill_pattern()`.
    let sentences: Vec<&str> = sentence_ranges(&lc)
        .into_iter()
        .map(|(s, e)| &lc[s..e])
        .collect();
    if sentences.iter().any(|s| is_edge_non_tx_sentence(s)) {
        let non_promo: Vec<&str> = sentences
            .into_iter()
            .filter(|s| !is_edge_non_tx_sentence(s))
            .collect();
        let has_completed_tx = non_promo.iter().any(|s| {
            has_completed_word(
                s,
                &[
                    "debited",
                    "credited",
                    "deducted",
                    "paid",
                    "transferred",
                    "sent",
                    "spent",
                    "withdrawn",
                    "charged",
                    "received",
                    "refunded",
                    "deposited",
                ],
            )
        });
        if !has_completed_tx {
            return true;
        }
        if non_promo.iter().any(|s| non_bill_pattern().is_match(s)) {
            return true;
        }
        let cleaned = non_promo.join(" ");
        return !spend_alert_with_bill_header(&cleaned)
            && (is_bill_notice_only(&cleaned) || bill_reminder_pattern().is_match(&cleaned));
    }
    // Future-payment wording and other non-bill signals still veto a spend.
    if non_bill_pattern().is_match(t) {
        return true;
    }
    !spend_alert_with_bill_header(&lc)
        && (is_bill_notice_only(&lc) || bill_reminder_pattern().is_match(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_recharge_prompts() {
        for s in [
            "Ur recharge is ending or will end plz recharge with 196rs",
            "Dear Customer, your Jio pack of Rs 239 will expire on 25-Aug. Recharge now with Rs 239 to continue services.",
            "Your Airtel plan expires tomorrow. Please recharge with Rs 199 to enjoy unlimited calls.",
            "Your Vi pack validity ending today. Plz recharge with 299 immediately.",
            "Recharge of Rs 299 is successful for your Jio number 9876543210. Transaction ID: 123456789. Your plan validity is 28 days.",
            "Recharge of Rs. 199 is successful for mobile 9876543210. Benefits: 1.5GB/day.",
            "Recharge Successful! Rs 299 credited to your Jio prepaid account. Validity: 28 days.",
            "Payment received of Rs 299 for recharge of Airtel mobile 9876543210.",
            "Recharge done for Rs 479 on Vi mobile 9876543210.",
            "Your recharge of Rs 666 for Jio number 9876543210 is processed.",
        ] {
            assert!(is_non_transaction(s), "{s}");
        }
    }

    #[test]
    fn rejects_bills_otps_loans_requests_failures() {
        for s in [
            "Reminder: Electricity bill of Rs 1,450 is due on 30-Aug. Pay now to avoid disconnection.",
            "Your Credit Card bill of INR 12,500.00 is generated. Due date: 15-SEP-26.",
            "Payment reminder: Rs 599 is due for your broadband account.",
            "OTP for transaction of INR 450.00 at Zomato is 928301. Do not share OTP with anyone.",
            "OTP for Rs 4,999 at Amazon is 123456",
            "Your One-Time Password for txn of Rs 4,999 at Amazon is 123456.",
            "123456 is your one-time passcode for payment of Rs 2,500 at Flipkart.",
            "Your code is 482910 for payment of Rs 1,299 at Swiggy.",
            "OTP123456 is for your purchase of Rs 999 at Myntra.",
            "Your mOTP for txn of Rs 500 at Uber is 123456.",
            "Passcode 123456 for transaction of Rs 3,000 at Uber.",
            "654321 is your secret PIN for Rs 1,000 txn. Never share.",
            "Your verification code for payment of Rs 1,000 is 445566.",
            "Congratulations! You are eligible for pre-approved loan of Rs 5,00,000. Apply now.",
            "Avail instant personal loan of Rs. 1,00,000 in 2 minutes.",
            "Convert your recent spend of INR 4,500.00 on Card XX8812 into 6 easy EMIs of Rs 799. SMS EMI to 56767.",
            "Great news! Your credit limit on Card ending 4410 has been increased to Rs 2,50,000. Click to confirm.",
            "Alert! Attempted txn of Rs 15,000.00 on Card XX1098 was blocked by bank security. Call 18001080.",
            "Swiggy is requesting payment of Rs 350 via UPI. Approve in GPay.",
            "Collect request of Rs 500 received from rahul@upi.",
            "Payment of Rs 500 to Uber failed due to bank server issue.",
            "Transaction of Rs 1,200 at Swiggy was declined due to insufficient funds.",
            "Akash has requested Rs 500 from you on PhonePe. Click here to approve.",
            "Payment request of Rs 1,200 received from Ramesh on Google Pay.",
            "Collect request of Rs 350 initiated by Zomato. Authorize in your UPI app.",
            "Request to pay INR 450 from merchant ABC. Approve to pay.",
            "Mandate created for Rs 199/month for Netflix.",
            "Autopay scheduled for Rs 499 on 15th.",
            "Payment of Rs 1,000 is pending.",
            "Transaction of Rs 500 initiated.",
            "Payment of Rs 800 in progress.",
            "Pre-approved personal loan of ₹5,00,000 at 10.5% interest. Apply now.",
            // Promos that mention voucher WITHOUT payment context.
            "Congratulations! You have won Rs 500 cashback voucher on PhonePe. Claim now.",
            "Received Rs 100 cashback voucher from Paytm. Use code VOUCH10.",
            "You have won Rs 500 cashback voucher. Claim now.",
            "Win up to Rs 10,000 on Cred. Spin now.",
            "Your credit limit of Rs 75,000 is approved. Click to activate.",
            // "Earn Rs 500 by referring..." carries no spam keyword — Dart nulls
            // it at the payment-verb gate, not here. Covered in tests/parity.rs.
            "Invest Rs 500 in top mutual funds today.",
            "Your ICICI Credit Card statement for Dec has been generated. Total amount due: Rs 4,500.",
            "Your Credit Line on UPI A/C 8912 Statement for Oct is generated. Total Due: Rs.2,450, Min Due: Rs.500, Due Date: 05-Nov-2026. AutoPay scheduled.",
            "UPI Circle Approval Request: Rohan has requested payment of ₹1,200 to Amazon. Tap to approve using your UPI PIN before 15 mins.",
            "Rohan has requested approval for ₹1,200 payment to Amazon via UPI Circle. Approve in app before 15 mins.",
            "Your A/c 9912 debited by Rs.1,000 on 12-Oct-26 towards UPI LITE top-up. Ref no 429212345678.",
            "₹1,000 debited from A/c XX9912 towards UPI Lite top-up. Avail Bal: ₹14,000.",
            "Important: Effective 1 Jan 27, SMS alerts will be sent only for txns above Rs 100. No charges will apply for these SMSs.",
        ] {
            assert!(is_non_transaction(s), "{s}");
        }
    }

    #[test]
    fn rejects_upi_autopay_pre_debit_alerts() {
        for s in [
            // NPCI OC-151 Annexure A official issuer bank pre-debit SMS
            "UPI AutoPay for Netflix India debit of Rs 499.00 is scheduled on 15/10/2026, 10:00. Please ensure sufficient balance in your account.",
            // Pre-debit notification with "pre-debit" and "will be debited"
            "Pre-debit notification: Rs 649.00 will be debited from your A/c XX1234 on 18-Oct-26 towards Spotify UPI AutoPay mandate UMN 9876543210.",
            // Upcoming Auto-Pay (hyphenated) + "scheduled to be debited"
            "Upcoming Auto-Pay alert: Rs 1,299.00 is scheduled to be debited from HDFC Bank A/c XX4321 on 20-Oct-26 for Amazon Prime.",
            // Space-separated "pre debit" + "due to be debited"
            "Alert: Pre debit notice for your UPI AutoPay mandate towards JioFiber. Rs 999.00 is due to be debited on 22-10-2026.",
            // Pre-transaction notification (RBI E-mandate Framework 2026)
            "Pre-transaction notification: Your A/c XX5501 will be charged INR 199.00 for Apple Services mandate on 25-Oct-26.",
            // NPCI 24h-prior PDN with UMN: and "is scheduled on"
            "UPI AutoPay for Spotify debit of Rs 119.00 is scheduled on 15/11/2026. UMN: 1234567890@okicici. Please ensure sufficient balance.",
            // Mandate lifecycle alerts (paused / revoked)
            "UPI AutoPay mandate set towards Netflix India with Rs 499.00 is mandate paused from 01/11/2026 to 30/11/2026.",
            "Your UPI AutoPay mandate towards Hotstar for Rs 299.00 has been revoked. Mandate revoked successfully.",
        ] {
            assert!(is_non_transaction(s), "{s}");
        }
    }

    #[test]
    fn keeps_real_payments() {
        for s in [
            "₹450 paid to Swiggy using UPI UPI Ref 123456789012",
            "₹5000 received from Akash. UPI Ref 123456789012",
            "Paid Rs 150 on Swiggy. Earn up to Rs 20 cashback on next order.",
            // Audit #6: a voucher mention in a REAL payment is not spam.
            "Paid Rs 200 to Swiggy using voucher. UPI Ref 123456789012",
            "INR 500.00 debited for Amazon voucher purchase. UPI Ref 987654321012",
            "INR 899.00 refunded to your A/c XX1234 from Amazon. UPI Ref: 102938475610",
            "Dear Customer, INR 2,450.00 has been drawn from your Pre-sanctioned Credit Line A/C ending 8912 for payment to Zomato via UPI on 12-Oct-26. Utilized Limit: INR 12,450.00, Avl Credit Line: INR 37,550.00.",
            "UPI Circle Alert: ₹450.00 debited from A/c XX3412 by delegated user Rohan at Zepto on 12-Oct-26. Circle Spend this month: ₹450/₹15,000.",
            "UPI LITE: ₹120.00 paid to Mother Dairy. Remaining UPI LITE balance: ₹880.00.",
            "Debited INR 1,845.50 (SGD 28.50) from A/c XX4412 at Toast Box Singapore via UPI. Forex markup incl. Ref: 429312345678",
            "Alert: You've spent Rs.1,200.00 on CREDIT CARD xx4589 at Swiggy on 12-Oct-26 via UPI. Avl Lmt: Rs.45,000.00. - HDFC Bank",
            "Dear Customer, your ICICI Bank Credit Card ending 1092 has been debited with INR 350.00 on 12-Oct-26 14:30:00 at Chai Point via UPI. Avl Lmt: INR 85,000.00. - ICICI Bank",
            "Rs.500.00 spent on your SBI Credit Card ending 3341 on 12/10/26 at Zepto via UPI. Avl Lmt: Rs.25,000.00. - SBI Card",
            "Transaction alert: INR 750.00 spent on Axis Bank Credit Card XX9912 via UPI at Uber on 12-10-26 18:20:00. Avl Lmt: INR 60,000.00.",
            "Sent INR 300.00 from Kotak Credit Card XX7821 to Starbucks on 12-Oct-26 via UPI. Avl limit: INR 50,000.00.",
            // Executed AutoPay debit containing UMN: must NOT be rejected
            "Rs 499.00 debited from A/c XX1234 towards Netflix UPI AutoPay UMN: 1234567890. Ref 623829102812.",
        ] {
            assert!(!is_non_transaction(s), "{s}");
        }
    }

    #[test]
    fn rejects_edge_non_transactions_without_completed_tx() {
        for s in [
            // Convert-to-EMI invitations quoting past spend
            "Convert your spend of Rs 5,000 into easy EMI",
            "Eligible to convert your recent spend of Rs 8,000 into EMI",
            // IPO / ASBA fund-blocking holds
            "Rs 15,000 blocked for IPO application",
            "Rs 15,000 blocked for IPO XYZ Ltd",
            "ASBA mandate for Rs 15,000 registered for ABC IPO",
            // Reward e-voucher delivery notices (not purchases)
            "Your e-voucher worth Rs 500 has been delivered",
            "Your reward e-voucher of Rs 250 has been dispatched to your email",
            // Pre-approved loan ads with currency figures
            "Pre-approved loan up to Rs 5 lakh. Apply now.",
            "Special offer: Pre approved personal loan of Rs 3,00,000 at 10.5%",
        ] {
            assert!(is_non_transaction(s), "{s}");
        }
    }

    #[test]
    fn postpaid_never_triggers_paid_verb() {
        assert!(!has_completed_word(
            "your airtel postpaid bill of rs 599",
            &["paid"]
        ));
        assert!(!has_completed_word(
            "your airtel post-paid bill of rs 599",
            &["paid"]
        ));
        assert!(!has_settled_verb(
            "your airtel post-paid bill of rs 599 is due"
        ));
        assert!(!has_unnegated_word(
            "your airtel post-paid bill of rs 599",
            "paid"
        ));
        assert!(is_non_transaction(
            "Your Airtel postpaid bill of Rs 599 is due on 15-Nov-26"
        ));
        assert!(is_non_transaction(
            "Your Airtel post-paid bill of Rs 599 is due on 15-Nov-26"
        ));
        // Genuine payment of a postpaid bill still keeps paid verb.
        assert!(has_completed_word(
            "rs 599 paid for airtel postpaid bill",
            &["paid"]
        ));
    }

    #[test]
    fn keeps_completed_payment_with_edge_promo_footer() {
        for s in [
            "Rs 500 debited from A/c XX1234 at Swiggy. Pre-approved loan up to Rs 5 lakh",
            "Rs 5,000 debited from A/c XX1234 at Amazon. Convert your spend into easy EMI.",
            "Rs 1,200 paid to Zomato via UPI. Your e-voucher worth Rs 100 has been delivered.",
        ] {
            assert!(!is_non_transaction(s), "{s}");
        }
    }

    #[test]
    fn normalizes_invisible_bidi_and_arabic_persian_digits() {
        let plain = "Rs 450 paid to Swiggy";
        assert!(matches!(
            strip_invisible_and_normalize_digits(plain),
            Cow::Borrowed(_)
        ));
        assert_eq!(strip_invisible_and_normalize_digits(plain), plain);

        assert_eq!(
            strip_invisible_and_normalize_digits(
                "O\u{200B}T\u{200C}P\u{200D}\u{200E}\u{200F}\u{061C}\u{202A}\u{202E}\u{202C}\u{FEFF}"
            ),
            "OTP"
        );
        assert_eq!(
            strip_invisible_and_normalize_digits(
                "\u{0660}\u{0661}\u{0662}\u{0663}\u{0664}\u{0665}\u{0666}\u{0667}\u{0668}\u{0669}"
            ),
            "0123456789"
        );
        assert_eq!(
            strip_invisible_and_normalize_digits(
                "\u{06F0}\u{06F1}\u{06F2}\u{06F3}\u{06F4}\u{06F5}\u{06F6}\u{06F7}\u{06F8}\u{06F9}"
            ),
            "0123456789"
        );
    }

    #[test]
    fn rejects_zero_width_bidi_and_non_ascii_digit_obfuscated_spam() {
        for s in [
            // Zero-width obfuscated OTP
            "O\u{200B}T\u{200C}P 123456 for txn of Rs 500",
            "Your O\u{200D}T\u{FEFF}P is 928301",
            // BiDi control obfuscated promo / cashback
            "c\u{200E}ashback up to Rs 100 on your first UPI payment",
            "\u{202E}pre-approved\u{202C} loan of Rs 50,000. Apply now.",
            "cl\u{061C}aim your reward of Rs 500\u{202A}",
            // Arabic-Indic and Persian-digit OTPs
            "OTP\u{06F1}\u{06F2}\u{06F3}\u{06F4}\u{06F5}\u{06F6} for txn at Amazon",
            "Use code \u{0664}\u{0668}\u{0662}\u{0669} for your payment of Rs 999",
            "O\u{200B}TP\u{06F1}\u{06F2}\u{06F3}\u{06F4} for Rs 1000",
        ] {
            assert!(is_non_transaction(s), "{s}");
        }
    }
}
