# Backend Agent Guide (`platform-api` — Pure Rust Target Architecture)

> **Universal Compatibility:** Applies to **all** coding agents (Antigravity/Gemini, Claude Code, OpenAI Codex, Kilo Code, Cursor, Cline, Windsurf, OpenCode, GitHub Copilot). This file is the single authoritative agent policy for all `platform-api` changes.
> **Strategic Direction (100% Pure Rust, Zero Python / No Hybrid):** The backend is migrating completely to a **Pure Rust Cargo Workspace (`axum` + `tokio` + `sqlx` + `rapier3d`)** compiled into a single binary (`bin/platform-api`). Do **not** introduce `PyO3`/`maturin` hybrid bridges or new Python features when building Rust crates; build native Rust crates under `crates/` and `games/` directly.

## 0. Mandatory Skill Loading (Universal Protocol)

Before executing ANY non-trivial task (feature, bug fix, refactor, planning), all agents **MUST** read these skill files in order:
1. Master Workflow: `.agents/skills/superpowers/SKILL.md`
2. Session Bootstrap: `.agents/skills/superpowers/using-superpowers/SKILL.md`
3. Plan Creation: `.agents/skills/superpowers/writing-plans/SKILL.md`
4. Design & YAGNI: `.agents/skills/superpowers/brainstorming/SKILL.md` + `.agents/skills/anti-overengineering/SKILL.md`
5. Systematic Debugging: `.agents/skills/superpowers/systematic-debugging/SKILL.md`

> **Bonkimals Core Architecture & Gap References:**
> - System Index: [`docs/superpowers/SYSTEM_INDEX.md`](./docs/superpowers/SYSTEM_INDEX.md)
> - Gap Master vs Party Animals & Fall Guys: [`docs/superpowers/BONKIMALS_GAP_MASTER.md`](./docs/superpowers/BONKIMALS_GAP_MASTER.md)

## 1. Mandatory Default Execution Workflow (Always-On)

Even when the user prompt does **NOT** specify a skill name, you **MUST** automatically follow this workflow for any non-trivial backend task:

1. **Mandatory Planning with Superpowers (`superpowers:writing-plans` + `anti-overengineering`):**
   - **BẮT BUỘC:** Bất cứ khi nào được yêu cầu tạo kế hoạch (plan, improvement plan, feature plan, roadmap, refactor plan), agent **PHẢI LUÔN LUÔN** kích hoạt và áp dụng kỹ năng `superpowers:writing-plans` (`.agents/skills/superpowers/writing-plans/SKILL.md`) để tạo plan chi tiết trước khi bắt đầu code.
   - **Cấu trúc Plan chi tiết chuẩn Superpowers:**
     - Header: Mục tiêu (Goal), Kiến trúc (Architecture), Công nghệ/Crates (Tech stack), và Tài liệu đặc tả.
     - Phân rã công việc thành các task nhỏ độc lập, theo dõi bằng checkbox (`- [ ]`).
     - Liệt kê chính xác đường dẫn tệp/crates bị ảnh hưởng (tệp mới và tệp sửa đổi).
     - Định rõ kiểm thử TDD cho từng bước (tên file test/module cụ thể, số lượng test case dự kiến, kịch bản test).
     - Lệnh xác minh chi tiết (`cargo test`, `cargo clippy`, `cargo fmt`) và Definition of Done (DoD) rõ ràng cho từng task.
   - Inspect target crates/files, router registrations, schemas/types, callers, and tests first (`token-optimization`).
   - Apply the **Ponytail 7-Rung Ladder of Laziness** (`.agents/skills/anti-overengineering/SKILL.md`): reuse existing crates/services/schemas, use standard library or approved workspace dependencies in `Cargo.toml` (or `requirements.txt` for legacy maintenance), and **never** add unapproved dependencies or speculative abstractions.
   - Formulate a clear step-by-step plan before editing code. For new features or breaking changes, confirm the design/plan with the user first (`superpowers:brainstorming`).
