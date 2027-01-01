<!-- Title: kharcha-core — deterministic Rust engine for UPI expense tracking -->
<!-- Description: Rule-based Rust core that turns UPI/SMS/notification text into structured payments. Modular 187-bank registry, 36 ISO currencies, Layer 0 TRAI DLT gate, spam & AutoPay PDN rejection, smart/user rules, recurring detection, exact i64 minor-unit money, triple-signal dedupe, UniFFI Kotlin/Swift bridge. No AI. -->
<!-- Keywords: upi expense tracker, sms parser rust, upi parser, bank sms parser india, gpay phonepe paytm parser, multi-currency sms parser, transaction dedupe, uniffi kotlin, paise money, offline expense tracker, trai dlt -->

<div align="center">
  <img src="assets/icon/app_icon.png" width="96" height="96" alt="kharcha-core logo">
  <h1>kharcha-core</h1>
  <p><strong>Deterministic Rust engine for SMS &amp; notification expense tracking. Text in, payment out.</strong></p>

  <a href="https://github.com/AkashPriyadarshii/kharcha-core/releases"><img src="https://img.shields.io/github/v/release/AkashPriyadarshii/kharcha-core?style=flat-square&color=0A6B4D&label=release" alt="Release"></a>
  <a href="https://github.com/AkashPriyadarshii/kharcha-core/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-0A6B4D?style=flat-square" alt="License"></a>
  <a href="https://github.com/AkashPriyadarshii/kharcha-core/actions"><img src="https://img.shields.io/badge/tests-507%20passing-0A6B4D?style=flat-square" alt="Tests"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-2024%20edition-0A6B4D?style=flat-square" alt="Rust"></a>
  <a href="https://crates.io/crates/kharcha-core"><img src="https://img.shields.io/crates/v/kharcha-core?style=flat-square&color=0A6B4D" alt="crates.io"></a>
  <a href="https://crates.io/crates/kharcha-core"><img src="https://img.shields.io/crates/d/kharcha-core?style=flat-square&color=0A6B4D" alt="downloads"></a>

  <p>by <a href="https://github.com/AkashPriyadarshii">Akash Priyadarshi</a></p>
  <p>
    <a href="#overview">Overview</a> ·
    <a href="#features">Features</a> ·
    <a href="#quickstart--cli">Quickstart</a> ·
    <a href="#measured-verification">Verification</a> ·
    <a href="#api-reference">API</a> ·
    <a href="#architecture">Architecture</a> ·
    <a href="#non-goals">Non-goals</a> ·
    <a href="docs/INTEGRATION.md">Integrate</a>
  </p>
</div>

---

## Overview

Every UPI payment in India arrives as unstructured text first — an SMS, a push notification, or an email receipt. `kharcha-core` consolidates parsing, spam filtering, categorization, exact money math, and cross-channel deduplication into a single deterministic Rust library exposed to Android/iOS via UniFFI.

- **One entry point.** `engine::parse(sms, sender, timestamp_ms)` handles SMS, app push notifications, and email bodies uniformly.
- **Exact money.** `i64` paise end to end; zero floating-point drift.
- **Mobile-first release profile.** Configured with `opt-level = "z"`, `lto = true`, `codegen-units = 1`, and `strip = true` for compact `.so` / staticlib mobile artifacts.

## Features

