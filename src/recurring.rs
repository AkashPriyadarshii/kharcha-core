//! Recurring Subscription Detection: detects repeating merchant/amount cadences.

use std::collections::BTreeMap;

const DAY_MS: i64 = 86_400_000;

/// Minimal transaction input for recurring cadence detection.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RecurringInput {
    pub merchant: String,
    pub amount_paise: i64,
    pub timestamp_ms: i64,
}

/// Detected billing cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Cadence {
    Weekly,
    Monthly,
    Yearly,
}

/// A detected recurring subscription.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RecurringSubscription {
    pub merchant: String,
    pub amount_paise: i64,
    pub cadence: Cadence,
    pub occurrences: u32,
    pub last_timestamp_ms: i64,
    pub next_expected_ms: i64,
}

fn classify_cadence(avg_interval_days: i64) -> Option<(Cadence, i64)> {
    match avg_interval_days {
        5..=9 => Some((Cadence::Weekly, 7 * DAY_MS)),
        26..=35 => Some((Cadence::Monthly, 30 * DAY_MS)),
        350..=380 => Some((Cadence::Yearly, 365 * DAY_MS)),
        _ => None,
    }
}

/// Detects recurring subscriptions from a slice of transactions.
/// Groups by `(lowercase trimmed merchant, amount_paise)` for positive amounts
/// with at least 2 occurrences matching Weekly, Monthly, or Yearly cadences.
pub fn detect_recurring(txns: &[RecurringInput]) -> Vec<RecurringSubscription> {
    let mut groups: BTreeMap<(String, i64), (String, Vec<i64>)> = BTreeMap::new();

    for t in txns {
        let trimmed = t.merchant.trim();
        if trimmed.is_empty() || t.amount_paise <= 0 {
            continue;
        }
        let key = (trimmed.to_ascii_lowercase(), t.amount_paise);
        groups
            .entry(key)
            .and_modify(|(_, ts)| ts.push(t.timestamp_ms))
            .or_insert_with(|| (trimmed.to_string(), vec![t.timestamp_ms]));
    }

    let mut out = Vec::new();
    for ((_, amount_paise), (display_merchant, mut timestamps)) in groups {
        if timestamps.len() < 2 {
            continue;
        }
        timestamps.sort_unstable();
        let intervals: Vec<i64> = timestamps
            .windows(2)
            .map(|w| w[1].saturating_sub(w[0]) / DAY_MS)
            .collect();
        let sum_days: i128 = intervals.iter().map(|&d| i128::from(d)).sum();
        let avg_days = i64::try_from(sum_days / (intervals.len() as i128)).unwrap_or(i64::MAX);

        if let Some((cadence, step_ms)) = classify_cadence(avg_days) {
            // len >= 2 was checked above; the let-else keeps this panic-free
            // even if that guard is ever refactored away.
            let Some(&last_ts) = timestamps.last() else {
                continue;
            };
            out.push(RecurringSubscription {
                merchant: display_merchant,
                amount_paise,
                cadence,
                // Truncation-safe: >u32::MAX rows collapse to the wire max
                // instead of wrapping to a small/zero count.
                occurrences: u32::try_from(timestamps.len()).unwrap_or(u32::MAX),
                last_timestamp_ms: last_ts,
                next_expected_ms: last_ts.saturating_add(step_ms),
            });
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_monthly_and_weekly_subscriptions() {
        let base = 1_700_000_000_000_i64;
        let txns = vec![
            RecurringInput {
                merchant: "Netflix".into(),
                amount_paise: 64900,
                timestamp_ms: base,
            },
            RecurringInput {
                merchant: "netflix".into(),
                amount_paise: 64900,
                timestamp_ms: base + 30 * DAY_MS,
            },
            RecurringInput {
                merchant: "Netflix".into(),
                amount_paise: 64900,
                timestamp_ms: base + 61 * DAY_MS,
            },
            RecurringInput {
                merchant: "Swiggy One".into(),
                amount_paise: 9900,
                timestamp_ms: base,
            },
            RecurringInput {
                merchant: "Swiggy One".into(),
                amount_paise: 9900,
                timestamp_ms: base + 7 * DAY_MS,
            },
            // One-off should be ignored
            RecurringInput {
                merchant: "Amazon".into(),
                amount_paise: 120000,
                timestamp_ms: base,
            },
        ];

        let subs = detect_recurring(&txns);
        assert_eq!(subs.len(), 2);
        assert_eq!(subs[0].merchant, "Netflix");
        assert_eq!(subs[0].cadence, Cadence::Monthly);
        assert_eq!(subs[0].occurrences, 3);
        assert_eq!(subs[1].merchant, "Swiggy One");
        assert_eq!(subs[1].cadence, Cadence::Weekly);
        assert_eq!(subs[1].occurrences, 2);
    }

    #[test]
    fn hostile_timestamps_cant_panic() {
        let txns = vec![
            RecurringInput {
                merchant: "Test".into(),
                amount_paise: 1000,
                timestamp_ms: i64::MIN,
            },
            RecurringInput {
                merchant: "Test".into(),
                amount_paise: 1000,
                timestamp_ms: i64::MAX,
            },
        ];
        assert!(detect_recurring(&txns).is_empty());
    }
}
