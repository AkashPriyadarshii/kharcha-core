# kharcha-core Contract

Port of kharcha's deterministic core (Dart `lib/core/*` + `GenericUpiParser.kt` + `insertCaptured` dedupe) to Rust. Reference: `../kharcha`. No third-party parser code or references in this repo.

## Hard blocks

- NO AI/LLM in this crate. Rule maps and regex only.
- Money = i64 paise. No float storage, no float math on amounts.
- Parity with the Dart parser output on every corpus row. Deviating "improvements" are bugs — file them, don't ship them.
- No new deps without owner approval. Current: `regex = "1"` (linear-time; the old `fancy-regex` lookarounds were rewritten in the K1 migration) + `uniffi` 0.33 (Kotlin bridge; wire types live in `ffi.rs`, some `uniffi::Record` derives stay on core types).

## Standards

- File-per-source 1:1 with Dart names so ports are diffable.
- Type everything. Validate at trust boundaries (`parse()` returns `Option`, never panics on bad SMS).
- Pure functions: no I/O, no globals except compiled regex statics.
- Unit test per module + corpus rows in tests/parity.rs for behavior.

## Verify

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Definition of done

- [ ] Matches contract + README + ponytail
- [ ] Parity row(s) added for the behavior
- [ ] `cargo test` green
- [ ] STATE.md updated

- Profile: release-order touch 2026-09-22