- **Modular Bank Registry (`src/banks/`):** Content-aware multi-parser dispatch across **187** commercial/PSU banks, payment banks, credit-card issuers, wallets, SFBs, regional/co-op banks, and global mobile-money rails (`big_banks`, `fintech_cards`, `regional_banks`, `global_banks`). Shared senders are never shadowed; exact-core matching prevents DLT substring spoofs (`VM-FEDEX-S`, `AD-BOBBLE-S`).
- **Multi-Currency Support (`src/currency.rs`):** Detects 36 ISO-4217 currencies and symbols (`₹`, `€`, `£`, `¥`, `$`, `AED`, `SGD`, `Ksh`, etc.), handles `0/2/3`-decimal `.000` traps (`IDR`/`VND`/`CLP` vs `KWD`/`BHD`/`OMR`), Swiss apostrophe and NBSP separators, leading-dot decimals, uppercase-only ISO collision guards, and FX pairs.
- **Layer 0 TRAI DLT Gate (`dlt.rs`):** Drops promotional `-P` headers before running regexes, allows `-T`/`-S`/`-G`, exposes `canonical_sender_key()`, `sender_trust_class_v2()`, `notification_source()` (24-package allowlist), and `contains_otp()`.
- **NPCI AutoPay PDN, Spam & BiDi Guard (`non_transaction.rs`):** Strips invisible zero-width/BiDi controls and normalizes Arabic-Indic/Persian digits before gating promos, OTPs, loan/voucher/EMI-conversion offers, IPO/ASBA holds, spend digests, cheque-returned alerts, and 24h-prior UPI AutoPay Pre-Debit Notifications while preserving executed debits and EMI bounce charges.
- **Structured Outcomes & Evidence Policy (`outcome.rs`):** `parse_outcome` and channel-aware `parse_outcome_v2` (`Sms`, `Notification`, `SharedText`, `Email`, `Manual`) return closed `kind` (`debit`/`credit`/`card_bill`/`upcoming`/`financial_unparsed`/`non_financial`), confidence score, review/info reason codes, card-bill extracts, and `EvidencePolicy` (`Off`, `RedactedOnly`, `Full`).
- **Unified User Rules & Smart Rules (`rules.rs`):** Priority-ordered `SmartRule` (`builtin_smart_rules()` b1–b10) and typed `UserRule` evaluation with `AND`/`OR` connectors, deterministic tie-breaking, and strict input caps.
- **Recurring Subscription Detection (`recurring.rs`):** Detects `Weekly`, `Monthly`, and `Yearly` merchant/amount cadences from transaction history.
- **Dedupe Authority (`dedupe.rs`):** Triple-signal cross-channel dedupe (UPI ref -> FNV-1a64 content hash -> ±300s window with ref backfill), soft-deleted resurrection blocking (`SkipDeleted`), and `check_capture_batch()`.
- **Exact Bill Split & Debt Simplification (`split.rs`):** Remainder-preserving `i64` paise splitting and offline debt settlement (self-settlement prevented).

## Quickstart & CLI

```bash
cargo add kharcha-core
```

```bash
git clone https://github.com/AkashPriyadarshii/kharcha-core
cd kharcha-core
cargo test
```

```bash
cargo run --bin demo -- "INR 340.00 debited from A/C **1234 to ZOMATO UPI:623829102812. Bal: INR 12,400.00"
```

```bash
cargo clippy --all-targets -- -D warnings
cargo build --release
```

## Measured Verification

All checks below are measured on `feat/v0.4-core` (**507 passed, 0 failed**, `cargo clippy --all-targets -- -D warnings` clean, `cargo fmt --check` clean, `python scripts/test_validators.py` 5/5 OK):

| Suite / Command | Result |
|---|---|
| `cargo test --quiet` | **507 passed, 0 failed** (lib + parity + notifications + v0.4 suites) |
| `cargo clippy --all-targets -- -D warnings` | **0 warnings (exit 0)** |
| `cargo fmt --check` | **exit 0** |
| `python scripts/test_validators.py` | **5 passed, 0 failed** |
| UniFFI surface (`src/ffi.rs`) | **31 `#[uniffi::export]` functions** |

## API Reference

All **31** functions below are exported via `uniffi` in [`src/ffi.rs`](src/ffi.rs). Money values are `i64` minor units (`paise` for INR); timestamps are epoch milliseconds. Full consumer guide: [docs/INTEGRATION.md](docs/INTEGRATION.md). Agent rules: [docs/AGENT-INTEGRATION.md](docs/AGENT-INTEGRATION.md).

| Group | Exports (`src/ffi.rs`) |
|---|---|
| Parsing & outcomes | `parse_capture`, `parse_captures`, `parse_capture_outcome`, `parse_capture_outcomes`, `parse_capture_outcome_v2`, `parse_amount`, `encode_inbox_line` |
| Currency & FX | `detect_currency`, `detect_fx_pair`, `minor_unit_decimals` |
| Sender trust & spam | `is_promotional_dlt_sender`, `is_known_bank_sender`, `sender_trust_class`, `sender_trust_class_v2`, `notification_source`, `contains_otp`, `is_spam` |
| Dedupe | `check_capture`, `check_capture_batch`, `dedupe_window_ms` |
| Rules & categorization | `categorize_merchant`, `normalize_merchant_text`, `apply_smart_rules`, `builtin_smart_rules`, `evaluate_user_rules` |
| Analytics, filter & split | `detect_recurring_subscriptions`, `apply_filter`, `split_bill`, `simplify_debts` |
| Caps | `max_body_bytes`, `max_batch_items` |

## Architecture

