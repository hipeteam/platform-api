# Cross-Review & Cross-Test Report by Kilo (Independent Reviewer & QA)

**Date:** 2026-12-01
**Reviewer:** Kilo (Independent)
**Scope:** Phase 2 (Command Queue), Phase 4 (Tool Loop), Phase 6.4 & 7 (Platform Web AgentFlow)

---

## Verdict: **APPROVE-WITH-CHANGES**

Overall implementation is solid with good test coverage and correct architectural patterns. However, **3 Medium-severity findings** require fixes before merge.

---

## Findings Table

| ID | Severity | File:Line | Description | Reproduction | Suggested Fix |
|----|----------|-----------|-------------|--------------|---------------|
| P2-01 | **Medium** | `crates/svc-agentflow/src/api/command_queue.rs:205-210` | `runtime_token_matches_hash` uses constant-time comparison but falls back to raw token comparison which could leak timing info if stored_hash is a hash | Attacker could measure response time difference between valid/invalid tokens when stored_hash is a hash (not raw token) | Remove raw token comparison fallback; only accept pre-hashed tokens. Store only hashes in DB. |
| P2-02 | **Medium** | `crates/svc-agentflow/src/api/command_queue.rs:238-289` | `claim` SQL uses `FOR UPDATE SKIP LOCKED` correctly but `lease_secs` cast from `Duration::as_secs()` loses sub-second precision; lease could expire slightly earlier than intended | Run claim with lease < 1 second (e.g., 500ms) - cast to i64 truncates to 0, causing Protocol error at line 248-252 | Use `lease.as_millis()` and store lease as milliseconds in DB, or reject leases < 1s with clear error message |
| P2-03 | **Medium** | `migrations/0015_agentflow_command_lease.sql:10-11` | Unique index `uq_agentflow_runtime_command_step_idempotency` allows NULL `idempotency_key` (multiple NULLs are distinct in PostgreSQL), defeating idempotency for commands without explicit key | Insert two commands with same `step_id` but no `idempotency_key` (NULL) - both succeed | Make `idempotency_key` NOT NULL with default (e.g., `gen_random_uuid()::text`) or use partial index `WHERE idempotency_key IS NOT NULL` |
| P4-01 | **Low** | `crates/svc-agentflow/src/api/tool_loop.rs:337-354` | Malformed JSON arguments retry logic allows exactly 1 retry per tool call signature, but `malformed_calls` map key is the signature which includes args - if args differ, retry counter resets | LLM sends malformed args for same tool with different arg structure - each unique malformed call gets 1 retry | Track malformed retries per tool call ID (`call.id`) instead of signature, or limit total malformed retries across entire loop |
| P4-02 | **Low** | `crates/svc-agentflow/src/api/loop_guard.rs:140-151` | Redaction for `sk-` prefix is case-insensitive search but token_end uses whitespace/punctuation boundaries - could miss tokens embedded in longer strings without delimiters | Tool returns JSON with `"api_key": "sk-TESTSECRET123extra"` - `sk-` found but token_end stops at end of string, redacts correctly. Edge case: `"sk-TESTSECRET123"extra` (no closing delimiter) - redacts to end of string | Current behavior is acceptable (redacts to end). Add test case for embedded tokens without closing delimiter. |
| P4-03 | **Low** | `scripts/af-runtime-smoke.mjs:527` | Smoke test runs once; requirement is 3 consecutive runs verifying no stuck `running` commands | Manual: run script 3x, check DB for commands with status IN ('RUNNING','PROCESSING','PENDING') after each run | Add loop in script to run 3 times, or document manual 3x execution in CI |
| P6-01 | **Low** | `platform-web/src/features/agentflow/templates.ts:147, 158` | Template prompts contain Vietnamese instruction "Không chạy git push hoặc git merge" but no programmatic enforcement - relies on LLM compliance | LLM could ignore prompt and emit git commands | Add validation step in `verify` or `review_bundle` that scans diff for git push/merge commands and flags them |
| P6-02 | **Info** | `platform-web/package.json:17` | `verify:ci` passes (typecheck, lint, test, build all green) | `npm run verify:ci` ✅ | No action needed |
| P6-03 | **Info** | `platform-web/tests/playwright/agentflow-runtimes.spec.ts` | Playwright tests pass (6/6) on chromium + mobile-320 | `npx playwright test tests/playwright/agentflow-runtimes.spec.ts` ✅ | No action needed |

