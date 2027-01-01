# kharcha-core — State

> Update after every merged change. Single source of truth for where this crate stands.
>
> PUBLIC: https://github.com/AkashPriyadarshii/kharcha-core (MIT, `main`).

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:aec9ab16b2fbf9b6551ecbaeadafbf88f9baf92eacb8844b50108c3c3de80bbd -->

## Current status

- Adjacent EMI fee labels can confirm a debit when they omit a fee amount or repeat the same amount. A conflicting fee amount prevents the fallback from booking the debit.

- Hold handling recognises completed paid clauses in authorisation alerts. Prospective or negated paid wording still leaves the hold in place.

- Card bill amount labels reject bare numeric dates while still accepting anchored bare amounts.
- Evidence snippets are suppressed when secret context appears in either the original body or the normalized text.

## v0.3.0 Baseline & v1.0.7 Wave Core (MERGED on `main` at `b5ed7dd`)

- PR #2 (`fix/audit-high-med`), PR #3 (`fix/v107-core`), and PR #4 (`fix/release-v0.3.0-notes`) are all **MERGED** on `main` (`b5ed7dd`).
- **v0.3.0 released** with `kharcha_core-arm64-v8a.so`, `kharcha_core-x86_64.so`, and `kharcha_core.kt`.
- Crate `0.2.0 → 0.3.0`; `Cargo.lock` committed for reproducible `.so` builds. No `panic = "abort"` (would break UniFFI `catch_unwind`).
- C1 credited-to-biller direction fix · C2 `direction_ambiguous`/`reversal` staged info signals · C3 sender-trust booking gate (untrusted → `financial_unparsed`) · C4 BOB tagging + truncation/fragment signals + Airtel pair + failed-vs-reversed corpus · C5 FFI caps on all String/Vec exports · C6 lazy lowercase in promo guard · C7 additive `parse_capture_outcomes` batch FFI.
- Measured (local): `cargo test` **406 passed, 0 failed** (374 base + 32 new); clippy clean (see `scratch/wave-core-handoff.md` for the reviewer packet).
- **v0.4 local wave (`feat/v0.4-core`, uncommitted→local commit, no push)**: T1 dedupe authority (`dedupe_window_ms`, `SkipDeleted`, `check_capture_batch`), T2 unified user-rule engine (`evaluate_user_rules`, `builtin_smart_rules`), T3 channel model (`CaptureChannel`, `parse_capture_outcome_v2`, `notification_source`, `contains_otp`, `SenderTrust`), T4 evidence policy (`EvidencePolicy`, zero-width secret suppression), T5 edge tests, T6 perf hygiene (`timing_probes` 12/12), T7 docs sync; modular `src/banks/` registry (`big_banks`, `fintech_cards`, `regional_banks`, `global_banks` — 187 banks/rails, exact-core `resolve_bank_from_sender` replacing substring matching), `src/currency.rs` (36 ISO codes + `0/2/3`-decimal `.000` handling, Swiss `'`, NBSP, leading-dot, `uppercaseOnlyCodes`, `detect_currency_with_hint`, FFI exports), W1 BiDi/zero-width + Arabic/Persian digit normalizer, real SMS (`sms_dump.txt`) & export (`kharcha-export.{csv,json}`) fixes, and scouted non-txn traps.
- Measured (local, `feat/v0.4-core`): `cargo test --quiet` **507 passed, 0 failed** (`v0.3.0`: 411 → **+96 new tests**); `cargo clippy --all-targets -- -D warnings` exit 0; `cargo fmt --check` exit 0; `python scripts/test_validators.py` 5/5 OK.
- Pending app integration (not core): consumer wiring for v0.4 exports + `.so` / `.kt` rebuild + sync together. Pair-suppression dedupe hard-skip deferred pending corpus discriminator.
- **v0.4.1 wave (`feat/v0.4.1-ruletx-exports`, PR #6):** `Cargo.toml` / `Cargo.lock` bumped to `0.4.1`; `RuleField::{Category, Bank, Mask}` + `RuleTx::{category, bank, mask}` (incl. `bank eq ""` parity on `None`/blank); exported `canonical_sender_key` and `is_placeholder_merchant` in `src/ffi.rs` (33 `#[uniffi::export]` functions); `cargo test -j 2 --quiet` **514 passed, 0 failed**, clippy/fmt clean.

- Card bill due dates retain commas inside month-first dates such as August 25, 2026. Other clause separators still stop date extraction.

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:ea407a14f042a1bda8ad5831194ad5b7e7c0d86cdead4b72bca95cd98bc8cbec -->

Bill headers can accompany a settled charge. Future payment wording such as “will be charged” still prevents booking. Standalone card bill notices with labels such as “payment due” or “minimum payable” reach bill extraction without booking a debit.

First debit notices are classified as upcoming and do not produce a payment.

Card bill extraction keeps the due date when a separate sentence starts with “Statement date.” A comma followed by “statement date” can still label the preceding date.

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:dbd0b9f75e053c76fb6ba6eabc35fe176b1d28b074326083666e84a0c211d496 -->

- Beneficiary account or name details no longer block incoming credits; send-side delivery reports with “credited to the beneficiary” still reject.

- Unbooked captures recognize currency markers before or after an amount. Bare numbers do not trigger `financial_unparsed`.

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:321820f6571e7f13ce1bbfa4af27bcb1b5fcbe9ea102bfc37e1930ae7bd3f9cc -->

**v0.3.0 crate (Cargo.toml), released on `main` (`b5ed7dd`, PRs #2/#3/#4 merged; artifacts: `kharcha_core-arm64-v8a.so`, `kharcha_core-x86_64.so`, `kharcha_core.kt`).** `edition = "2024"`, `[profile.release]` tuned for mobile UniFFI (`opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `overflow-checks = true`). Direct deps: `regex` 1, `uniffi` 0.33.0 (Kotlin/Swift bridge); `proptest` 1.12 dev-only. `overflow-checks = true` is set in `[profile.release]` (K4 partial). Measured `cargo test` (2026-12-10, local, historical v0.2.0 baseline): **258 passed, 0 failed** (superseded by 406 on v0.3.0). FFI exports: **20** (`#[uniffi::export]` in `src/ffi.rs`; +2 over v0.2.0's 18). Clippy/fmt clean at last verification.

Contextual amount fallback skips bill figures using their original message offsets and can still select a later unprefixed amount. The parity corpus covers both cases.

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:3b3d3abfb0da291b903bac1d24168f4a7acbaa873c05f18ef2ae9ebcbc6224de -->

Release workflow change in this checkout: release notes are selected by tag, with a missing section stopping publication before branch tagging.

<!-- /coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:5077e9b070d140bf1dd4dd81358e928322211720c105bb0049ee973e814af131 -->

Card bill extraction tries the card-group scope first per field (total, minimum, due date, account mask, and issuer), and any missing field falls back independently to the non-card-excluded text. Fallback skips known non-card bill groups, excludes funding-instruction banks from issuer selection, and still recognizes the sender when the bill does not name an issuer.

New in v0.2.0 (landed earlier):

<!-- /coderabbit-ai-generated:v1 -->
- `src/dlt.rs`: Layer 0 TRAI DLT gate (`-P` promotional dropped; `-T`, `-S`, `-G` allowed) + `is_known_bank_sender`
- `src/rules.rs`: priority-ordered smart rules engine (`Contains`, `StartsWith`, `Exact`)
- `src/recurring.rs`: Weekly/Monthly/Yearly subscription cadence detector
- `src/non_transaction.rs`: NPCI 24h-prior UPI AutoPay Pre-Debit Notification (PDN) & mandate lifecycle guard

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:149b087e47bf6af6a97535e7d41bba5bf0725d45ab38b87e12f7cbcf6d42ddfa -->

Working-tree update: parity corpus covers own-account transfer classification, direction, notes, and mask boundaries.

The parity corpus also checks anchored card-bill total extraction and that neither parser entrypoint books the notice.

<!-- /coderabbit-ai-generated:v1 -->

Recent landed work (local, measured):
- **K1 regex migration (complete):** `fancy-regex` removed; `regex = "1"` (lock 1.13.2). Lookaround rewrites in parser keep corpus behavior; `tests/timing_probes.rs` added.
- **K2-1 money-truth:** exact paise/money-truth hardening in parser/engine paths (landed in working history).
- **K2-trust:** `sender_trust_class` FFI export added for consumer DLT/booking trust decisions; Kotlin consumer uses it for booking gate.
- **K4 partial:** `proptest` suite added, release `overflow-checks = true`, dead `aho-corasick` dependency removed.
- **K2-1b money-truth bypass fixes (landed, `ad62643`):** G8 could-not-debited forms, G9 prospective refunds, MED outstanding-spend.
- **K2-1c bypass fixes (landed, wave 3):** challenger-2 variants — EMI-bounce curly/broadened negated-debit forms, prospective-refund shall/expected-shortly, failed-debit charge booking, bill-header spend markers; 18 new tests (`tests/k2_1c_bypasses.rs`), cargo suite then 231 (historical at wave 3; superseded by k2-1d below).
- **K2-1d bypass fixes (landed):** bill-amount prefix HIGH wrong-amount fix, MED-1 penalty/fee gate, residual bill-header spend, pre-anchor fallback + documented synthetic-only residuals; challenger R3 PASS 38 probes; 22 new tests (`tests/k2_1d_bypasses.rs`), cargo suite now 253.
- **K4 CI remainder (landed, `ad62643`):** unconditional cargo test/clippy/fmt/audit CI, 16 KB ELF gate, hash-sync gate, NDK r28 pin. Release workflow requests r28b.
- **cargo-fuzz scaffold (landed, `d5895c1`):** standalone `fuzz/` crate (`parse_capture` target + seed corpus) + Linux nightly CI. Compiles and runs locally under WSL Ubuntu: cargo-fuzz regression PASS (nightly 1.102, clang 21, cargo-fuzz 0.13.2, `CARGO_BUILD_JOBS=2`, corpus replay exit 0, cov 8692; `.wslconfig` 2 GB/2 CPU/1 GB swap written, applies on next restart); GitHub `ubuntu-latest` nightly job still unverified until owner-approved push; not part of the local 253-test count.

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:4bbe6f946da0ba9d3ab62581dfe591cfbf60879b18576c3803367d09b7830625 -->

Working tree: the failed EMI exception requires a completed debit in the fee clause. Future fee notices remain unbooked.

Working tree: directional own-account transfer notes require explicit, unambiguous source and destination account references.

Own-account transfer detection now checks ownership at the masked destination account or requires explicit self transfer wording.

<!-- /coderabbit-ai-generated:v1 -->

Pending (not claimed landed): fuzz CI proof (above); rebuild/sync consumer `.so` + regenerated Kotlin bindings as needed per v0.4 FFI/behavior change; final device loop on user go. (Consumer ships DB v7; `ParseOutcome`/K2-2 and `extract_card_bill` have landed in `kharcha-core`.)

Better-than-parents bets shipped:
- `engine::parse(sms, sender, ts)` — single entry, sender-aware dispatch shape
  (generic backend today), `parse_batch()` for backlog drains
- triple-signal dedupe: ref gate → content-hash gate (FNV-1a64, footer-proof,
  unlike raw-body hashing) → 300s window with ref backfill
- i64 paise end to end (both parents float at the edge)

## Completed

- [x] md skeleton (AGENTS/CLAUDE/STATE/CHANGELOG/README)
- [x] money, split, categorize, filter (Dart parity, incl. `2.345→235`)
- [x] non_transaction + parser (full upi_parser.dart port)
- [x] dedupe (insertCaptured rules + hash signal)
- [x] parity corpus (35 rows, all green) + demo CLI
- [x] clippy clean
- [x] dual-audit round 2 fixed (batch cap, i64::MIN panics, slice guards, doc truth)
- [x] release pipeline (workflow + consumer docs + v0.1.0 tag)

## Next up (needs "go" per slice)

1. **Structured `ParseOutcome`/K2-2 + card-bill extraction (core landed)** — `parse_outcome` (`src/outcome.rs`) and `extract_card_bill` (`src/parser.rs`) are landed in `kharcha-core` (`tests/k2_2_outcomes.rs`, `tests/k2_2_card_bill.rs`).
2. **DB v7 + consumer card-bill wiring (native B)** — superseded: consumer ships DB v7.
3. **cargo-fuzz CI proof** — first GitHub `ubuntu-latest` CI run after owner-approved push (scaffold landed; WSL Ubuntu local cargo-fuzz regression PASS — nightly 1.102, clang 21, cargo-fuzz 0.13.2, `CARGO_BUILD_JOBS=2`, corpus replay exit 0, cov 8692; `.wslconfig` 2 GB/2 CPU/1 GB swap written, applies on next restart; CI still unverified until push).
4. **FFI/bindings discipline** — after any FFI shape change: rebuild `.so` (arm64 + x86_64 as needed), regenerate Kotlin bindings with uniffi-bindgen 0.33.0, copy pair into kharcha module together. kharcha-core is a vendored sibling repo (hash-sync gated), not a git submodule.
5. v1.x: bank backends behind `engine::parse` (specific-first dispatch, written fresh).
6. Corpus growth: harvest harder SMS samples from kharcha test dir + field captures.

Direction locked (owner): Flutter/Dart is being removed. Consumers are
Kotlin (uniffi/JNI) + Rust only. `docs/INTEGRATION.md` (human) +
`docs/AGENT-INTEGRATION.md` (agent) define how to apply this core.

## Independent audit (2026-09-16) — all 16 fixed

Subagent audit found 5 critical / 7 major / 4 minor; all fixed, 55 tests green at the time:
- split count clamp (10k, FFI OOM), punct-class `[[` typo, money 2^63 `>=`,
  VPA UTF-16 units, dedupe truncated-seconds drift
- sender dropped from content hash (cross-channel gate now real), ref lowercased
- parity rows added: balance/mask/bank/review, Dart-quirk pins, non-ASCII pins
- wallet/category enrichment documented as caller-owned; ffi nesting proven by test
- CLAUDE/README synced (uniffi dep, `(?i:)`+mechanical classes, corpus policy)

## Web research (2026-09-16) — Miss 1 fixed

UPI Number / mobile@handle is the dominant P2P format and Dart sends it to
Unknown. Fixed (owner-approved deliberate improvement over Dart): 8–10 digit
merchant names kept, 1–7 / 11+ still blocked — in both the recipient/fallback
lookahead and GENERIC_NAME_RE. 56 tests green, no regressions.
Watchlist (no code): Tap & Pay vocab (verbless formats unseen — collect samples
first). v1.x: multi-currency amounts (AED/SGD…), UPI Lite top-up transfer-type.

## Premortem (2026-09-16) — 3 fixes + accepted risks

- `voucher` voids a message (cashback-voucher promos faked income) — fixed + rows
- `reversed|reversal` are money-in (ATM reversals were dropped) — fixed + row
- 16 KB input cap in `engine::parse` (FFI paste-attack spins regex) — fixed + row
- Accepted: dual-SIM sender prefixes (v1.x sender normalization), salary→Unknown
  merchant (income still correct), multi-txn SMS takes first amount, holds
  ("blocked Rs 500") skipped until the debit SMS, fraud detection out of scope,
  transliterated merchants → Unknown (pinned). Pure functions — thread-safe.

<!-- coderabbit-ai-generated:v1 -->

<!-- coderabbit-ai-generated-section:v1:682b3bad6bfce9f8b7560009a298f46cd3b3544a95e50dba326ef414297e7b98 -->

## EMI bounce fee parsing

The parser requires the fee label, settled verb, and amount to appear in one clause, in either verb/label order, and does not mix fee details across unrelated clauses (`tests/parity.rs:272-280`). It ignores the failed EMI clause while retaining fallbacks for unlabeled completed debits (including `"has now been debited"`) and adjacent settled fee-label sentences whose stated amount (prefix or trailing currency) matches the debit. The fallback requires completed wording that directly links the selected amount to the debit, so wording like “will be debited” does not book a fee.

<!-- /coderabbit-ai-generated:v1 -->
