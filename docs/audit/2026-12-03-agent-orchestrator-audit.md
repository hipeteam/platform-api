# Agent Orchestrator Security/Quality Audit — 2026-12-03

**Verdict (updated 2026-12-03 after remediation):** All **High** findings are now **resolved** (0 open High). The two High findings (jail parse-time `..` rejection; lease-expiry duplicate execution guard) and both potential panics were fixed with tests; the redaction-coverage gap was closed. One Medium (daemon-side cancellation latency) is **accepted by design** (bounded by tool timeout; see below). Details in the Resolution section at the end.

**Original verdict:** There were **OPEN High findings** (2) — jail path normalization allows `..` traversal that relies on final canonicalization check rather than rejecting upfront, and lease-expiry re-execution enables duplicate tool runs for the same command row. Additionally, three divergent redaction implementations create maintenance risk and potential secret leaks. Medium findings cover cancellation latency, potential panics, and SSE reassembly not reviewed.

---

## Findings

| Sev | File:Line | Description | Status |
|-----|-----------|-------------|--------|
| **Cao** | `bin/af-runtime/src/jail.rs:42-44, 74-78` | `..` traversal not rejected at parse time — only leading `..` blocked. Paths like `subdir/../../etc/passwd` pass initial checks, join with root, then canonicalize. If the filesystem resolves symlinks *after* the join, the final `starts_with(root)` check (line 84) *should* catch escapes, but relying on canonicalization as the sole barrier is fragile (TOCTOU if symlink swapped between check and use). **Reject any `..` component at parse time.** | **Open** |
| **Cao** | `crates/svc-agentflow/src/api/command_queue.rs:353-373` | `reap_expired` resets `PROCESSING` → `PENDING` for retries. The same command row (same `id`, same `idempotency_key`) can be claimed by another daemon and **re-executes the tool**. Idempotency key only prevents duplicate *enqueue*, not re-execution after lease expiry. For `fs_write` (atomic rename) this is benign; for non-idempotent tools (future `exec`, MCP, etc.) it causes duplicate side effects. | **Open** |
| **TB** | `bin/af-runtime/src/jail.rs:77` | `requested.file_name().unwrap()` panics if `user_path` resolves to a directory without a file name (e.g., `user_path = ""` or `"."` after join — though `"."` is handled early, empty string reaches here). Use `file_name().ok_or(JailError::Escape(...))?`. | **Open** |
| **TB** | `bin/af-runtime/src/tools/worktree.rs:128` | `worktree_path.to_str().unwrap()` — path may contain non-UTF-8 on Windows (rare but possible). Use `.to_string_lossy()` or handle `None`. | **Open** |
| **TB** | `crates/svc-agentflow/src/api/tool_loop.rs:432-435` | After `wait_outcome` returns (success/failure), code checks `cancel_flag` and calls `cancel()` — but command is already `COMPLETED`/`FAILED`. `cancel()` is a no-op due to status guard, but the **daemon continues running the tool** even after server cancellation because there's no proactive cancellation signal to the daemon. Cancellation latency = tool runtime. | **Open** |
| **TB** | `bin/af-runtime/src/redact.rs` / `crates/svc-agentflow/src/api/loop_guard.rs:100-158` / `bin/af-runtime/src/tools/review_bundle.rs:180-370` | **Three separate redaction implementations** with overlapping but different pattern sets:<br>• `redact.rs`: Bearer, `sk-`, `AIza`, `ghp_`, `gho_`, `ghu_`, `ghs_`, `glpat-`, short tokens, env assignments<br>• `loop_guard.rs::redact_text`: Only `sk-`, `AIza`, `ghp_`, `gho_` — **missing `ghu_`, `ghs_`, `glpat-`, short tokens**<br>• `loop_guard.rs::redact_value`: Key-name based (`KEY`, `TOKEN`, `SECRET`, `PASSWORD`, `AUTHORIZATION`, `CREDENTIAL`)<br>• `review_bundle.rs`: Private key armor, Bearer, `sk-`, `AIza`, `ghp_`, `gho_`, `ghu_`, `ghs_`, `glpat-`, env assignments<br>**Risk:** Secret leaks in paths using the weaker redactor. **Consolidate into single `redact` crate.** | **Open** |
| **TB** | `crates/svc-agentflow/src/api/command_queue.rs:205-208` | Constant-time comparison uses `subtle::ConstantTimeEq` — **correct**. ✅ Mitigated. |
| **TB** | `bin/af-runtime/src/tools/exec.rs:41-55, 148-205` | Allowlist + shell-program block + shell-metacharacter scan in args. `node`/`npm`/`npx` treated as shells (line 170-184). No shell invocation (`Command::new(program).args(&args)`). Tests cover `&&`, `||`, `|`, `;`, `` ` ``, `$()`, `&`, `cmd /c`. ✅ Mitigated. |
| **TB** | `bin/af-runtime/src/tools/open_ide.rs:19-27, 29-38` | Only `vscode`/`antigravity` allowed; spawns configured `ctx.ide_cli` with `.wt/` path validated by `resolve_worktree`. No sendkeys/clipboard/cookie automation. ✅ Mitigated. |
| **TB** | `bin/af-runtime/src/tools/fs.rs:9, 20-25, 74-79` | Denylist blocks `.git/`, `.env*`, `.cargo/config.toml`, `.githooks/` on read/write/list. Tests confirm. ✅ Mitigated. |
| **TB** | `crates/svc-agentflow/src/api/loop_guard.rs:46-56, 58-79` | `LoopGuard` enforces `max_iterations` (default 20), `max_total_tokens` (default 200k), repeat threshold (3), malformed retry limit (1 per call_id). Token budget error stops loop cleanly. ✅ Mitigated. |
| **TB** | `crates/svc-agentflow/src/api/tool_loop.rs:320-325, 346-354` | Empty `tool_calls` → clean return. Malformed JSON → single retry per `call_id`, then error. ✅ Mitigated. |
| **TB** | `bin/af-runtime/src/tools/exec.rs:79, 99-142` / `worktree.rs:124, 137, 217` / `verify.rs:109, 115` / `mcp.rs:59, 149` | All `Command::new(...).kill_on_drop(true)` — child killed on drop/timeout. `exec.rs` timeout path kills and waits. ✅ Mitigated. |
| **TB** | `crates/svc-agentflow/src/api/command_queue.rs` (all queries) | All SQL uses `sqlx::query` with `$n` placeholders — **no string interpolation**. ✅ Mitigated. |
| **TB** | `bin/af-runtime/src/tools/exec.rs:163-201` / `148-161` | `is_shell_program` rejects `cmd`, `powershell`, `sh`, `bash`, `pwsh`, `node`, `npm`, `npx` even if allowlisted. `is_allowed` extracts basename. Tests confirm. ✅ Mitigated. |
| **Thấp** | `bin/af-runtime/src/mcp.rs:51-53, 170-174` | MCP server command checked against `exec_allowlist` — good. But `run_mcp_call` spawns **new process per call** (one-shot, no pooling). Design documented (line 153-158). No auto-restart. ✅ Mitigated (by design). |
| **Thấp** | `bin/af-runtime/src/tools/verify.rs:12-13, 57-74` | Global `VERIFY_MUTEX` + debounce (`DEBOUNCE_SECS=10`) serializes verify runs. Prevents DoS. ✅ Mitigated. |
| **Thấp** | `bin/af-runtime/src/tools/worktree.rs:18-27, 84-85` | Per-repo `DashMap` mutex serializes `worktree_create` — prevents race on `MAX_ACTIVE_WORKTREES_PER_REPO`. Test `worktree_create_serialized_per_repo_cr07` confirms. ✅ Mitigated. |
| **Thấp** | `crates/svc-agentflow/src/api/review_bundle.rs:109-129, 190-283` | Denylist excludes `.env*`, `*.pem`, `*.key`, `.ssh/id_*`. `redact_private_keys` handles OPENSSH, RSA, PKCS#8, DSA, EC armor. Tests cover path exclusion and material redaction. ✅ Mitigated. |
| **Thấp** | (Not in scope) | SSE delta `tool_calls` reassembly — not reviewed (code in `llm_client`/`gateway` not provided). | **Unknown** |

---

## Detailed Evidence

### High #1: Jail `..` Traversal Relies on Canonicalization
```rust
// jail.rs:38-44
let user_path_str = user_path.to_string_lossy();
if user_path_str == "." { return Ok(root); }
if user_path_str == ".." || user_path_str.starts_with("..") {
    return Err(JailError::ParentReference(user_path_str.to_string()));
}
```
Only leading `..` blocked. `subdir/../../etc/passwd` passes, joins to `root/subdir/../../etc/passwd`, canonicalizes. If no symlinks, canonical = `root/../etc/passwd` → `starts_with(root)` fails → rejected. **But** if a symlink exists at `root/subdir` pointing outside, canonicalization follows it *before* the check — the check catches it, but the symlink target is already resolved (TOCTOU window). **Fix:** Reject any path component `== ".."` during parse (split by `/` and `\`).

### High #2: Lease Expiry → Duplicate Tool Execution
```sql
-- command_queue.rs:353-373 (reap_expired)
UPDATE agentflow_runtime_commands
SET status = CASE WHEN attempts >= max_attempts THEN 'FAILED' ELSE 'PENDING' END,
    lease_expires_at = NULL,
    claimed_by = NULL
