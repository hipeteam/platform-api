---
name: continuous-learning
description: "ECC Instincts & Self-Improvement loop: capture root causes of non-trivial bugs, user corrections, and project gotchas into persistent project rules."
---

# Continuous Learning & Instincts (ECC Self-Improvement)

## Purpose
Prevent any coding agent (Antigravity, Claude Code, Codex, Kilo Code, Cursor) from repeating the same mistake twice across sessions by turning debugging breakthroughs and user corrections into concise, permanent project instincts.

## When To Trigger
- After resolving a non-trivial bug that took multiple attempts or had a subtle root cause.
- Whenever the user corrects an assumption, architectural choice, or workflow mistake.
- When discovering an undocumented repository invariant (e.g., SQLite vs PostgreSQL quirk, auth session behavior, route contract).

## The Instinct Capture Workflow
1. **Identify the Lesson:** Distill the failure into a 1–2 sentence rule:
   - *Symptom / Mistake:* What went wrong?
   - *Root Cause:* Why did it happen?
   - *Preventive Instinct:* What exact rule prevents this in the future?
2. **Persist in Project Memory:**
   - If it is a domain-specific rule (e.g., FastAPI, SQLAlchemy, Frontend UI, Phaser 3), append it under `## Review invariants` or `## Concise Rules` in the corresponding `.agents/skills/<skill-name>/SKILL.md`.
   - If it is a repository-wide rule, add it to `AGENTS.md` (or `docs/INSTINCTS.md`).
3. **Keep Instincts Atomic & Token-Lean:**
   - Never dump raw chat logs or verbose essays into skill files.
   - Write actionable bullet points (max 2–3 lines per instinct) so all agents load them with minimal token overhead.

## Captured Instincts (Agent Orchestrator Phase 0-8)

### Daemon Security & Jail
- **Path escape on Windows:** `std::fs::canonicalize` alone is insufficient; must also reject `\\?\UNC\`, junction/symlink targets outside root, reserved device names (`CON`, `NUL`, `AUX`...), trailing dots/spaces, and cross-drive paths. Use a dedicated `jail::resolve(root, user_path)` that canonicalizes both root and target (parent if target doesn't exist) and verifies target starts with root.
- **No shell execution:** `exec` tool must **never** use `Command::new("cmd")` / `powershell` / `sh` / `bash`. Spawn the binary directly with `args[]`; reject any arg containing shell metacharacters (`&&`, `|`, `;`, `` ` ``, `$()`, `>`). Allowlist is mandatory (default: `cargo`, `git`, `npm`, `npx`, `node`, `rustfmt`).
- **Secret redaction before persist:** All tool output (stdout/stderr), diff, review bundle, realtime events, and DB `command.output` must pass through `redact()` + `cap(256 KiB)` **before** serialization. Never log raw output.

### Lease Queue & Idempotency
- **Claim uses `FOR UPDATE SKIP LOCKED` + CTE:** Prevents duplicate claim under concurrency. `seq` column ensures FIFO per step. `idempotency_key` (unique per `(step_id, key)`) guarantees exactly-once enqueue even if daemon retries claim.
- **Lease expiry + reaper = at-most-once for write tools:** Write tools default `max_attempts = 1`. If daemon dies mid-execution, lease expires → reaper marks `failed` (not pending) → no second execution. Read-only tools can have `max_attempts > 1`.
- **Cancellation kills process tree:** On `cancel` run or daemon shutdown, `tokio::process::Command::kill_on_drop(true)` + Windows `taskkill /T /F /PID` ensures no orphan processes.

### Tool Loop Determinism
- **Iteration + token budget + repeat detection are hard limits:** `max_iterations=20`, `max_total_tokens=200_000`, `repeat_threshold=3` identical calls. Exceeding any → run `failed` with clear message, no silent hang.
- **Approval gate blocks enqueue:** `requires_approval=true` commands (FsWrite, Exec, WorktreeRemove, McpCall) are **not** delivered to `claim` until server marks `approved`. Daemon never auto-approves.
- **SSE `delta.tool_calls` reassembly:** Fragmented `arguments` chunks across SSE frames must be concatenated by buffer keyed on `tool_call_index` + `id` before parsing JSON.

### MCP Stdio Client
- **Restart limit + kill on exit:** Each MCP server runs in isolated child process. Max 3 restarts/10min. Daemon shutdown → `kill_on_drop` on all MCP children. No orphan MCP processes.
- **Tool description sanitization:** MCP `tools/list` response descriptions must be sanitized (strip control chars, truncate length) before passing to LLM system prompt to prevent prompt injection.

### Worktree & Verify
- **Max 2 active worktrees per repo:** Enforced at `worktree_create` (count existing `.wt/` dirs with active commands).
- **Verify serialization:** Single mutex per daemon. Concurrent verify requests → 2nd receives `VERIFY_BUSY` (debounce 10s). Timeout 20min per job.
- **Shared `CARGO_TARGET_DIR`:** All worktrees of same repo share `<repo>/../.wt/_target` to avoid duplicate compilation.

### ToS Compliance
- **Default Handoff-only:** Any source with unclear automation/data policy → Handoff-only. Never auto-click, sendkeys, read cookies/session, or hook closed UI apps.
- **One owner per provider:** No rotating accounts/keys to bypass quota. Enforcement is policy-first; runtime guard can be added later.
- **MCP requires per-server audit:** Registry/Protocol ≠ ToS. Each MCP server must be reviewed for license, data flow, and owner approval before automation.

### CI Parity & Anti-Lag
- **Profile debug=1 + package debug=false:** Keeps panic stacktraces for workspace crates while stripping debug symbols from deps (`sqlx`, `tokio`, `axum`) to avoid multi-GB `target/debug`.
- **`.cargo/config.toml` jobs=6 + rust-lld:** Windows linker RAM/IO optimization. CI overrides with `CARGO_BUILD_JOBS=4`.
- **`cargo fmt --all -- --check` + `clippy -D warnings` + `cargo test --workspace` + wasm32 check** are mandatory pre-push. `git push --no-verify` forbidden.

### Audit Fixes (2026-12-03, Phase 9.3)
- **Jail `..` rejection must be parse-time:** Reject ANY `..` path component (split on `/` and `\`) before join/canonicalize. Canonicalization-only defense leaves a TOCTOU window if a symlink is swapped between check and use (`jail.rs::resolve`).
- **Lease expiry must not re-execute mutating tools:** `command_queue::reap_expired` only re-queues read-only/idempotent kinds to `PENDING`; `fs_write`/`exec`/`mcp_call`/`worktree_remove` fail terminally on lease expiry to prevent duplicate side effects even if `max_attempts` is raised.
- **Redaction parity across modules:** `loop_guard::redact_text` (realtime events) must cover the same token prefixes as `redact.rs` — `sk-`, `AIza`, `ghp_`, `gho_`, `ghu_`, `ghs_`, `glpat-`. Divergent redactors leak secrets in the weaker path.
- **No `unwrap()` on filesystem paths:** `file_name()`/`to_str()` on jail/worktree paths must use `ok_or_else(...)?` — empty or non-UTF-8 paths would otherwise panic the daemon.
