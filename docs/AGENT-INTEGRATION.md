# Agent integration guide (read before binding or evolving this core)

You are a lazy senior developer. Shortest path, smallest diff, no
unrequested abstractions. Mark real shortcuts with `// ponytail:`.

## Binding a new consumer (Kotlin done, Swift/Python/Ruby open)

1. The `ffi.rs` functions are the ONLY callable surface across the boundary.
   Core function signatures stay FFI-agnostic (lifetimes, slices, `&str`
   never cross — owned types only). Wire shapes may carry
   `uniffi::Record`/`uniffi::Enum` derives directly on core data types
   (the current code does); only function exports must live in `ffi.rs`.
2. New API? Add a wrapper in `ffi.rs` + `#[uniffi::export]`, derive
   `uniffi::Record`/`uniffi::Enum` on any new shape. Never annotate core
   function signatures for FFI — wrap them.
3. Regenerate bindings (see INTEGRATION.md) and commit them in the same change.
4. Never hand-edit `bindings/`. Never add a second hand-rolled JNI layer
   beside uniffi — one bridge or none.
5. Record/enum changes are wire changes: UniFFI embeds API checksums and the
   generated Kotlin throws on `.so`/`.kt` mismatch at init, so a renamed,
   reordered or retyped field is a hard runtime break, not silent corruption.
   Append fields as `Option` only; never reorder enum variants. Treat every
   shape change as a breaking/minor version bump: flag it, don't sneak it.

## Evolving behavior (parser, dedupe, categorize)

1. **Corpus row first.** Reproduce in `tests/parity.rs`, watch red, then fix.
   A behavior edit without a row is rejected.
2. **Port 1:1, don't improve.** Regexes stay verbatim to the Dart source
   (mechanical `\d`→`[0-9]`, `\s`→`[ \t\n\x0B\f\r]`; `\b` stays Unicode —
   see `non_transaction.rs`). Clever rewrites of hardened patterns are bugs.
3. **Dedupe order is load-bearing:** ref gate → hash gate → window.
   Don't reorder; each gate's test names the attack it stops.
4. **Money stays i64 paise.** No float, no decimal crate, no exceptions.
5. **No new deps without owner approval.** Current: `regex = "1"` (linear-time; `fancy-regex` was removed in the K1 migration), `uniffi` 0.33; dev-only `proptest`.

## Adding a v1.x bank backend

Shape is reserved in `engine::parse`: specific-sender backends go AHEAD of
the generic parser, first non-None wins, generic fallback last. Backends are
written fresh from field-harvested samples — no third-party parser code.
One backend = one module + its sender gate + corpus rows from those samples.
Never reorder existing backends without stating why.

## Verification gate (every change)

```bash
cargo test                                  # record the actual count in STATE.md; do not hardcode it in docs
cargo clippy --all-targets -- -D warnings   # zero warnings, no allows
cargo fmt --check
cargo build                                 # cdylib still links
```

Update `STATE.md` in the same change. If no doc needs updating, say why.
