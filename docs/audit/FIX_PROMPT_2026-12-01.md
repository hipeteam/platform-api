# Fix Prompt for Cross-Review Findings (2026-12-01)

## Instructions for Copilot/Agent

Apply fixes for **3 Medium + 3 Low** findings from `docs/audit/2026-12-01-cross-review-by-kilo.md`.
Follow the Ponytail Ladder (anti-overengineering): minimal surgical diffs, reuse existing code, no new dependencies.

---

## P2-01: Remove Raw Token Comparison Fallback (Medium)

**File:** `crates/svc-agentflow/src/api/command_queue.rs:205-210`

**Current:**
```rust
fn runtime_token_matches_hash(token: &str, stored_hash: &str) -> bool {
    let candidate_hash = core_auth::hash_token_sha256(token);
    let raw_token_matches = bool::from(token.as_bytes().ct_eq(stored_hash.as_bytes()));
    let hash_matches = bool::from(candidate_hash.as_bytes().ct_eq(stored_hash.as_bytes()));
    raw_token_matches | hash_matches
}
```

**Fix:** Only accept pre-hashed tokens. Remove `raw_token_matches` branch.
```rust
fn runtime_token_matches_hash(token: &str, stored_hash: &str) -> bool {
    let candidate_hash = core_auth::hash_token_sha256(token);
    bool::from(candidate_hash.as_bytes().ct_eq(stored_hash.as_bytes()))
}
```

**Note:** DB stores only hashes (see `runtime_fixture` in tests). Raw token fallback was for migration compat - no longer needed.

---

## P2-02: Fix Lease Precision (Medium)

**File:** `crates/svc-agentflow/src/api/command_queue.rs:248-255`

**Current:**
```rust
if lease.is_zero() {
    return Err(sqlx::Error::Protocol(
        "command lease must be greater than zero".to_string(),
    ));
}
let lease_secs = i64::try_from(lease.as_secs())
    .map_err(|_| sqlx::Error::Protocol("command lease is too large".to_string()))?;
```

**Fix:** Use milliseconds, update SQL to use `INTERVAL '1 millisecond' * $3`:
```rust
if lease.is_zero() {
    return Err(sqlx::Error::Protocol(
        "command lease must be greater than zero".to_string(),
    ));
}
let lease_millis = i64::try_from(lease.as_millis())
    .map_err(|_| sqlx::Error::Protocol("command lease is too large".to_string()))?;
```

**SQL change in claim query (line 268):**
```sql
-- FROM:
lease_expires_at = NOW() + ($3::BIGINT * INTERVAL '1 second')
-- TO:
lease_expires_at = NOW() + ($3::BIGINT * INTERVAL '1 millisecond')
```

---

## P2-03: Make idempotency_key NOT NULL (Medium)

**File:** `migrations/0015_agentflow_command_lease.sql`

**Option A (Recommended): Add NOT NULL with default**
```sql
ALTER TABLE agentflow_runtime_commands
    ADD COLUMN IF NOT EXISTS idempotency_key TEXT NOT NULL DEFAULT gen_random_uuid()::text;

CREATE UNIQUE INDEX IF NOT EXISTS uq_agentflow_runtime_command_step_idempotency
    ON agentflow_runtime_commands (step_id, idempotency_key);
```

**Option B: Partial unique index (if NULL must be allowed)**
```sql
CREATE UNIQUE INDEX IF NOT EXISTS uq_agentflow_runtime_command_step_idempotency
    ON agentflow_runtime_commands (step_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
```

**Update `command_queue.rs:enqueue` (line 75-89):** Remove `idempotency_key` bind if using Option A (DB generates default).

---

## P4-01: Track Malformed Retries by call.id (Low)

**File:** `crates/svc-agentflow/src/api/tool_loop.rs:346-354`

**Current:** `malformed_calls` keyed by `signature` (includes args)
```rust
guard.record_call(signature, parsed_args.is_err())?;
if parsed_args.is_err() {
    append_tool_error(...);
    continue;
}
```

**Fix:** Track by `call.id` instead:
```rust
// In LoopGuard::record_call, change signature parameter to call_id: String
// In tool_loop.rs: pass call.id instead of signature for malformed tracking
guard.record_call(call.id.clone(), parsed_args.is_err())?;
```

**Update `LoopGuard` in `loop_guard.rs`:** `malformed_calls: HashMap<String, u8>` keyed by call_id.

---

## P4-03: Add 3x Consecutive Runs to af-runtime-smoke.mjs (Low)

**File:** `scripts/af-runtime-smoke.mjs`

**Wrap main logic in loop:**
```javascript
async function smoke() {
  // ... setup (container, binaries, mock LLM) ...
  
  for (let run = 1; run <= 3; run++) {
    console.log(`\n=== SMOKE RUN ${run}/3 ===`);
    
    // ... existing run logic (create runtime, workflow, run, approve, verify) ...
    
    // Verify no stuck commands after EACH run
    const commands = await apiRequest(...);
    if (commands.some(c => ['RUNNING','PROCESSING','PENDING'].includes(c.status.toUpperCase()))) {
      throw new Error(`Run ${run}: A runtime command remained running after completion`);
    }
  }
  
  console.log("SMOKE OK (3/3 runs passed)");
}
```

**Move cleanup to finally block outside loop.**

---

## P6-01: Add Diff Validation for git push/merge (Low)

**File:** `platform-web/src/features/agentflow/templates.ts` (or new validation utility)

**Add validation step in `verify` or `review_bundle` prompt/template:**
```typescript
// In buildWorktreeReviewWorkflow, add step after verify:
{
  id: 'validate_no_git_ops',
  name: 'Validate no git push/merge in diff',
  agent_id: agentIdByKey.tester ?? null,
  prompt_template: `
    Scan the worktree diff for any git push, git merge, or git rebase commands.
    If found, output ERROR with the offending line. Otherwise output "CLEAN".
    Diff: {{steps.verify.output}}
  `,
  requires_approval: false,
  depends_on: ['verify'],
}
```

**Or simpler: Add to `verify` prompt template:**
```typescript
prompt_template: `
  Chạy verify xác định trên worktree và trả kết quả từng gate. Không bỏ qua gate lỗi.
  CẢNH BÁO: Nếu diff chứa "git push", "git merge", hoặc "git rebase" → báo FAIL ngay.
`,
```

---

## Verification Commands (Run After Fixes)

```bash
# Phase 2
cd C:\laragon\www\platform-api
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p svc-agentflow command_queue -- --nocapture

# Phase 4 (architecture review)
# Manual: check tool_loop.rs malformed tracking uses call.id

# Phase 6.4 & 7
cd C:\laragon\www\platform-web
npm run verify:ci
npx playwright test tests/playwright/agentflow-runtimes.spec.ts
npm test -- src/features/agentflow/templates.test.ts
```

---

## Definition of Done

- [ ] P2-01: `runtime_token_matches_hash` only compares hashes
- [ ] P2-02: Lease uses milliseconds, SQL updated
- [ ] P2-03: Migration makes `idempotency_key` NOT NULL (or partial index)
- [ ] P4-01: `LoopGuard::record_call` keyed by `call.id` for malformed tracking
- [ ] P4-03: `af-runtime-smoke.mjs` runs 3x consecutively, verifies no stuck commands each run
- [ ] P6-01: Template includes validation for git push/merge in diff
- [ ] All verification commands pass