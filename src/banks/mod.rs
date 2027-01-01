//! Modular, content-aware bank SMS parser registry.
//!
//! Dispatches across commercial/PSU banks, payment banks/cards/wallets,
//! small-finance/regional/co-op/foreign-in-India banks, and global banks.
//! Shared senders are never shadowed: every matching group is tried and the
//! first `Some(ParsedPayment)` wins.

pub mod big_banks;
pub mod fintech_cards;
pub mod global_banks;
pub mod regional_banks;

use crate::dlt::canonical_sender_key;
use crate::parser::ParsedPayment;

/// Resolves a human-readable bank/issuer name from a raw or DLT-wrapped sender.
pub fn resolve_bank_name(sender: &str) -> Option<&'static str> {
    let key = canonical_sender_key(sender);
    if key.is_empty() {
        return None;
    }
    big_banks::big_bank_name(&key)
        .or_else(|| fintech_cards::fintech_bank_name(&key))
        .or_else(|| regional_banks::regional_bank_name(&key))
        .or_else(|| global_banks::global_bank_name(&key))
}

/// Content-aware bank SMS parse across all registered bank groups.
pub fn parse_bank_sms(sender: &str, body: &str) -> Option<ParsedPayment> {
    let key = canonical_sender_key(sender);
    if key.is_empty() {
        return None;
    }
    big_banks::parse_big_bank_sms(&key, body)
        .or_else(|| fintech_cards::parse_fintech_sms(&key, body))
        .or_else(|| regional_banks::parse_regional_bank_sms(&key, body))
        .or_else(|| global_banks::parse_global_bank_sms(&key, body))
}
