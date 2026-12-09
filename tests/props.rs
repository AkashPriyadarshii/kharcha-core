//! K4a hostile-input properties. These are black-box tests: no parser source is
//! touched, and every run uses a fixed RNG seed so a failure reproduces exactly.
//! Override the case count with `PROPTEST_CASES=N` for a deeper local/weekly run.

use kharcha_core::engine::{self, MAX_BODY_BYTES};
use kharcha_core::money::parse_amount_paise;
use kharcha_core::parser::parse_upi_notification;
use kharcha_core::split::{simplify_debts, split_bill_paisa};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

const SEED: u64 = 0x4B34_2026; // K4 2026

fn runner(cases: u32) -> TestRunner {
    let mut config = Config::default();
    // Config::default() already reads PROPTEST_RNG_SEED; only pin when unset.
    if config.rng_seed == RngSeed::Random {
        config.rng_seed = RngSeed::Fixed(SEED);
    }
    config.cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(cases);
    TestRunner::new(config)
}

/// Independent reference: same rounding rule as the public contract, in i128 so
/// overflow is visible before i64 narrowing.
fn reference_paise(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('-') {
        return None;
    }
    let (int_part, frac_part) = match s.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    if !int_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let int_val: i128 = if int_part.is_empty() {
        frac_part?;
        0
    } else {
        int_part.parse::<i128>().ok()?
    };
    let mut paise = int_val.checked_mul(100)?;
    if let Some(frac) = frac_part {
        if !frac.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let digits: Vec<i128> = frac
            .chars()
            .take(3)
            .map(|c| i128::from(c as u8 - b'0'))
            .collect();
        paise = paise.checked_add(digits.first().copied().unwrap_or(0) * 10)?;
        paise = paise.checked_add(digits.get(1).copied().unwrap_or(0))?;
        if digits.get(2).is_some_and(|d| *d >= 5) {
            paise = paise.checked_add(1)?;
        }
    }
    i64::try_from(paise).ok()
}

#[test]
fn money_extremes_return_none_not_wrapped_paise() {
    assert_eq!(parse_amount_paise(Some("9223372036854775807")), None);
    assert_eq!(
        parse_amount_paise(Some("92233720368547758.07")),
        Some(i64::MAX)
    );
    assert_eq!(parse_amount_paise(Some("92233720368547758.099")), None);
    assert_eq!(parse_amount_paise(Some(&format!("{}", i64::MIN))), None);
}

#[test]
fn parse_amount_paise_never_panics_on_arbitrary_unicode() {
    let text = prop::collection::vec(any::<char>(), 0..=80);
    runner(256)
        .run(&text, |chars| {
            let s: String = chars.into_iter().collect();
            let got = parse_amount_paise(Some(&s));
            prop_assert!(got.is_none_or(|paise| paise >= 0));
            Ok(())
        })
        .unwrap();
}

#[test]
fn parse_amount_paise_matches_i128_reference() {
    let numeric = (
        prop::collection::vec(0u8..=9, 0..=20),
        prop::collection::vec(0u8..=9, 0..=6),
    )
        .prop_map(|(int_digits, frac_digits)| {
            let int_part: String = int_digits.into_iter().map(|d| (b'0' + d) as char).collect();
            let frac_part: String = frac_digits
                .into_iter()
                .map(|d| (b'0' + d) as char)
                .collect();
            format!("{int_part}.{frac_part}")
        });
    runner(256)
        .run(&numeric, |s| {
            prop_assert_eq!(parse_amount_paise(Some(&s)), reference_paise(&s));
            Ok(())
        })
        .unwrap();
}

#[test]
fn split_bill_paisa_conserves_every_i64_extreme() {
    runner(256)
        .run(&(any::<i64>(), 1usize..=200), |(total, count)| {
            let parts = split_bill_paisa(total, count);
            prop_assert_eq!(parts.len(), count);
            prop_assert_eq!(
                parts.iter().map(|p| i128::from(*p)).sum::<i128>(),
                i128::from(total)
            );
            let low = *parts.iter().min().unwrap();
            let high = *parts.iter().max().unwrap();
            prop_assert!(i128::from(high) - i128::from(low) <= 1);
            Ok(())
        })
        .unwrap();
    assert!(split_bill_paisa(1, 0).is_empty());
    assert!(split_bill_paisa(1, 10_001).is_empty());
    for extreme in [i64::MIN, i64::MAX] {
        let parts = split_bill_paisa(extreme, 3);
        assert_eq!(
            parts.iter().map(|p| i128::from(*p)).sum::<i128>(),
            i128::from(extreme)
        );
        assert_eq!(parts.iter().max().unwrap() - parts.iter().min().unwrap(), 1);
    }
}