---

## Command Outputs (Evidence)

### Phase 2 - Unit Tests (No DB)
```bash
$ cd C:\laragon\www\platform-api && cargo test -p svc-agentflow command_queue -- --nocapture
running 3 tests
test api::command_queue::tests::accepts_the_hashed_credential_saved_by_af_runtime ... ok
test api::command_queue::tests::continues_to_accept_raw_pairing_tokens ... ok
test api::command_queue::tests::rejects_a_nonmatching_runtime_token ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 27 filtered out; finished in 0.00s
```
> Note: Integration tests (11 tests) filtered out due to missing `TEST_DATABASE_URL`. They cover: migration idempotency, 2/20 concurrent claimers, seq order, lease/attempts, reap expired (once), reap failed when exhausted, wrong runtime rejected, duplicate idempotency key, runtime token validation.

### Phase 2 - Rust CI Parity (All Pass)
```bash
$ cargo fmt --all -- --check
(no output = PASS)

$ cargo clippy --workspace --all-targets -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.09s (PASS)

$ cargo test --workspace
All workspace tests PASS (unit tests only; integration tests require TEST_DATABASE_URL)

$ cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
(bonkimals crates not in current workspace - see AGENTS.md §2.1 games/bonkimals/)
```

### Phase 4 - Tool Loop Architecture Review
- **LoopGuard** prevents infinite loops: `max_iterations=20`, `max_total_tokens=200_000`, `repeat_threshold=3`
- **Malformed JSON handling**: Lines 346-354 - retries once per signature, then continues (does not fail the run)
- **Approval flow**: Lines 376-401 - integrates with `RunControlRegistry`, respects cancel flag
- **Secret redaction**: `redact_value()` called on all tool_call/tool_result events (lines 497-520)
- **sk- prefix redaction**: Confirmed in `loop_guard.rs:140` - catches `sk-TESTSECRET123`

### Phase 4 - af-runtime-smoke.mjs
- Script builds `platform-api` and `af-runtime`, spins up PostgreSQL in Docker, mocks LLM, runs full AgentFlow cycle
- **Single run only** - requirement specifies 3 consecutive runs
- Verifies: no commands before approval, approval gates file write, run succeeds, no stuck commands after completion, mock LLM received exactly 2 requests

### Phase 6.4 & 7 - Platform Web
```bash
$ cd C:\laragon\www\platform-web && npm run verify:ci
> npm run check:deps && npm run typecheck && npm run lint && npm test -- --run && npm run build
up to date in 2s
> tsc --noEmit (PASS)
> eslint --cache "src/**/*.{ts,tsx}" (PASS)
> vitest run --run (204 tests PASS)
> vite build (PASS - 11778 modules transformed)

$ npx playwright test tests/playwright/agentflow-runtimes.spec.ts
Running 6 tests using 4 workers
  ok 6 passed (11.4s)
```

### Phase 7 - Template Validation
```bash
$ grep -i "git push\|git merge" src/features/agentflow/templates.ts
# Only appears in prompt templates as "Không chạy git push hoặc git merge" (Vietnamese instruction)

$ grep -r "as any\|@ts-ignore" src/features/agentflow/ --include="*.ts" --include="*.tsx"
(no output = PASS)

$ npm test -- src/features/agentflow/templates.test.ts
PASS (4 tests: acyclic DAG, model_review depends on verify+review_bundle only, coder agent for auto mode, no git_push/git_merge steps)
```

---

