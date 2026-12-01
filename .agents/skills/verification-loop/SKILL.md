---
name: verification-loop
description: "ECC 6-phase automated quality gate (Pure Rust): cargo fmt -> cargo clippy -> cargo test -> wasm32 target check -> migrations & ts-rs parity -> Security/Diff report."
---

# Verification Loop (ECC Quality Gate — `platform-api` Pure Rust)

## Purpose
Enforce a strict, repeatable 6-phase verification loop matching `.github/workflows/rust-ci.yml` before any commit, push, PR, or task completion. Prevents pushing formatting, clippy, test, or WASM build regressions to CI.

## When To Use
- Automatically at the end of every backend code change, bug fix, refactor, or migration.
- Before creating a commit, pushing (`git push`), opening a PR, or reporting task completion to the user.

## The 6-Phase Verification Pipeline (Local CI Parity)

### Phase 1: Formatting Check (`rustfmt`)
- Ensure workspace formatting matches CI:
  ```bash
  cargo fmt --all -- --check
  ```

### Phase 2: Strict Linting (`clippy`)
- Treat all warnings as errors across all workspace crates and targets:
  ```bash
  cargo clippy --workspace --all-targets -- -D warnings
  ```

### Phase 3: Automated Test Suite Execution
- Run all unit and integration tests across the Cargo workspace:
  ```bash
  cargo test --workspace
  ```
- Confirm 0 regressions introduced by the change.

### Phase 4: WASM Target & Protocol Parity Check
- Verify `bm-sim` builds cleanly for the browser WASM target:
  ```bash
  cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
  ```
- If `games/bonkimals/bm-protocol` changed, ensure exported `ts-rs` bindings target `../platform-web/src/features/bonkimals/transport/protocol.generated.ts` and re-verify `platform-web` (`npm run verify:ci`).
- If `migrations/` changed, verify SQL migrations apply cleanly (and check `Cargo.lock` stays committed if `Cargo.toml` changed).

### Phase 5: Security & Diff Audit (AgentShield Checklist)
- Inspect `git diff` on changed files:
  - [ ] No hardcoded secrets, API keys, tokens, `DATABASE_URL` credentials, or production URLs.
  - [ ] No debug print statements or raw SQL / unsafe unwraps exposing sensitive data.
  - [ ] No unintended edits to unrelated files, `.db` files, or `target/` directories.
  - [ ] Auth and rate-limit middleware/extractors remain intact on protected routes.

### Phase 6: Evidence-Based Verdict
- Output a concise verification summary with actual command results (`PASS` / `FAIL`) before concluding the response. Never claim a check passed without running it.
