# Integrating kharcha-core (human guide)

kharcha-core is a plain Rust library + generated FFI bindings. It does
deterministic money work (parse → categorize → dedupe); it owns **no
storage, no clock, no network, no UI**. You bring those.

## Pick your consumer

| Consumer | How |
|---|---|
| Kotlin/JVM/Android | Generated bindings in `bindings/kotlin/` + the compiled lib (`.so`/`.dll`/`.dylib`). See below. |
| Rust (service, CLI, tests) | `cargo add kharcha-core` (crates.io) or `kharcha-core = { path = "../kharcha-core" }`, then call `engine::parse` etc. directly. |
| Swift/Python/Ruby | `uniffi-bindgen generate --library <lib> --language <swift\|python\|ruby>` — same `.so`, new glue. No Rust changes needed. |

## Kotlin quickstart

1. Build the lib: `cargo build --release` → `target/release/kharcha_core.so`
   (`.dll` on Windows, `.dylib` on macOS; Android needs the NDK targets —
   see your app's Gradle NDK setup).
2. Copy `bindings/kotlin/uniffi/kharcha_core/kharcha_core.kt`
   (package `uniffi.kharcha_core`) into your source set.
3. Load the lib once (`System.loadLibrary("kharcha_core")` / JNA), then:

```kotlin
val hit = parseCapture(smsBody, sender, timestampMs) ?: return // null = spam/casual/oversize, see below
when (val d = checkCapture(hit.payment.upiRef, hit.payment.amountPaise,
                           hit.payment.isIncome, timestampMs, hit.contentHash, liveRows)) {
    is CaptureDecision.Insert -> insert(hit)
    is CaptureDecision.Skip -> if (d.backfillRef) row.updateRef(hit.payment.upiRef)
}
```

`liveRows: List<ExistingRow>` is **your** query: non-deleted rows near
`timestampMs` (±5 min is enough), **recency-ordered** — the first window match
decides, so wrong order means the backfill lands on the wrong row. The core
decides; you store.

## Contracts you must not reinterpret

- **Money is i64 paise.** `45000` = ₹450.00. Format at your edge, never float-math it.
- **Timestamps are epoch millis.** Comparisons only — the core has no TZ logic.
- **Senders are normalized** (trimmed, uppercased) inside `parse_capture`. Store what it returns.
- **`content_hash`** identifies an exact capture across channels/clocks
  (over amount|direction|merchant|ref — sender excluded so SMS vs push match).
  Persist it on your row at insert — it powers the hash dedupe gate. The hash
  gate is **window-bounded (±5 min, same as the timestamp window)**: identical
  ref-less captures far apart in time are treated as separate payments by
  design, not duplicates. Query hash candidates together with the ±5 min
  window (or an explicit ref match), never as an unbounded all-time lookup.
- **Post-decision enrichment is yours**, same as the Dart side: income→your
  income category, wallet match/auto-create from `accountMask`/`bankName`.
  The core answers insert-or-skip only.
- **`needs_review`** = weak signal. Surface it, don't drop it. Current round-2 truth: contextual amount (amount without a currency symbol), fallback-merchant extraction, or `merchant == "Unknown"` with no corroborating account mask / balance can set it. A corroborating account mask or stated balance can clear the bare-amount case.
- **Prefer the structured outcome.** `parse_capture_outcome(body, sender, ts)`
  always returns a `ParseOutcome` with a closed `kind`
  (`debit|credit|card_bill|upcoming|financial_unparsed|non_financial`),
  `confidence`, `review_reasons`/`info_reasons`, optional `payment` and
  `card_bill`, and a ≤120-scalar `evidence_snippet` (suppressed when secret
  context is detected). `parse_capture`/`parse_captures` are the legacy
  nullable forms; new consumers should use the outcome API and its batch
  twin `parse_capture_outcomes`.
- **`Option` = absence, not error.** `parse_capture`/`parse_captures` return
   null for spam/casual text — and for bodies past 16 KB (`max_body_bytes()`);
   read the limit caller-side if the distinction matters.
- **Batch drains:** parsing is capped at `max_batch_items()` (10,000); the
  batch exports preserve input length and return tail items as
  null/`non_financial`+`oversize`. UniFFI still deserializes the whole input
  list, so chunk large backlogs caller-side (the shipped Android drain uses
  chunks of 250). Every String parameter is capped at 16 KB and every Vec at
  10,000 items on the v0.3 FFI surface; oversize input fails closed with the
  export's empty/null/`untrusted` value.
- **`split_bill` returns `[]`** for count 0 and for absurd counts (>10,000) alike — validate count yourself if the distinction matters.
- **Threading.** Everything is pure: no globals beyond compiled regexes, no locks, no I/O. Call from any thread, including a background SMS-drain worker. Same input → same output, always.

## API map

Current surface: **20 exported functions** (v0.3 line; v0.2.0 tag had 17).

| Call | Replaces / purpose |
|---|---|
| `parse_capture` / `parse_captures` | Legacy nullable parse (Dart `parseUpiNotification`, Kotlin `GenericUpiParser.parse`) |
| `parse_capture_outcome` / `parse_capture_outcomes` | **Preferred:** closed-kind `ParseOutcome` (+ batch twin for drain loops) |
| `check_capture` | `insertCaptured` dedupe (ref → hash → PSP/UTR → 300s window); caller supplies live rows |
| `categorize_merchant` + `normalize_merchant_text` | `Categorizer` |
| `apply_smart_rules` | Priority-ordered merchant contains/starts/exact rules → category + normalized merchant |
| `detect_recurring_subscriptions` | Weekly/monthly/yearly cadence from `(merchant, amount, ts)` rows |
| `sender_trust_class` / `is_known_bank_sender` / `is_promotional_dlt_sender` | DLT sender gate: `"bank"` / `"commercial"` / `"untrusted"`; `-P` promo detection |
| `apply_filter` | `TransactionFilter.apply` |
| `split_bill` / `simplify_debts` | Exact-paise split + greedy debt simplification |
| `parse_amount` / `is_spam` / `encode_inbox_line` | Same-named Dart helpers |
| `max_body_bytes` / `max_batch_items` | The 16 KB / 10,000 caps as constants |

### Kotlin/JVM dependency note

The generated bindings use JNA directly (`import com.sun.jna.*`). Android
consumers must include `net.java.dev.jna:jna` (the shipped app uses
`jna:5.17.0@aar`); plain JVM consumers need the JNA jar on the classpath.
Rust `Default` impls are not exposed as Kotlin default arguments — construct
records with all fields explicitly (e.g. `TransactionFilter`'s seven fields).

## Pin a release (FOSS consumers + kharcha shell)

Tags are the only channel. Each tag ships `kharcha_core-<abi>.so` (arm64-v8a
for devices, x86_64 for emulator) + the matching `kharcha_core.kt` — always
as a pair, never mix versions across tags.

`Cargo.toml` is currently `0.2.0`; the latest published tag in this history is
`v0.2.0` (`af2e27e`, verified local `git tag -l` + remote
`git ls-remote --tags origin`). Pin consumers to `v0.2.0`.

```bash
TAG=v0.2.0
curl -sSL -o kharcha_core-arm64-v8a.so https://github.com/AkashPriyadarshii/kharcha-core/releases/download/$TAG/kharcha_core-arm64-v8a.so
curl -sSL -o kharcha_core.kt https://github.com/AkashPriyadarshii/kharcha-core/releases/download/$TAG/kharcha_core.kt
```

```bash
# .so → app/src/main/jniLibs/<abi>/, .kt → source set, then:
System.loadLibrary("kharcha_core")
```

Bump = re-download at the new tag. The kharcha shell consumes the core
from a local sibling build instead: in `kharcha-core`, build with
`cargo ndk -t arm64-v8a -t x86_64 -o target\jniLibs build --release`,
copy the `.so` pair (`target\jniLibs\{arm64-v8a,x86_64}\libkharcha_core.so`)
into `kharcha` `modules/kharcha-engine/android/src/main/jniLibs/<abi>/`,
copy the UniFFI Kotlin bindings
(`bindings/kotlin/uniffi/kharcha_core/kharcha_core.kt`) into
`modules/kharcha-engine/android/src/main/java/uniffi/kharcha_core/`, then
verify with `python scripts/verify_so_sync.py --core-jni target\jniLibs --app-jni ..\kharcha\modules\kharcha-engine\android\src\main\jniLibs`
and `python scripts/check_16kb_elf.py --dir ..\kharcha\modules\kharcha-engine\android\src\main\jniLibs`
(both scripts live in `kharcha-core/scripts/`).

## Local reproducible Android build & `kharcha` consumption

`kharcha` consumes `kharcha-core` via its local Expo module (`modules/kharcha-engine`):
- Native libraries: `modules/kharcha-engine/android/src/main/jniLibs/{arm64-v8a,x86_64}/libkharcha_core.so`
- Kotlin UniFFI bindings: `modules/kharcha-engine/android/src/main/java/uniffi/kharcha_core/kharcha_core.kt`

To reproduce the exact release `.so` binaries locally on Windows (requires `cargo-ndk`, `NDK_HOME`/`ANDROID_NDK_HOME`, and `aarch64-linux-android` + `x86_64-linux-android` targets):

```powershell
.\build-android.ps1
```

Pass `-SyncToKharchaRn ..\kharcha\modules\kharcha-engine` to copy the rebuilt `.so` pair and `bindings/kotlin/uniffi/kharcha_core/kharcha_core.kt` into `kharcha`. (The script parameter name is historical; the destination path should point at the `kharcha` module.)

## Regenerating bindings

After any `ffi.rs` / record change:

```bash
cargo build
uniffi-bindgen generate --library target/debug/kharcha_core.dll --language kotlin --out-dir ./bindings/kotlin  # .so on Linux, .dylib on macOS; pin bindgen to uniffi version in Cargo.toml (0.33.0)
```

Commit the regenerated `.kt` in the same change. Never hand-edit `bindings/`.

## Behavior changes

Parity is the contract: `tests/parity.rs` encodes the battle-hardened SMS
edges. A behavior change without a corpus row is a regression by definition —
add the row first, watch it fail, then change the code.
