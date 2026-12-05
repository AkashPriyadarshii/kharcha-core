<!-- Title: kharcha-core — deterministic Rust engine for UPI expense tracking -->

**Support:** fuel the next build — [![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-ffdd00?style=for-the-badge&logo=buy-me-a-coffee&logoColor=black)](https://buymeacoffee.com/AkashPriyadarshi)

<!-- Description: Rule-based Rust core that turns UPI/SMS/notification text into structured payments. Layer 0 TRAI DLT gate, spam & AutoPay PDN rejection, smart rules, recurring detection, exact i64 paise money, triple-signal dedupe, UniFFI Kotlin/Swift bridge. No AI. -->
<!-- Keywords: upi expense tracker, sms parser rust, upi parser, bank sms parser india, gpay phonepe paytm parser, transaction dedupe, uniffi kotlin, paise money, offline expense tracker, trai dlt -->

<div align="center">
  <img src="assets/icon/app_icon.png" width="96" height="96" alt="kharcha-core logo">
  <h1>kharcha-core</h1>
  <p><strong>Deterministic Rust engine for UPI expense tracking. Text in, payment out.</strong></p>

  <a href="https://github.com/AkashPriyadarshii/kharcha-core/releases"><img src="https://img.shields.io/badge/version-0.2.0-0A6B4D?style=flat-square" alt="Version"></a>
  <a href="https://github.com/AkashPriyadarshii/kharcha-core/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-0A6B4D?style=flat-square" alt="License"></a>
  <a href="https://github.com/AkashPriyadarshii/kharcha-core/actions"><img src="https://img.shields.io/badge/tests-94%20passing-0A6B4D?style=flat-square" alt="Tests"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-2024%20edition-0A6B4D?style=flat-square" alt="Rust"></a>
  <a href="https://crates.io/crates/kharcha-core"><img src="https://img.shields.io/crates/v/kharcha-core?style=flat-square&color=0A6B4D" alt="crates.io"></a>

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

[![crates.io](https://img.shields.io/crates/v/kharcha-core?style=flat-square)](https://crates.io/crates/kharcha-core) [![downloads](https://img.shields.io/crates/d/kharcha-core?style=flat-square)](https://crates.io/crates/kharcha-core) [![release](https://img.shields.io/github/v/release/AkashPriyadarshii/kharcha-core?style=flat-square&label=release)](https://github.com/AkashPriyadarshii/kharcha-core/releases)

---

## Overview

Every UPI payment in India arrives as unstructured text first — an SMS, a push notification, or an email receipt. `kharcha-core` consolidates parsing, spam filtering, categorization, exact money math, and cross-channel deduplication into a single deterministic Rust library exposed to Android/iOS via UniFFI.

- **One entry point.** `engine::parse(sms, sender, timestamp_ms)` handles SMS, app push notifications, and email bodies uniformly.
- **Exact money.** `i64` paise end to end; zero floating-point drift.
- **Mobile-first release profile.** Configured with `opt-level = "z"`, `lto = true`, `codegen-units = 1`, and `strip = true` for compact `.so` / staticlib mobile artifacts.

## Features

- **Layer 0 TRAI DLT Gate (`dlt.rs`):** Drops promotional `-P` headers (e.g. `AD-MYNTRA-P`, `XY-BRAND-P`) before running regexes, while allowing `-T` (Transactional), `-S` (Service), and `-G` (Government) headers. Includes `aho-corasick` bank/UPI sender recognition (`is_known_bank_sender`) across Indian and global bank DLT codes.
- **NPCI AutoPay PDN & Spam Guard (`non_transaction.rs`):** Rejects recharge prompts, OTPs, loan/voucher promos, collect requests, failures, and 24h-prior UPI AutoPay Pre-Debit Notifications (`pre-debit`, `is scheduled on`, `upcoming auto-pay`, `scheduled to be debited`, `mandate paused`/`revoked`) while keeping executed AutoPay debits intact.
- **Smart Rules Engine (`rules.rs`):** Priority-ordered condition-to-action rules (`Contains`, `StartsWith`, `Exact`) for deterministic merchant normalization and auto-categorization.
- **Recurring Subscription Detection (`recurring.rs`):** Detects `Weekly`, `Monthly`, and `Yearly` merchant/amount cadences from transaction history.
- **Triple-Signal Dedupe (`dedupe.rs`):** Deduplicates across SMS and push channels via UPI ref gate -> FNV-1a64 content-hash gate (sender-excluded, footer-proof) -> 300s time window with ref backfill.
- **Exact Bill Split & Debt Simplification (`split.rs`):** Remainder-preserving `i64` paise splitting and offline debt settlement.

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

All checks below are measured directly on the current `v0.2.0` tree (`94 passed, 0 failed`, `cargo clippy --all-targets -- -D warnings` clean):

| Suite / Command | Scope | Result | Measured Time |
|---|---|---|---|
| `cargo test` (unit) | `src/lib.rs` (all core modules + FFI) | 34 passed, 0 failed | 0.32s |
| `cargo test --test notifications` | GPay, PhonePe, Paytm, Amazon Pay, BHIM, CRED | 16 passed, 0 failed | 0.23s |
| `cargo test --test parity` | Bank SMS, DLT, AutoPay, UPI Lite/Circle corpus | 44 passed, 0 failed | 0.20s |
| `cargo test --release` | Full 94-test suite with `opt-level = "z"`, `lto = true` | 94 passed, 0 failed | 0.19s total (0.07s unit, 0.06s notif, 0.06s parity) |
| `cargo clippy --all-targets -- -D warnings` | All targets & tests | 0 warnings | — |

## API Reference

All functions below are exported via `uniffi` in [`src/ffi.rs`](src/ffi.rs). Money values are `i64` paise; timestamps are epoch milliseconds. Full consumer guide: [docs/INTEGRATION.md](docs/INTEGRATION.md). Agent rules: [docs/AGENT-INTEGRATION.md](docs/AGENT-INTEGRATION.md).

| Export (`ffi.rs`) | Purpose |
|---|---|
| `parse_capture(sms_body, sender, timestamp_ms)` | Parse a single SMS/notification into `Option<ParsedTransaction>` |
| `parse_captures(items)` | Batch drain clamped at `max_batch_items()` |
| `check_capture(candidate_ref, amount_paise, is_income, txn_ms, candidate_hash, existing)` | Triple-signal dedupe decision (`CaptureDecision`) |
| `is_promotional_dlt_sender(sender)` | Layer 0 TRAI DLT `-P` header check |
| `is_known_bank_sender(sender)` | Bank & UPI DLT sender-ID recognition |
| `is_spam(text)` | Non-transaction / PDN / promo filter |
| `parse_amount(text)` | Extract `Option<i64>` paise amount |
| `categorize_merchant(merchant, rules)` | Learned-beats-builtin category lookup |
| `normalize_merchant_text(raw)` | Clean VPA handles and noisy merchant strings |
| `apply_smart_rules(merchant, rules)` | Priority-ordered `SmartRule` evaluation |
| `detect_recurring_subscriptions(txns)` | Detect Weekly/Monthly/Yearly subscriptions |
| `apply_filter(f, rows)` | In-memory `TransactionFilter` query |
| `split_bill(total_paise, count)` | Exact paise split across `count` people |
| `simplify_debts(balances)` | Minimal settlement transfers from net balances |
| `encode_inbox_line(package, text, seen_at)` | Encode notification inbox capture line |
| `max_body_bytes()` / `max_batch_items()` | Expose engine safety caps (`16 KB` body cap, batch cap) |

## Architecture

```text
src/
  lib.rs             — public API + uniffi scaffolding
  engine.rs          — parse(sms, sender, ts): Layer 0 DLT gate, batch API, content hash
  dlt.rs             — TRAI DLT suffix gate (-P reject; -T/-S/-G allow) + bank sender lookup
  parser.rs          — UPI/bank SMS parser (fancy-regex lookahead)
  non_transaction.rs — spam, OTP, promo, collect, and AutoPay PDN rejection
  categorize.rs      — merchant normalization + learned-beats-builtin category match
  rules.rs           — priority-ordered smart rules engine
  recurring.rs       — Weekly/Monthly/Yearly cadence detector
  dedupe.rs          — ref gate + hash gate + 300s window with ref backfill
  filter.rs          — in-memory transaction filter
  money.rs           — parse_amount -> i64 paise
  split.rs           — exact-paise bill split & debt simplification
  ffi.rs             — uniffi surface (owned types only)
  bin/demo.rs        — smoke CLI
tests/
  parity.rs          — 44 bank SMS & edge-case parity tests
  notifications.rs   — 16 UPI app push notification tests
bindings/kotlin/     — generated uniffi Kotlin bindings (never hand-edited)
docs/                — INTEGRATION.md (humans), AGENT-INTEGRATION.md (agents)
```

## Non-goals

- **No per-bank fleet (v1.x):** Generic parser + DLT bank enrichment cover common formats without maintaining 190 separate bank parsers.
- **No storage, clock, or network:** Pure functions only; callers own persistence, timestamps, and sync.
- **No AI:** Deterministic regexes, `aho-corasick`, and rule maps only.
- **No fraud detection:** Parsing text is this crate's scope; safety checks belong in the host app.
- **No multi-currency amounts yet:** Reads `₹`/`Rs`/`INR`; foreign-currency-only SMS return `None`.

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

- [kharcha](https://github.com/AkashPriyadarshii/kharcha) — India-first UPI expense tracker for Android (Kotlin + Jetpack Compose)
- [jev-curate](https://github.com/AkashPriyadarshii/jev-curate) — High-throughput synthetic & pretraining dataset sifter in Rust
- [jev-seo](https://github.com/AkashPriyadarshii/jev-seo) — Rust SEO & GEO audit toolkit + 15-tool MCP server
- [tdlib-android](https://github.com/AkashPriyadarshii/tdlib-android) — Precompiled TDLib AARs for all 4 Android ABIs + Kotlin Coroutines wrapper
- [rustygrep](https://github.com/AkashPriyadarshii/rustygrep) — LLM-oriented grep CLI + stdio MCP server built on ripgrep crates

### Author

**Akash Priyadarshi** (Patna, Bihar, India) · [GitHub](https://github.com/AkashPriyadarshii) · [Portfolio](https://akashpriyadarshi.vercel.app) · [LinkedIn](https://linkedin.com/in/akashpriyadarshii) · [Resume](https://akashpriyadarshii.github.io/Resume/)