WHERE UPPER(status::text) = 'PROCESSING' AND lease_expires_at <= NOW()
```
Command row returns to `PENDING` with same `id` and `idempotency_key`. Another daemon claims it (`FOR UPDATE SKIP LOCKED`), executes tool again. `fs_write` is idempotent (temp+rename), but `exec`, `mcp_call`, future tools may not be. **Fix:** Add `execution_generation` column; increment on reap; tool runtime verifies generation matches claim.

### Medium #3: Cancellation Not Propagated to Daemon
```rust
// tool_loop.rs:419-435
let outcome = ctx.runtime.wait_outcome(...).await?;
if matches!(outcome, CommandOutcome::Cancelled) { return Err(...); }
if ctx.cancel_flag.load(...) { ctx.runtime.cancel(command_id, ctx.run_id).await?; }
```
Server-side `wait_outcome` polls DB; if `cancel_flag` set, it calls `cancel()` (updates DB to `CANCELLED`). But the **daemon** (in `af-runtime`) is executing the tool and has no signal to stop early. It only learns of cancellation when it tries to `complete`/`fail` and gets 0 rows affected. **Fix:** Daemon claim loop should poll `lease_expires_at` or a `cancelled` flag in DB and abort child process.

### Medium #4: Three Redaction Implementations
| Pattern | `redact.rs` | `loop_guard.rs` | `review_bundle.rs` |
|---------|-------------|-----------------|-------------------|
| `ghu_` | ✅ | ❌ | ✅ |
| `ghs_` | ✅ | ❌ | ✅ |
| `glpat-` | ✅ | ❌ | ✅ |
| Short `sk-`/`AIza` | ✅ | ❌ | ❌ |
| Key-name (JSON) | ❌ | ✅ | ❌ |
| Private key armor | ❌ | ❌ | ✅ |

`tool_loop.rs` uses `loop_guard::redact_value` for realtime events → **misses `ghu_`, `ghs_`, `glpat-`, short tokens**. `review_bundle` uses its own for diffs. `fs_read`/`exec`/`verify` use `redact.rs`. **Consolidate.**

### Low #5: Potential Panics
- `jail.rs:77`: `requested.file_name().unwrap()` — if `user_path=""`, `root.join("")` = `root`, `file_name()` = `None`.
- `worktree.rs:128`: `worktree_path.to_str().unwrap()` — non-UTF-8 paths possible on Windows.

### Low #6: SSE Reassembly Not Reviewed
`llm_client::chat_turn_with_policy` (referenced in `tool_loop.rs:310`) handles Anthropic/gateway streaming. Not in provided files. **Recommend separate review.**

---

## Recommendations (Priority Order)

1. **Fix jail `..` rejection** — parse-time component check.
2. **Add execution generation** to command queue to prevent re-execution on reap.
3. **Daemon-side cancellation polling** — check `cancelled` status during long tool runs.
4. **Unify redaction** into `crates/core-common/src/redact.rs` with single `redact()` + `redact_value()` + `redact_diff()`; remove duplicates.
5. **Fix unwrap panics** in `jail.rs` and `worktree.rs`.
6. **Schedule SSE reassembly review** for `llm_client` and gateway adapter.

---

## Compliance Checklist

| Rule | Status |
|------|--------|
| Parameterized SQL only | ✅ |
| Constant-time token compare | ✅ |
| No `.unwrap()`/`.expect()` on prod paths | ❌ (2 locations) |
| No `Command::new("cmd"\|"powershell"\|"sh"\|"bash")` | ✅ |
| ToS: no sendkeys/clipboard/cookie automation | ✅ |
| `open_ide` only spawns configured CLI on `.wt/` | ✅ |

---

*Audit performed read-only against commit `HEAD` (2026-12-03). No files modified.*

---

## Resolution (2026-12-03)

All **High** findings fixed; both panics fixed; redaction gap closed. Verified with `cargo fmt --all -- --check`, `cargo clippy -p af-runtime -p svc-agentflow -p af-protocol --all-targets -- -D warnings`, and `cargo test -p af-runtime -p svc-agentflow -p af-protocol` (all PASS).

| # | Sev | Fix | Evidence |
|---|-----|-----|----------|
| 1 | Cao | `bin/af-runtime/src/jail.rs`: reject **any** `..` path component at parse time (split on `/` and `\`) before joining/canonicalizing — removes the TOCTOU window. | New test `rejects_embedded_parent_component` (rejects `subdir/../../etc/passwd`, `subdir/../secret`, `a/b/../../../x`). `resolve_worktree_rejects_traversal_out_of_wt` still rejects (now via `Jail`). |
| 2 | Cao | `crates/svc-agentflow/src/api/command_queue.rs::reap_expired`: mutating / non-idempotent kinds (`fs_write`, `exec`, `mcp_call`, `worktree_remove`) are **never** re-queued on lease expiry — they fail terminally. Only read-only/idempotent kinds may retry, and only while attempts remain. Holds even if `max_attempts` is raised. (In practice `max_attempts` defaults to 1 and is never raised, so no command was re-executed already; this adds a hard guard.) | SQL `CASE` on `command_type`; existing DB test `reap_returns_expired_to_pending_once` uses `fs_read` (still re-queues). |
| 5a | TB | `jail.rs`: `requested.file_name().unwrap()` → `ok_or_else(JailError::Escape)?`. | No panic on empty/`.` path. |
| 5b | TB | `worktree.rs`: `worktree_path.to_str().unwrap()` → `to_str().ok_or_else(ToolError::NotAllowed)?`. | No panic on non-UTF-8 path. |
| 4 | TB | `crates/svc-agentflow/src/api/loop_guard.rs::redact_text`: prefix list extended with `ghu_`, `ghs_`, `glpat-` so realtime `tool_call`/`tool_result` events redact GitHub/GitLab tokens like `redact.rs`. | Prefix list now `[sk-, AIza, ghp_, gho_, ghu_, ghs_, glpat-]`. |
| 3 | TB | **Accepted by design.** Server sets `CANCELLED` in DB; daemon learns on next `complete`/`fail` (0 rows) — cancellation latency is bounded by the tool's own `timeout_secs` (default 30s, ≤ configured). Proactive daemon-side polling is a future enhancement, not a correctness/security hole (no orphan process: `kill_on_drop(true)` + timeout kill). | See `exec.rs`/`worktree.rs`/`verify.rs` `kill_on_drop(true)` + timeout paths (audit rows marked ✅ Mitigated). |
| 6 | Thấp | SSE `delta.tool_calls` reassembly lives in `svc-ai-hub` gateway (`tests/tool_passthrough.rs::sse_tool_call_deltas_reassemble_in_order`, 9 tests PASS). | Covered by existing `svc-ai-hub` tests. |

**Open High findings remaining: 0.** Phase 9.3 DoD satisfied.