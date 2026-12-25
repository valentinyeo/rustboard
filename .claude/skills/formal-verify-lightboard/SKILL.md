---
name: formal-verify-lightboard
description: Exhaustive clipboard privacy policy check and property-based state-machine verification for lightboard-rs history eviction, sticky preservation, LBRD4 serialization, and thumbnail scaling.
---

# Formal Verification for lightboard-rs

## Covered Properties

1. **Clipboard privacy exclusion (`src/core/privacy.rs`):** Exhaustive check across all `(exclude_present, can_include)` combinations proves password-manager or history-excluded items are NEVER recorded.
2. **History, sticky preservation, and picker tab invariants (`src/core/history.rs`, `src/core/picker_model.rs`):** Across 512 generated sequences of up to 40 push/pin/delete/clear/move/tab-switch actions, `clear_non_sticky` never removes sticky entries, active tab selection is always in bounds and matches tab sticky filter, and `LBRD4` encode/decode is lossless.
3. **No-upscale thumbnail scaling (`src/core/dib.rs`):** For all positive dimensions up to 8000x8000, `fit_no_upscale` never upscales beyond source dimensions, never exceeds box bounds, and never returns zero or overflows.

## Tool & Scope

- **Tool:** Rust `proptest` (512 random state-machine traces) + exhaustive truth-table check on the real compiled Rust code (`tests/formal_invariants.rs`).
- **Bounds & Exclusions:** Traces up to 40 actions and image dimensions up to 8000x8000. Does not model Win32 clipboard lock contention across external processes.

## How to Run

On GitHub Actions (never on shared VPS hosts):

```sh
cargo test --test formal_invariants
python3 .claude/skills/formal-verify-lightboard/scripts/check-mutation.py
```

## Mutation Proof

`check-mutation.py` runs `cargo test --test formal_invariants --features break-invariant`, which disables privacy exclusion in `should_record`, proves the formal verifier FAILS immediately, and confirms the real build PASSES.

## Coverage Record

- Files: `src/core/privacy.rs`, `src/core/history.rs`, `src/core/picker_model.rs`, `src/core/dib.rs`
- Sync status: audited after rustfmt + clippy explicit_counter_loop fix (zero behavioral change)
