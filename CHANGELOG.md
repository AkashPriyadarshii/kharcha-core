# Changelog

Discipline: dated section per tag BEFORE tagging. The release workflow fails
the build when `Cargo.toml` version and tag disagree.

## v0.4.1 — 2027-01-01

- **User-rule parity (`src/rules.rs`):** Added `RuleField::{Category, Bank, Mask}` and `RuleTx::{category: String, bank: Option<String>, mask: Option<String>}` so Android consumers can replace duplicate Kotlin rule evaluation (`RuleEngineNative.kt`). Preserves `bank eq ""` matching `None` and whitespace-only values; `Neq`, `Contains`, and `StartsWith` return `false` on `None`.
- **UniFFI exports (`src/ffi.rs`):** Exported `canonical_sender_key(sender: String) -> String` and `is_placeholder_merchant(merchant: String) -> bool` with `text_ok` size guards (fail-closed `""` / `false` on oversized input). Extended `evaluate_user_rules` `text_ok` guards to `tx.category`, `tx.bank`, and `tx.mask`.
- **Tests (`tests/user_rules_parity.rs`, `src/ffi.rs`):** Added `Category`/`Bank`/`Mask` matching, `None` negative cases, `bank eq ""` parity, invalid-op/value guards, and FFI oversize checks.
- **Verification snapshot (2027-01-01):** `cargo test -j 2 --quiet` **514 passed, 0 failed**; `cargo clippy -j 2 --all-targets -- -D warnings` clean; `cargo fmt --check` clean; **33 `#[uniffi::export]` functions**.

## v0.4.0 — 2027-01-01

- **Modular bank registry (`src/banks/`):** content-aware multi-parser dispatch across **187** commercial/PSU banks, payment banks, credit-card issuers, wallets, SFBs, regional/co-op banks, and global mobile-money rails (`big_banks`, `fintech_cards`, `regional_banks`, `global_banks`). Exact-core `resolve_bank_from_sender` replaces substring matching (eliminates `FEDEX`/`BOBBLE`/`KBANK->Kotak` spoofs).
- **Multi-currency support (`src/currency.rs` + `src/ffi.rs`):** 36 ISO-4217 currencies and symbols, `0/2/3`-decimal `.000` handling (`IDR`/`VND`/`CLP` vs `KWD`/`BHD`/`OMR`), Swiss apostrophe and NBSP separators, leading-dot decimals, uppercase-only ISO collision guards, `detect_currency_with_hint`, and FFI exports (`detect_currency`, `detect_fx_pair`, `minor_unit_decimals`).
- **v0.4 core wave (T1–T7):**
  - Dedupe authority (`src/dedupe.rs`): `dedupe_window_ms()`, `CaptureDecision::SkipDeleted`, and `check_capture_batch()`.
  - Unified user-rule engine (`src/rules.rs`): `builtin_smart_rules()` (`b1`–`b10`) and typed `UserRule` / `evaluate_user_rules()`.
  - Channel model & evidence policy (`src/outcome.rs`, `src/dlt.rs`): `CaptureChannel`, `parse_capture_outcome_v2()`, `EvidencePolicy` (`Off`, `RedactedOnly`, `Full`), `SenderTrust`, `notification_source()` (24-package allowlist), `contains_otp()`, and `canonical_sender_key()`.
  - Categorization guard (`src/categorize.rs`): `is_placeholder_merchant()`.
- **BiDi, spam & real-world SMS hardening:** zero-width/BiDi & Arabic-Indic/Persian digit normalizer (`src/non_transaction.rs`), `BOBSMS` `Dr.`, `AX-AIRBNK-S` threshold notice, `TX-SWIGGY-S` refund ref notice, biller confirmation non-income guards, `Rs:` colon separator, `A/c XX XX 1234` spaced mask, `Avl Limit` pre-masking, `postpaid` guard, `with` trailing strip, `Avoid charges`, `Bank Account XXX`, `Mrs.` honorific, `AD-ATMSBI-S` terminal ID/txn ref, `AD-SBYONO-S` `ac`/`dt` stop-tokens, and `Cash Points`/`Welcome Bonus`/`can be credited`/`recharged!` traps.
- **Release verification snapshot (2027-01-01):** `cargo test --quiet` **507 passed, 0 failed**; `cargo clippy --all-targets -- -D warnings` clean; `cargo fmt --check` clean; `python scripts/test_validators.py` 5/5 OK; **31 `#[uniffi::export]` functions**.

## v0.3.0 — 2027-01-01

