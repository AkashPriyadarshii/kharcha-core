//! kharcha-core — deterministic core of the Kharcha UPI expense tracker.
//!
//! Rule-based, no AI. Pure functions: SMS/notification text in, structured
//! payment out. Ports of `lib/core/*` (Dart) + `GenericUpiParser.kt` +
//! the `insertCaptured` dedupe rules.

pub mod banks;
pub mod categorize;
pub mod currency;
pub mod dedupe;
pub mod dlt;
pub mod engine;
pub mod ffi;
pub mod filter;
pub mod money;
pub mod non_transaction;
pub mod outcome;
pub mod parser;
pub mod recurring;
pub mod rules;
pub mod split;

pub use categorize::{Rule, categorize, normalize_merchant};
pub use dedupe::{CaptureDecision, DRIFT_SECS, ExistingRow, WINDOW_MS, decide_capture};
pub use dlt::is_promotional_sender;
pub use engine::{ParsedTransaction, parse, parse_batch};
pub use filter::{TransactionFilter, TxRow};
pub use money::parse_amount_paise;
pub use non_transaction::is_non_transaction;
pub use outcome::{CardBillExtract, ParseOutcome, parse_outcome, parse_outcomes_batch};
pub use parser::{ParsedPayment, encode_inbox_line, parse_upi_notification};
pub use recurring::{Cadence, RecurringInput, RecurringSubscription, detect_recurring};
pub use rules::{RuleCondition, RuleMatch, SmartRule, apply_smart_rules};
pub use split::{DebtSettlement, simplify_debts, split_bill_paisa};

uniffi::setup_scaffolding!();