```text
src/
  lib.rs             — public API + uniffi scaffolding
  engine.rs          — parse(sms, sender, ts): Layer 0 gate, bank dispatch, batch API, content hash
  banks/             — modular 187-bank/rail registry (big_banks, fintech_cards, regional_banks, global_banks)
  currency.rs        — 36 ISO-4217 currencies, FX pair detection, .000/Swiss/NBSP minor-unit parsing
  dlt.rs             — TRAI DLT suffix gate, canonical_sender_key, trust classes, 24-pkg notification allowlist
  parser.rs          — UPI/bank SMS parser (linear-time `regex`, limit pre-masking, card-bill extractor)
  outcome.rs         — structured ParseOutcome, CaptureChannel, EvidencePolicy (Off/RedactedOnly/Full)
  non_transaction.rs — BiDi/zero-width normalizer, spam, OTP, promo, PDN, and edge-case rejections
  categorize.rs      — merchant normalization, placeholder guard, learned-beats-builtin categorization
  rules.rs           — SmartRule (b1–b10) + typed UserRule evaluator
  recurring.rs       — Weekly/Monthly/Yearly cadence detector
  dedupe.rs          — ref + hash + 300s window, SkipDeleted, check_capture_batch
  filter.rs          — in-memory transaction filter
  money.rs           — parse_amount -> i64 paise
  split.rs           — exact-paise bill split & debt simplification
  ffi.rs             — 31 uniffi exports (owned types + C5 caps)
  bin/demo.rs        — smoke CLI
tests/
  parity.rs, notifications.rs, k2_* — baseline & money-truth suites
  dedupe_v04.rs, user_rules_parity.rs, v04_* — v0.4 suites
bindings/kotlin/     — generated uniffi Kotlin bindings (regen on FFI changes)
docs/                — INTEGRATION.md (humans), AGENT-INTEGRATION.md (agents)
```

## Non-goals

- **No storage, clock, or network:** Pure functions only; callers own persistence, timestamps, and sync.
- **No AI / LLM runtime:** Deterministic regexes, typed rules, and integer arithmetic only.
- **No fraud scoring service:** Parsing text and sender trust classification are in scope; account blocking and risk UX belong in the host app.

## Security & Privacy

- **100% offline:** Zero network calls, telemetry, or external I/O.
- **Bounded input:** `engine::parse` enforces `MAX_BODY_BYTES` (16 KB) and `parse_batch` clamps `MAX_BATCH_ITEMS` to prevent OOM/ReDoS on hostile drains.
- **Panic safety:** Keeps `panic = "unwind"` in release builds so UniFFI catches Rust panics cleanly at the FFI boundary.

## Contributing

1. Read [CLAUDE.md](CLAUDE.md) and [AGENTS.md](AGENTS.md) before editing.
2. Keep core modules FFI-agnostic; expose new APIs through [`src/ffi.rs`](src/ffi.rs).
3. Run `cargo fmt`, `cargo test`, and `cargo clippy --all-targets -- -D warnings` before submitting a PR.

## License

MIT — see [LICENSE](LICENSE).

---

### Ecosystem

| Project | Tech | What it is |
|---|---|---|
| [**kharcha**](https://github.com/AkashPriyadarshii/kharcha) | Kotlin / Rust | Offline-first UPI & SMS expense tracker (Android + UniFFI core) |
| [**jev-curate**](https://github.com/AkashPriyadarshii/jev-curate) | Rust | Streaming Parquet/JSONL dataset sifter for TypeSafe Jev agents |
| [**jev-seo**](https://github.com/AkashPriyadarshii/jev-seo) | Rust | Free SEO/GEO audits plus MCP server for coding agents |
| [**jev-superpowers**](https://github.com/AkashPriyadarshii/jev-superpowers) | Markdown / Shell | Systematic dev framework for AI coding agents |
| [**fast-croniter**](https://github.com/AkashPriyadarshii/fast-croniter) | Python / Rust | Drop-in Rust replacement for Python's `croniter` (PyO3 `abi3` wheels) |
| [**ziggygrep**](https://github.com/AkashPriyadarshii/ziggygrep) | Zig | Fast literal `grep` replacement in pure Zig |
| [**tdlib-android**](https://github.com/AkashPriyadarshii/tdlib-android) | Kotlin / C++ | Precompiled TDLib for all 4 Android ABIs |

### Author

**Akash Priyadarshi** (Patna, Bihar, India) · [GitHub](https://github.com/AkashPriyadarshii) · [Portfolio](https://akashpriyadarshi.vercel.app) · [LinkedIn](https://linkedin.com/in/akashpriyadarshii) · [Resume](https://akashpriyadarshii.github.io/Resume/) · [Support](https://buymeacoffee.com/AkashPriyadarshi)
