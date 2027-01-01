use kharcha_core::dedupe::{CaptureCandidate, CaptureDecision, DRIFT_SECS, ExistingRow, WINDOW_MS};
use kharcha_core::ffi::{check_capture, check_capture_batch, dedupe_window_ms};

fn row(
    upi_ref: Option<&str>,
    amount_paise: i64,
    is_income: bool,
    txn_ms: i64,
    is_deleted: bool,
    content_hash: Option<u64>,
) -> ExistingRow {
    ExistingRow {
        upi_ref: upi_ref.map(str::to_string),
        amount_paise,
        is_income,
        txn_ms,
        is_deleted,
        content_hash,
    }
}

fn cand(
    upi_ref: Option<&str>,
    amount_paise: i64,
    is_income: bool,
    txn_ms: i64,
    content_hash: Option<u64>,
) -> CaptureCandidate {
    CaptureCandidate {
        upi_ref: upi_ref.map(str::to_string),
        amount_paise,
        is_income,
        txn_ms,
        content_hash,
    }
}

#[test]
fn dedupe_window_ms_matches_drift_secs() {
    assert_eq!(dedupe_window_ms(), DRIFT_SECS * 1000);
    assert_eq!(dedupe_window_ms(), 300_000);
}

#[test]
fn deleted_row_cases() {
    // 1. ref-only-deleted (trim + NOCASE)
    let ex_ref = vec![row(Some("  T2408ABC  "), 10_000, false, 1_000, true, None)];
    assert_eq!(
        check_capture(Some("t2408abc".into()), 10_000, false, 1_500, None, ex_ref),
        CaptureDecision::SkipDeleted
    );

    // 2. hash-only-deleted (non-zero hash)
    let ex_hash = vec![row(None, 10_000, false, 1_000, true, Some(42))];
    assert_eq!(
        check_capture(None, 10_000, false, 1_500, Some(42), ex_hash),
        CaptureDecision::SkipDeleted
    );

    // 3. zero/empty hash on deleted row does NOT block
    let ex_zero = vec![row(None, 10_000, false, 1_000, true, Some(0))];
    assert_eq!(
        check_capture(None, 10_000, false, 1_500, Some(0), ex_zero),
        CaptureDecision::Insert
    );

    // 4. deleted-outside-window blocks matching ref, allows fresh ref-less hash repeat
    let ex_old = vec![row(Some("REF999"), 10_000, false, 1_000, true, Some(99))];
    assert_eq!(
        check_capture(
            Some("ref999".into()),
            10_000,
            false,
            1_000 + WINDOW_MS * 100,
            None,
            ex_old.clone()
        ),
        CaptureDecision::SkipDeleted
    );
    assert_eq!(
        check_capture(
            None,
            10_000,
            false,
            1_000 + WINDOW_MS * 100,
            Some(99),
            ex_old
        ),
        CaptureDecision::Insert
    );

    // 5. deleted-diff-amount still blocks on matching ref or hash
    let ex_amt = vec![row(Some("REF777"), 50_000, false, 1_000, true, Some(77))];
    assert_eq!(
        check_capture(
            Some("ref777".into()),
            99_900,
            true,
            2_000,
            None,
            ex_amt.clone()
        ),
        CaptureDecision::SkipDeleted
    );
    assert_eq!(
        check_capture(None, 99_900, true, 2_000, Some(77), ex_amt),
        CaptureDecision::SkipDeleted
    );

    // 6. deleted row never participates in live window/PSP matching
    let ex_del_psp = vec![row(
        Some("T2408123456"),
        50_000,
        false,
        1_000_000,
        true,
        None,
    )];
    assert_eq!(
        check_capture(
            Some("423112345678".into()),
            50_000,
            false,
            1_000_000 + 60_000,
            Some(123),
            ex_del_psp
        ),
        CaptureDecision::Insert
    );
}

#[test]
fn batch_chunk_staging_250_items_and_order_invariance() {
    let base_ts = 1_000_000_i64;
    let mut cands = Vec::with_capacity(250);
    for i in 0..250_i64 {
        let ref_id = format!("REF{i:04}");
        cands.push(cand(
            Some(&ref_id),
            1000 + i,
            false,
            base_ts + i * 10_000,
            Some((i + 1) as u64),
        ));
    }
    // Duplicate of item 100 (different case, whitespace).
    cands[200] = cand(
        Some("  ref0100  "),
        1100,
        false,
        base_ts + 200 * 10_000,
        Some(101),
    );

    let decisions = check_capture_batch(cands.clone(), vec![]);
    assert_eq!(decisions.len(), 250);
    // Newest-first processes index 200 before index 100 -> 200 inserts, 100 skips.
    assert_eq!(decisions[200], CaptureDecision::Insert);
    assert_eq!(
        decisions[100],
        CaptureDecision::Skip {
            backfill_ref: false
        }
    );
    assert_eq!(
        decisions
            .iter()
            .filter(|d| **d == CaptureDecision::Insert)
            .count(),
        249
    );

    // Reverse input order: same semantic result per candidate.
    let mut rev = cands.clone();
    rev.reverse();
    let rev_decisions = check_capture_batch(rev, vec![]);
    assert_eq!(rev_decisions.len(), 250);
    for (i, d) in decisions.iter().enumerate() {
        assert_eq!(d, &rev_decisions[249 - i], "mismatch at index {i}");
    }
}

#[test]
fn batch_preserves_deferred_backfill_ref() {
    let existing = vec![row(None, 45_000, false, 100_000, false, Some(9))];
    let cands = vec![cand(Some("NEWREF12"), 45_000, false, 160_000, Some(9))];
    assert_eq!(
        check_capture_batch(cands, existing),
        vec![CaptureDecision::Skip { backfill_ref: true }]
    );
}

#[test]
fn ffi_cap_boundaries() {
    // Vec cap: 10000 allowed, 10001 rejected (fail-closed).
    let exact_10k = vec![row(None, 100, false, 0, false, None); 10_000];
    assert_eq!(
        check_capture(
            Some("UNIQUE_REF".into()),
            999,
            false,
            500_000,
            None,
            exact_10k
        ),
        CaptureDecision::Insert
    );

    let over_10k = vec![row(None, 100, false, 0, false, None); 10_001];
    assert_eq!(
        check_capture(
            Some("UNIQUE_REF".into()),
            999,
            false,
            500_000,
            None,
            over_10k
        ),
        CaptureDecision::Skip {
            backfill_ref: false
        }
    );

    // String cap: 16384 bytes allowed, 16385 bytes rejected (fail-closed).
    let ok_ref = "A".repeat(16_384);
    assert_eq!(
        check_capture(Some(ok_ref), 999, false, 500_000, None, vec![]),
        CaptureDecision::Insert
    );

    let over_ref = "A".repeat(16_385);
    assert_eq!(
        check_capture(Some(over_ref), 999, false, 500_000, None, vec![]),
        CaptureDecision::Skip {
            backfill_ref: false
        }
    );
}
