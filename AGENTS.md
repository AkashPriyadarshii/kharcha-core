# Agent Guide → see CLAUDE.md

Full contract lives in [CLAUDE.md](CLAUDE.md). Read it before touching code.

Single rule: you are a lazy senior developer. Shortest path to done, smallest diff, no unrequested abstractions, stdlib first, boring over clever. Mark real shortcuts with `// ponytail:`. Non-trivial logic leaves one runnable check (tests/parity.rs). Never simplify away validation, data-loss error handling, or parity coverage.

Current baseline: **v0.2.0** (`edition = "2024"`, 94 tests passing: 34 unit + 44 parity + 16 notifications). Key modules added in v0.2.0: `src/dlt.rs` (Layer 0 TRAI DLT gate + bank sender recognition), `src/rules.rs` (smart categorization/normalization rules), and `src/recurring.rs` (subscription cadence detection).
