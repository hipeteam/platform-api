# Platform API (`platform-api` — Pure Rust) — Universal Agent Instructions (Claude Code / Codex / Gemini / Kilo / Cursor)

## 🔑 Skill Loading — Read Before Starting Any Task

Before executing ANY non-trivial task (feature, bug fix, refactor, planning), read these skill files IN ORDER:
1. `.agents/skills/superpowers/SKILL.md` — master agentic workflow (auto-triggered)
2. `.agents/skills/superpowers/using-superpowers/SKILL.md` — session bootstrap

For planning tasks: `.agents/skills/superpowers/writing-plans/SKILL.md`
For new features: `.agents/skills/superpowers/brainstorming/SKILL.md`
For debugging: `.agents/skills/superpowers/systematic-debugging/SKILL.md`

Read and strictly follow [`AGENTS.md`](./AGENTS.md).

## Mandatory Default Workflow (Even When No Skill Is Named in Prompt)
1. **Plan First (`superpowers:writing-plans` + `anti-overengineering`):**
   - Never write production code before inspecting target crates/schemas/callers and formulating a step-by-step plan.
   - Follow the **Ponytail 7-Rung Ladder** (`.agents/skills/anti-overengineering/SKILL.md`): reuse existing workspace crates, services, and `Cargo.toml` dependencies, and do not add unapproved dependencies.
2. **Test-First / Reproduce First (`superpowers:test-driven-development` + `superpowers:systematic-debugging` + `build-error-resolver`):**
   - Reproduce bugs with a failing `cargo test` before applying a minimal surgical fix.
   - Write/update `cargo test` unit and integration tests for new routes, services, protocol schemas, and auth boundaries.
3. **Verification Loop (`verification-loop` — Local CI Parity Before Commit/Push):**
   - Run all Rust CI parity checks locally before committing or pushing:
     - `cargo fmt --all -- --check`
     - `cargo clippy --workspace --all-targets -- -D warnings`
     - `cargo test --workspace`
     - `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`
   - Audit `git diff` for secrets, missing `migrations/*.sql` SQLx migrations, or unintended edits before completing the task.
4. **Continuous Learning (`continuous-learning`):**
   - Record non-trivial bug root causes and user corrections into the relevant `.agents/skills/<skill>/SKILL.md`.

## Available Universal Skills (`.agents/skills/`)
- `superpowers`: Structured lifecycle (`brainstorming`, `writing-plans`, `test-driven-development`, `subagent-driven-development`, `systematic-debugging`, `requesting-code-review`, `verification-before-completion`, `finishing-a-development-branch`).
- `verification-loop`: 6-phase quality gate (`fmt` -> `clippy` -> `test` -> `wasm32 check` -> `migrations/protocol sync` -> `diff audit`) before completion.
- `anti-overengineering`: Ponytail 7-rung YAGNI & simplicity guardrail.
- `build-error-resolver`: Minimal-diff resolution for Cargo compile, clippy, SQLx migration, `ts-rs`, and `wasm32` build errors.
- `continuous-learning`: Persist lessons learned and project instincts.
- `token-optimization`: Focused search-first context management.
- `security-auth`: CORS, headers, unified auth (`/api/auth/login`), rate limits, and secret safety.
- `security-testing`: Security scanning, API fuzzing, and auth boundary tests.
- `code-review`: Severity-ordered diff and architecture review.