2. **Test-First & Root-Cause Debugging (`superpowers:test-driven-development` + `superpowers:systematic-debugging` + `build-error-resolver`):**
   - For bugs: reproduce the failure with `cargo test`, read the exact compiler/clippy/test diagnostic, isolate the root cause, and apply a minimal surgical fix without refactoring unrelated code.
   - For features: add/update deterministic unit and integration tests covering happy path, validation errors, auth/permission boundaries, and determinism/edge cases.
3. **Verification Loop — Local CI Parity (`verification-loop` + `superpowers:verification-before-completion`):**
   - Run the full Rust CI parity checks locally before committing or pushing (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`).
   - Verify `git diff` contains no secrets, no unintended file edits, and no missing migrations before declaring the task done.
4. **Continuous Learning (`continuous-learning`):**
   - Record any newly discovered backend gotcha or user correction into the relevant `.agents/skills/<skill>/SKILL.md`.

---

## 2. Repo Map (Pure Rust Workspace + Legacy Transition)

Verify these paths before editing and update this section if the repository differs:

### 2.1 Target Pure Rust Workspace (`Cargo.toml` at Root)
- `bin/platform-api/`: Single production binary entrypoint (`axum` + `tokio`) combining all platform and game routers on one port (~30–50 MB RAM on Render Free).
- `bin/af-runtime/`: Local daemon binary (Rust) for AgentFlow tool execution — long-poll claim loop, jailed FS/exec/git/worktree tools, MCP stdio client, verify/review-bundle/handoff, pairing + credential store (Windows `%APPDATA%` ACL).
- `crates/`: Core platform and business domain crates (100% Pure Rust):
  - `crates/core-common/`: Environment config, typed error envelope, UTC datetime helpers, tracing/telemetry.
  - `crates/core-db/`: `sqlx` PostgreSQL/SQLite connection pool, shared repositories, transaction helpers.
  - `crates/core-auth/`: Unified authentication (`/api/auth/login`, `/api/auth/logout`, `/api/auth/me`, `/api/anima/*`), JWT, session cookies, and single-use HMAC/DB ticket nonces.
  - `crates/af-protocol/`: Shared server↔daemon protocol types (`RuntimeCommand`, `ToolKind`, `CommandOutcome`, `ClaimRequest`) + `ts-rs` for potential WASM use.
  - `crates/svc-ai-hub/`: AI Hub admin, universal OpenAI-compatible gateway (`/api/ai-hub/*`, `/v1/*`), SSE streaming, fallback chain & circuit breaker.
  - `crates/svc-agentflow/`: AgentFlow orchestration (`/api/admin/agentflow/*`), typed `enum RunState` DAG runner, realtime run WebSockets, MCP & skills.
  - `crates/svc-love-lab/`: Love Lab Studio routes and session locks (`/api/love-lab/*`).
  - `crates/svc-versions/`: Version and changelog management (`/api/versions/*`).
  - `crates/svc-assets/`: Asset management (stub).
  - `crates/api-contracts/`: Shared DTOs + `ts-rs` TypeScript generator for `platform-web`.
- `games/`: Native Rust game simulation engines, protocols, and realtime WebSocket routers (do **not** place standalone game folders at the repository root):
  - `games/bonkimals/`:
    - `bm-protocol/`: Shared network/snapshot structs + `ts-rs` TypeScript type generator for `platform-web`.
    - `bm-sim/`: Pure Rust `rapier3d` (`enhanced-determinism`) simulation crate — linked natively (`rlib`) into `bm-realtime` and compiled to `bm-sim-wasm` (`wasm-bindgen`) for client-side prediction.
    - `bm-realtime/`: Axum HTTP/WebSocket router, `RoomManager`, host migration, and 60Hz/20Hz match loop mounted at `/api/bonkimals/*` and `/api/bonkimals/*`.
    - `maps/`: Shared JSON arena map definitions (`steaming_dimsum_table.json`, `floating_ducky_tub.json`, etc.).
  - `games/anima-arena/`: Anima Arena / Battle Pets PvP simulation and WebSocket crate (`/api/battle-pets/*`, `/api/anima-arena/*`).
  - `games/slither-arena/`: Slither Arena realtime simulation and WebSocket crate (`/api/slither/*`).
- `migrations/`: `sqlx` SQL migrations (replacing `alembic/`).
- `docs/`: Architecture documents, audits, and master execution plan (`PLATFORM_FULLSTACK_REFACTOR_AND_BONKIMALS_MASTER_PLAN.md`).

### 2.2 Legacy Python Layer (Being Strangled & Removed in Phase 10)
- `app/`: Legacy FastAPI routes (`app/routes/`), services (`app/services/`), models (`app/models/`), and schemas (`app/schemas/`). Kept for API parity reference until all routes are cut over to `bin/platform-api` and `app/` is deleted.
- *(Note: `bonkimals/` at the repository root is being moved into `games/bonkimals/` under the root Cargo workspace).*

---

## 3. Skill Routing (Lazy Loading — Load Only What You Need)

All skills in `.agents/skills/` are formatted in universal Markdown (`SKILL.md`) for all coding agents:

- **Workflow & Planning (Superpowers):** `.agents/skills/superpowers/SKILL.md` (`brainstorming`, `writing-plans`, `test-driven-development`, `subagent-driven-development`, `systematic-debugging`, `requesting-code-review`, `verification-before-completion`, `finishing-a-development-branch`)
- **Quality Gate (ECC Verification Loop):** `.agents/skills/verification-loop/SKILL.md`
- **Anti-Overengineering (Ponytail Ladder):** `.agents/skills/anti-overengineering/SKILL.md`
- **Build / Test / Migration Error Fixing (ECC):** `.agents/skills/build-error-resolver/SKILL.md`
- **Self-Improvement / Instincts (ECC):** `.agents/skills/continuous-learning/SKILL.md`
- **Context & Token Efficiency:** `.agents/skills/token-optimization/SKILL.md`
- **Backend Routes & Services:** `.agents/skills/fastapi-backend/SKILL.md`
- **Pure Rust & Axum Architecture (Target Backend):** `.agents/skills/rust-axum-architecture/SKILL.md`
- **Bonkimals 3D Asset & Active Ragdoll Pipeline:** `.agents/skills/bonkimals-3d-pipeline/SKILL.md`
- **Database & Migrations:** `.agents/skills/sqlalchemy-database/SKILL.md`
- **CORS, Headers, Auth, Env & Secret Safety:** `.agents/skills/security-auth/SKILL.md`
- **Security Scanning (Semgrep / Schemathesis):** `.agents/skills/security-testing/SKILL.md`
- **Code Review:** `.agents/skills/code-review/SKILL.md`
- **Knowledge Graph (Explicit `/graphify` only):** `.agents/skills/graphify/SKILL.md`

---

## 4. Architecture & API Contract Rules (Pure Rust Idioms)

- **Idiomatic Rust over 1:1 Python Translation:** Design internals using Rust `enum` state machines, `trait` abstractions, `tokio` tasks/channels, `DashMap`/`parking_lot`, and `sqlx` queries rather than copying Python dynamic dicts or OOP hierarchies.
- **Strict API Contract Compatibility:** Keep HTTP endpoints, JSON field casing, WebSocket message envelopes, status codes, and error payloads 100% compatible with `platform-web`.
- **Single Source of Truth for Game Protocols:** Define game message/snapshot types in `<game>-protocol` (e.g., `games/bonkimals/bm-protocol`) and export TypeScript bindings via `ts-rs` directly to `platform-web`.
- **Zero Python/FFI Overhead:** Link simulation crates (`bm-sim`, etc.) directly as Rust libraries (`rlib`) into their realtime Axum routers (`bm-realtime`) inside `bin/platform-api`.

## 5. Data, Migration, and Security Rules

- Preserve database compatibility across the transition (`sqlx` migrations in `migrations/`; Alembic in `alembic/` until Phase 10 cutover).
- Do not delete a table, column, endpoint, or stored data merely because a frontend page was removed (except explicitly retired features like `Faction Survival Warfare` and `Pet World`, which are approved for full removal).
- Keep secrets, credentials, tokens, account IDs, production URLs, and API keys out of source.
- Do not print or log a complete `DATABASE_URL`, credentials, authorization headers, or service-account data.
- `POST /api/auth/login` is the unified login endpoint; preserve its contract in `crates/core-auth`.

## 6. Realtime & Game Simulation Boundary

- `bin/platform-api` (Axum) serves all active HTTP and WebSocket endpoints in a single Rust process:
  - Bonkimals: `/api/bonkimals/*` (`games/bonkimals/bm-realtime` + `bm-sim`).
  - Anima Arena / Battle Pets: `/api/battle-pets/*` and `/api/anima-arena/*` (`games/anima-arena`).
  - Slither Arena: `/api/slither/*` (`games/slither-arena`).
- WebSocket tickets use persisted, single-use ticket nonce validation (`bonkimals_ticket_nonces`).
- Physics simulations (`bm-sim` with `rapier3d` `enhanced-determinism`) must remain deterministic across native server (`x86_64`/`aarch64`) and browser (`wasm32-unknown-unknown`).

## 7. Operational Guardrails & Completion Criteria

- Avoid generated and heavy paths: `target/`, `**/target/`, `venv/`, `.venv/`, `__pycache__/`, `.pytest_cache/`, `.mypy_cache/`, `.ruff_cache/`, `node_modules/`, `*.pyc`, local `.db` files.
- Verified Rust CI parity commands (mirrors `.github/workflows/rust-ci.yml`, mandatory before commit/push):
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown`
- **Protocol & WASM Sync (`ts-rs` / `wasm-pack`):**
  - When modifying `games/bonkimals/bm-protocol` or `bm-sim`, regenerate TypeScript bindings / WASM artifacts into `../platform-web/` and run `npm run verify:ci` inside `../platform-web/` before committing/pushing.
- **Git Hook Enforcement:**
  - `.githooks/pre-push` (mirrored to `.git/hooks/pre-push`) enforces Rust CI parity before push. Activate tracked hooks with `git config core.hooksPath .githooks`.
- **Local Resource & Anti-Lag Guardrails (DO NOT REVERT):**
  - Keep `.cargo/config.toml` (`[build] jobs = 6` and `[target.x86_64-pc-windows-msvc] linker = "rust-lld.exe"`; CI overrides via `CARGO_BUILD_JOBS: 4` in `.github/workflows/rust-ci.yml`).
  - Keep `Cargo.toml` `[profile.dev]` (`debug = 1`), `[profile.dev.package."*"]` (`debug = false`), and `[profile.test]` (`debug = 1`) — never revert to `debug = true`, and never downgrade `[profile.release]` (`lto = "fat"`, `codegen-units = 1`, `strip = true`).
  - Keep `.vscode/settings.json` (`rust-analyzer.cargo.targetDir: true`, `CARGO_BUILD_JOBS: "4"`) so IDE checks do not contend with terminal/`pre-push` builds.
  - During parallel subagent edits (`Phase B`), run targeted `-p <crate>` checks (`cargo check -p <crate>`, `cargo test -p <crate>`); reserve full `--workspace` checks for sequential `Phase C` / `pre-push`.
- **Completion Criteria:**
  - Rust crates, routes, protocol schemas (`ts-rs`), and DB queries agree with `platform-web`.
  - All Rust CI parity checks (`fmt`, `clippy -D warnings`, `cargo test --workspace`, `wasm32` check) pass locally before pushing (`git push --no-verify` is forbidden).
  - No secret, internal panic/exception, raw SQL, or unsafe provider response is exposed.

## 8. Conventions established (current session)

- **Ticket signing without panics:** `core-auth::sign_ticket_payload` and `verify_and_consume_ticket` now propagate HMAC construction errors via `?` (`AuthError::TokenGeneration`) instead of `.expect()`/`.unwrap()` (Phase 1).
- **`is_latest` conflict retry:** `svc-versions::create_version` retries specifically on the `uq_versions_product_single_latest` partial-unique conflict; a `(product_slug, version_number)` duplicate fails fast (Phase 1).
- **No write on GET:** `svc-versions::latest_version` backfills `download_url` in memory only and never persists on a read path (Phase 1; locked in by regression test).
- **Auth store matrix:** documented at `docs/AUTH_STORE_MATRIX.md` (which token/credential authorizes which route, backend + frontend) (Phase 7).