fn balance_strategy() -> impl Strategy<Value = Vec<(String, i64)>> {
    prop::collection::vec(-1_000i64..=1_000, 0..=8).prop_map(|values| {
        let mut balances: Vec<(String, i64)> = values
            .into_iter()
            .enumerate()
            .map(|(i, v)| (format!("p{i}"), v))
            .collect();
        // Most cases must actually reach the settlement path, not just the
        // conservation guard: append the exact negative adjustment.
        let sum: i128 = balances.iter().map(|(_, b)| i128::from(*b)).sum();
        if let Ok(adjust) = i64::try_from(-sum) {
            let i = balances.len();
            balances.push((format!("p{i}"), adjust));
        }
        balances
    })
}

#[test]
fn simplify_debts_never_returns_negative_or_wrapped_money() {
    runner(256)
        .run(&balance_strategy(), |balances| {
            let settlements = simplify_debts(&balances);
            prop_assert!(settlements.iter().all(|s| s.amount_paise > 0));
            prop_assert!(settlements.len() <= balances.len());

            let mut net: std::collections::HashMap<&str, i128> = std::collections::HashMap::new();
            for (name, balance) in &balances {
                *net.entry(name.as_str()).or_insert(0) += i128::from(*balance);
            }
            for s in &settlements {
                *net.entry(s.debtor.as_str()).or_insert(0) += i128::from(s.amount_paise);
                *net.entry(s.creditor.as_str()).or_insert(0) -= i128::from(s.amount_paise);
            }
            prop_assert!(net.values().all(|v| *v == 0));
            Ok(())
        })
        .unwrap();

    // Regression shapes from R1: debug panicked at -MIN; release wrapped to a
    // negative settlement. Both builds must now return empty.
    assert!(
        simplify_debts(&[
            ("A".into(), i64::MIN),
            ("B".into(), i64::MAX),
            ("C".into(), 1),
        ])
        .is_empty()
    );
    assert!(simplify_debts(&[("A".into(), i64::MIN)]).is_empty());
    assert!(
        simplify_debts(&[
            ("A".into(), i64::MAX),
            ("B".into(), i64::MAX),
            ("C".into(), i64::MIN),
            ("D".into(), 2),
        ])
        .is_empty()
    );
}

#[test]
fn parser_never_panics_on_bounded_random_text() {
    let body = prop::collection::vec(any::<char>(), 0..=512);
    let sender = prop::collection::vec(any::<char>(), 0..=64);
    runner(64)
        .run(&(body, sender, any::<i64>()), |(body, sender, ts)| {
            let body: String = body.into_iter().collect();
            let sender: String = sender.into_iter().collect();
            let parsed = engine::parse(&body, &sender, ts);
            let direct = parse_upi_notification(&body);
            let batch = engine::parse_batch(&[(&body, &sender, ts)]);
            prop_assert_eq!(parsed, batch.into_iter().next().flatten());
            prop_assert_eq!(parse_upi_notification(&body), direct); // deterministic
            Ok(())
        })
        .unwrap();

    // Explicit hostile shapes: cap boundary, NUL, RTL override, emoji, broken UTF-8-ish text.
    let oversize = format!("{}₹1,234.56 paid to x", "a".repeat(MAX_BODY_BYTES));
    assert!(engine::parse(&oversize, "HDFCBK", 0).is_none());
    for s in [
        "₹1,234 debited from A/c • UPI/123\u{0000}456",
        "\u{202e}₹500 credited to wallet\u{202c}",
        "😀😀 paid ₹1 UPI ref 42",
        "\u{0000}\u{0001}\u{007f}",
    ] {
        let _ = engine::parse(s, "com.whatsapp", i64::MIN);
        let _ = parse_upi_notification(s);
    }
}