- **K1 regex migration (complete):** replaced `fancy-regex` with `regex = "1"` (lock 1.13.2). Rewrote lookaround-dependent parser patterns to linear-time `regex` equivalents while preserving corpus behavior; added `tests/timing_probes.rs` adversarial probes. No FFI shape change.
- **K2-1 money-truth (landed):** tightened money/amount parsing and truthfulness paths (exact paise handling) with regression coverage.
- **K2-1b bypass fixes (landed):** G8 could-not-debited forms, G9 prospective refunds, MED outstanding-spend money-truth bypass fixes, with corpus/regression coverage.
- **K2-1c bypass fixes (landed):** challenger-2 bypass variants fixed — EMI-bounce curly/broadened negated-debit forms, prospective-refund shall/expected-shortly, failed-debit charge booking, bill-header spend markers; 18 new tests (`tests/k2_1c_bypasses.rs`).
- **K2-1d bypass fixes (landed):** bill-amount prefix HIGH wrong-amount fix, MED-1 penalty/fee gate, residual bill-header spend, pre-anchor fallback + documented synthetic-only residuals; challenger R3 PASS 38 probes; 22 new tests (`tests/k2_1d_bypasses.rs`).
- **K2-trust (landed):** added `sender_trust_class` FFI export (`dlt` trust classification) so consumers can gate booking/ingest decisions using core trust semantics.
- **K4 partial (landed):** added `proptest` property suite, enabled `[profile.release] overflow-checks = true`, switched `is_known_bank_sender` to exact registered-code matching (replacing Aho-Corasick substring matching), and removed the now-dead `aho-corasick` dependency.
- **K4 CI gates (landed):** unconditional cargo test/clippy/fmt/audit CI, 16 KB ELF gate, hash-sync gate, NDK r28 pin.
- **cargo-fuzz scaffold (landed):** standalone `fuzz/` crate (`parse_capture` target + seed corpus) + Linux nightly CI; compiles and runs locally under WSL Ubuntu — cargo-fuzz regression PASS (nightly 1.102, clang 21, cargo-fuzz 0.13.2, `CARGO_BUILD_JOBS=2`, corpus replay exit 0, cov 8692; `.wslconfig` 2 GB/2 CPU/1 GB swap written, applies on next restart); GitHub `ubuntu-latest` nightly CI proof still pending owner-approved push (CI unverified until push, not claimed green).
- Verification snapshot (2026-12-10, local): `cargo test` 253 passed, 0 failed (incl. 22 K2-1d tests, 18 K2-1c tests); 18 `#[uniffi::export]` functions.
- **v1.0.7 Wave Core (landed, branch `fix/v107-core`):** crate `0.2.0 → 0.3.0`, `Cargo.lock` committed (no `panic = "abort"` — UniFFI `catch_unwind` needs unwind). C1 credited-to-merchant/biller no longer books income (refund wording vetoed, genuine refunds still credit); C2 `direction_ambiguous`/`reversal` staged as info reasons (no new kind); C3 sender-trust booking gate (non-blank untrusted never books → `financial_unparsed`); C4 BOB balance-tagging fixes + `balance_fragment_suspect`, Bihar `merchant_truncated_suspect`, completed Airtel pair, failed-vs-reversed expansion; C5 all FFI String/Vec inputs capped (16 KB / 10k, fail-closed); C6 allocation-free promo-guard scans; C7 additive `parse_capture_outcomes` batch FFI (`parse_captures` deprecated in comment). 31 new tests in `tests/v107_core_wave.rs` (+1 engine unit test).
- **Audit hardening slice (2027-01-01, PR #2):** fixed a false-booking class where currency-bearing conditional reward/fee-reversal marketing (`100% cashback up to Rs 100…`, `Earn Rs 50 cashback when…`, `Spend ₹2,00,000… fee reversed`) was booked as debit/credit; new `tests/spam_currency_pack.rs` (26 promos × `-P` + brand senders + pay-₹1 offers + genuine-payment guard). Hardened `recurring` (no guarded unwrap, truncation-safe count), `split` (no `a → a` self-settlement), parser ref-window arithmetic and inbox JSONL U+2028/U+2029 escaping. `verify_so_sync.py` now also hashes Kotlin bindings; docs/FFI/export-count truth pass.
- Release verification snapshot (2027-01-01): `cargo test` **411 passed / 0 failed** across 18 binaries; `clippy --all-targets -D warnings`, `fmt --check`, Python validators and CI fmt/clippy/test/validator/fuzz-replay/cargo-audit all green; **20 `#[uniffi::export]` functions**.

## v0.2.0 — 2026-12-05

v0.2.0 release (94 tests, Rust 2024 edition):
- Layer 0 DLT Sender-ID Gate (`dlt.rs`): drops TRAI DLT promotional (`-P`) SMS headers before heavy regexes while allowing `-T` (Transactional), `-S` (Service), and `-G` (Government) headers, plus `aho-corasick` bank/UPI sender recognition (`is_known_bank_sender`) covering Indian & global bank DLT codes.
- NPCI UPI AutoPay Pre-Debit Guard (`non_transaction.rs`): rejects pre-debit / upcoming mandate alerts (`pre-debit`, `upcoming auto-pay`, `scheduled to be debited`, `due to be debited`) while keeping executed AutoPay debits.
- Mobile Release Profile (`Cargo.toml`): `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true` for compact Android/iOS UniFFI binaries.
- Smart Rules Engine (`rules.rs`): priority-ordered condition -> action rules (`Contains`, `StartsWith`, `Exact`) for auto-categorization and merchant normalization.
- Recurring Subscription Detection (`recurring.rs`): detects Weekly, Monthly, and Yearly merchant/amount cadences.
- Dependencies & Edition: bumped `edition = "2024"`, `fancy-regex = "0.21.0"`, `uniffi = "0.33.0"`, and added `aho-corasick = "1.1"`.

## v0.1.3 — 2026-10-08

UPI app push notification parser hardening & allowlist upgrade (77 tests):
- Push parser: incoming sender prioritized before merchant recipient for income credits (fixes bank name misidentification on GPay/PhonePe).
- Account masks: added support for bullet (`••••1234`), asterisk (`**1234`), dash (`- 1234`), and `XX1234` masks while preserving bare accounts.
- Gamification & promo rejection: strict filter drops scratch cards, mystery rewards, spin the wheel, cash back claim prompts, payment collect requests, autopay mandate reminders, and order delivery updates.
- Corpus: added 14 new real-world test cases covering GPay, PhonePe, Paytm, CRED, Super.money, Navi, genuine cashback credits, and promo rejections.

## v0.1.2 — 2026-09-20

Deterministic fixes + max-best regex follow-up (76 tests, filter/mandate/corpus + docs sync).

## v0.1.1 — 2026-09-20

Deterministic fixes + max-best regex (76 tests):

- BigBasket WhatsApp promo guard: `engine::parse` sender-aware (WhatsApp/Telegram + credited+wallet without anchor → null), no merchant hardcode.
- Money: exact i64 paise (no f64), filter hoist + lazy amount, hash no-alloc, `replace_all` guard.
- Regex: BAL_RE + bank list + UTR RRN, mandate scoping, bare-ref char-boundary window, 5 P1 parity rows.

## v0.1.1 — 2026-09-20 (notifications)

UPI app push-notification parsing (the other half of India's payment text):

- Parser: `credited by <name>` income payees, VPA handles with underscores
  (`jio_recharge@ybl`), wallet-brand merchants ("credited to your Paytm wallet"
  → Paytm), refund lookahead extended for "processed/completed" tails.
- Corpus: `tests/notifications.rs` — 40 rows across GPay, PhonePe, Paytm,
  Amazon Pay UPI, BHIM, CRED; wallet-balance extraction, ref capture,
  promo/order-tracking rejection.
- Dedupe: cross-channel contract tests (push+SMS same ref → one record;
  ref-less redelivery → hash gate).

## v0.1.0 — 2026-09-16 (first public release, MIT)

Robustness hardening (audit backports from kharcha app tree):

- Dedupe: case-insensitive ref gate, window-bound content-hash gate with ref
  backfill (far-apart ref-less repeats stay real payments).
- Spam: voucher voids only in promo context; real voucher spends parse.
- Parser: `MAX_INPUT_BYTES` (16 KB) guards direct callers, not just engine.
- FFI: `parse_captures` routes via `engine::parse_batch` (single cap authority).

- Unified engine: `parse(sms, sender, ts)` + `parse_batch` + deterministic
  content hash (sender-excluded, footer-proof).
- Full Dart-core port: UPI parser, spam rejection, categorizer, filter,
  money (i64 paise), bill splitter.
- Triple-signal dedupe: ref gate → hash gate → 300s window with ref backfill.
- uniffi Kotlin bridge (`ffi.rs`): 10 fns, 7 records, 1 enum + generated `.kt`.
- Deliberate improvements over Dart: numeric payees kept, voucher promos
  voided, reversals as income, 16 KB input cap, 10k batch/split guards.
- 59 tests green, clippy `-D warnings` clean, two independent audits fixed.
- Published to crates.io (`cargo add kharcha-core`) alongside the GitHub release.
