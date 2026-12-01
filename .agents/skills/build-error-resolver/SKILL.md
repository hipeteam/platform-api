---
name: build-error-resolver
description: "ECC diagnostic workflow to systematically isolate and fix Rust/Cargo build failures, clippy warnings, SQLx migration conflicts, wasm32 errors, and cargo test failures with minimal diffs."
---

# Build & Error Resolver (ECC — `platform-api` Pure Rust)

## Purpose
Diagnose and resolve Rust compiler errors (`rustc`), Cargo dependency/feature mismatches, `clippy -D warnings`, `sqlx` migration errors, `wasm32-unknown-unknown` target failures, and `cargo test` failures quickly with the smallest possible diff.

## When To Use
- `cargo fmt --all -- --check` fails.
- `cargo clippy --workspace --all-targets -- -D warnings` fails.
- `cargo test --workspace` fails with compilation or runtime assertion errors.
- `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown` fails.
- `sqlx migrate run` fails.

## Core Rules (Minimal-Diff Discipline)
1. **Read the Exact Compiler Diagnostic First:** Inspect the first compiler error (`error[E...]`) or failing test panic rather than chasing cascading downstream errors.
2. **Isolate Root Cause vs. Symptom:**
   - **Feature / Target Errors (`wasm32` vs native):** Check `#[cfg(feature = "wasm")]` vs default server features in `games/bonkimals/bm-sim/Cargo.toml` and `Cargo.toml`.
   - **Protocol / Contract Errors (`ts-rs`):** Ensure `games/bonkimals/bm-protocol` structs stay synchronized with `../platform-web/src/features/bonkimals/transport/protocol.generated.ts`.
   - **SQLx / Migration Errors:** Check `migrations/` ordering, PostgreSQL types, and column nullability.
   - **Clippy `-D warnings`:** Fix root cause cleanly instead of sprinkling `#[allow(...)]` unless genuinely unavoidable and documented.
3. **Minimal Surgical Fix:**
   - Change only the lines required to resolve the error.
   - **NEVER** refactor unrelated code, delete failing tests/assertions, or silence warnings blindly.
4. **Verify Full Local CI Parity Immediately:** Re-run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown` before declaring fixed.