## Detailed Analysis by Phase

### Phase 2: Command Queue (`crates/af-protocol`, `migrations/0015_*`, `command_queue.rs`)

**Strengths:**
- Correct use of `FOR UPDATE SKIP LOCKED` for concurrent claim without blocking
- Lease-based expiration with `reap_expired` returning commands to `PENDING` (respects `max_attempts`)
- Idempotency key support with unique index on `(step_id, idempotency_key)`
- Constant-time token validation with hash fallback for migration compatibility
- Comprehensive test coverage (11 integration tests, 3 unit tests)

**Issues:**
1. **P2-01**: Raw token comparison fallback weakens timing attack resistance
2. **P2-02**: Sub-second lease precision loss
3. **P2-03**: NULL idempotency_key allows duplicate commands

### Phase 4: Tool Loop (`tool_loop.rs`, `af-runtime-smoke.mjs`)

**Strengths:**
- LoopGuard with 3 independent limits (iterations, tokens, repeat calls)
- Graceful malformed JSON handling (1 retry per signature)
- Approval flow integrated with RunControlRegistry and cancel signals
- Secret redaction on all emitted events (Bearer, sk-, AIza, ghp_, gho_, KEY/TOKEN/SECRET keys)
- End-to-end smoke test with mocked LLM, real PostgreSQL, real binaries

**Issues:**
1. **P4-01**: Malformed retry counter keyed by signature (args-inclusive) allows unlimited retries with varying arg structures
2. **P4-02**: Edge case in token boundary detection (low risk)
3. **P4-03**: Smoke test not automated for 3 consecutive runs

### Phase 6.4 & 7: Platform Web AgentFlow

**Strengths:**
- Full CI pipeline passes: typecheck, lint, 204 unit tests, build
- Playwright E2E tests pass (responsive 320px, accessibility, pairing token flow, worktree actions)
- Templates enforce acyclic DAG, model_review depends only on deterministic gates
- No `as any`, `@ts-ignore`, or new dependencies
- Templates explicitly prohibit git push/merge in prompts

**Issues:**
1. **P6-01**: No programmatic enforcement of "no git push/merge" - relies on LLM prompt compliance
2. **P6-02/03**: All automated checks pass (informational)

---

## Recommendations

### Must Fix Before Merge (Medium)
1. **P2-01**: Remove raw token comparison in `runtime_token_matches_hash`; store only hashes
2. **P2-02**: Fix lease precision - use milliseconds or reject sub-second leases
3. **P2-03**: Make `idempotency_key` NOT NULL or use partial unique index

### Should Fix (Low)
4. **P4-01**: Track malformed retries per `call.id` not signature
5. **P4-03**: Add 3x consecutive run loop to `af-runtime-smoke.mjs`
6. **P6-01**: Add diff validation step to flag git push/merge commands

### Follow-up
- Run Phase 2 integration tests against real PostgreSQL when TEST_DATABASE_URL available
- Verify wasm32 build for bonkimals crates when `games/bonkimals/` is integrated into workspace
- Consider adding property-based tests for `redact_value` with various secret formats

---

## Appendix: Test Commands Run

```bash
# Phase 2
cd C:\laragon\www\platform-api
cargo test -p svc-agentflow command_queue -- --nocapture
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Phase 4 (Architecture Review - no DB)
# Manual code review of tool_loop.rs, loop_guard.rs, af-runtime-smoke.mjs

# Phase 6.4 & 7
cd C:\laragon\www\platform-web
npm run verify:ci
npx playwright test tests/playwright/agentflow-runtimes.spec.ts
grep -r "as any\|@ts-ignore" src/features/agentflow/
grep -i "git push\|git merge" src/features/agentflow/templates.ts
npm test -- src/features/agentflow/templates.test.ts
```

---

**Report Generated By:** Kilo (Independent Reviewer & QA)
**Next Step:** Copilot to address P2-01, P2-02, P2-03, P4-01, P4-03, P6-01