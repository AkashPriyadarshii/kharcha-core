//! v0.4 Ticket T5 — A7 Edge & Boundary Tests.

use kharcha_core::{
    CaptureDecision, ExistingRow, RecurringInput, WINDOW_MS, decide_capture, detect_recurring,
    encode_inbox_line, outcome::MAX_SNIPPET_CHARS, parse_outcome, split::split_bill_paisa,
};

fn row(upi_ref: Option<&str>, amount_paise: i64, is_income: bool, txn_ms: i64) -> ExistingRow {
    ExistingRow {
        upi_ref: upi_ref.map(str::to_string),
        amount_paise,
        is_income,
        txn_ms,
        is_deleted: false,
        content_hash: None,
    }
}

#[test]
fn utf8_emoji_and_devanagari_char_boundaries_never_panic() {
    // Mix of ASCII, Devanagari (3-byte UTF-8), and emoji (4-byte UTF-8) exceeding MAX_SNIPPET_CHARS.
    let prefix = "Paid Rs. 250.00 to चाय वाला 🍵☕ ";
    let filler = "नमस्ते🙏🔥".repeat(40);
    let body = format!("{prefix}{filler}");

    let outcome = parse_outcome(&body, "VM-HDFCBK", 1_700_000_000_000);
    if let Some(snippet) = outcome.evidence_snippet {
        assert!(snippet.chars().count() <= MAX_SNIPPET_CHARS);
        assert!(snippet.is_char_boundary(snippet.len()));
    }

    // Pure emoji / Devanagari non-financial body.
    let non_fin = parse_outcome("🎉🎊 बधाई हो 🙏 नमस्ते", "VM-TESTBK", 1_700_000_000_000);
    assert_eq!(non_fin.kind, "non_financial");

    // encode_inbox_line preserves multi-byte UTF-8 cleanly.
    let line = encode_inbox_line("com.test.app", &body, "2027-01-01T00:00:00Z");
    assert!(line.contains("चाय वाला 🍵☕"));
    assert!(line.contains("नमस्ते🙏🔥"));
}

#[test]
fn decide_capture_handles_i64_min_and_max_timestamps_without_overflow() {
    let min_row = vec![row(None, 50_000, false, i64::MIN)];
    // Exact match at i64::MIN -> skip (same ref-less unhashed legacy row).
    assert_eq!(
        decide_capture(None, 50_000, false, i64::MIN, None, &min_row),
        CaptureDecision::Skip {
            backfill_ref: false
        }
    );
    // Inside +WINDOW_MS from i64::MIN -> skip.
    assert_eq!(
        decide_capture(None, 50_000, false, i64::MIN + WINDOW_MS, None, &min_row),
        CaptureDecision::Skip {
            backfill_ref: false
        }
    );
    // Outside +WINDOW_MS from i64::MIN -> insert.
    assert_eq!(
        decide_capture(
            None,
            50_000,
            false,
            i64::MIN + WINDOW_MS + 1,
            None,
            &min_row
        ),
        CaptureDecision::Insert
    );
    // Far away at i64::MAX -> insert, no overflow.
    assert_eq!(
        decide_capture(None, 50_000, false, i64::MAX, None, &min_row),
        CaptureDecision::Insert
    );

    let max_row = vec![row(None, 50_000, false, i64::MAX)];
    // Inside -WINDOW_MS from i64::MAX -> skip.
    assert_eq!(
        decide_capture(None, 50_000, false, i64::MAX - WINDOW_MS, None, &max_row),
        CaptureDecision::Skip {
            backfill_ref: false
        }
    );
    // Outside -WINDOW_MS from i64::MAX -> insert.
    assert_eq!(
        decide_capture(
            None,
            50_000,
            false,
            i64::MAX - WINDOW_MS - 1,
            None,
            &max_row
        ),
        CaptureDecision::Insert
    );
    // Far away at i64::MIN -> insert, no overflow.
    assert_eq!(
        decide_capture(None, 50_000, false, i64::MIN, None, &max_row),
        CaptureDecision::Insert
    );
}

#[test]
fn split_bill_paisa_edge_counts_and_cap() {
    assert!(split_bill_paisa(10_000, 0).is_empty());
    assert_eq!(split_bill_paisa(10_000, 1), vec![10_000]);

    let at_cap = split_bill_paisa(10_005, 10_000);
    assert_eq!(at_cap.len(), 10_000);
    assert_eq!(at_cap.iter().sum::<i64>(), 10_005);

    assert!(split_bill_paisa(10_005, 10_001).is_empty());
}

#[test]
fn encode_inbox_line_escapes_line_separators_and_quotes() {
    let line = encode_inbox_line(
        "pkg\"name",
        "before\u{2028}mid\u{2029}after\"end\\slash",
        "2027-01-01T00:00:00Z",
    );
    assert!(line.contains(r#"pkg\"name"#));
    assert!(line.contains(r"\u2028"));
    assert!(line.contains(r"\u2029"));
    assert!(line.contains(r#"\"end\\slash"#));
    assert!(!line.contains('\u{2028}'));
    assert!(!line.contains('\u{2029}'));
}

#[test]
fn detect_recurring_empty_and_large_inputs_never_panic() {
    assert!(detect_recurring(&[]).is_empty());

    let day_ms = 86_400_000_i64;
    let base = 1_700_000_000_000_i64;
    let mut txns = Vec::with_capacity(5_000);
    for i in 0..5_000_i64 {
        txns.push(RecurringInput {
            merchant: format!("Merchant{}", i % 20),
            amount_paise: 1000 + (i % 5) * 100,
            timestamp_ms: base + (i / 20) * 30 * day_ms,
        });
    }
    let _subs = detect_recurring(&txns);
}
