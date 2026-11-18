---
name: rust-axum-architecture
description: >-
  Authoritative Pure Rust & Axum backend architecture guidelines for platform-api:
  composition root boundaries, Supabase Supavisor :6543 pooler safety, unified
  Cookie+Bearer auth, constant-time security, ts-rs/utoipa contracts, and CI gates.
---

# Pure Rust & Axum Architecture Skill (`platform-api`)

Use this skill for all Rust refactoring, service stabilization, authentication, database migration, and game backend tasks in `C:\laragon\www\platform-api`.

## 1. Crate Dependency & Composition Root Rules

- **`bin/platform-api` is the SOLE Composition Root.**
  - It constructs `EnvConfig`, `DbPool`, `AuthService`, shared middleware, merges every router (`core-auth`, `svc-*`, `games/*`), and runs graceful `SIGTERM` shutdown.
  - **NEVER** allow `games/bonkimals/bm-realtime` (or any game crate) to depend on `svc-ai-hub`, `svc-agentflow`, `svc-love-lab`, `svc-versions`, or sibling game crates.
  - **NEVER** gate non-DB or fallback routes behind `if let Some(db) = ...` so a transient DB cold-start drops entire routers to `404`. Boot lazily with `DbPool::from_url` and handle DB unavailability inside handlers/readiness (`/api/ready` returns `503`).
- **Keep `bm-realtime` Lean & Isolated:**
  - Split HTTP routes, WebSocket lifecycle, room registry (`room_manager.rs`), and per-room `tokio` actor tasks (`match_actor.rs` wrapped in panic isolation / `catch_unwind`) into separate modules `< 400` lines each.

## 2. Supabase Supavisor (`:6543`) & SQLx Rules

- Always configure `PgConnectOptions::statement_cache_capacity(0)` (Supavisor transaction pooler rejects prepared statements across transactions).
- Clamp `max_connections` to `5..=8` and `acquire_timeout` to `10s` for Render + Supabase Free compatibility.
- Use `TIMESTAMPTZ` consistently in all new migrations (`migrations/`). Note that existing Supabase tables created by legacy Alembic (`users.permissions_json`, `anima_cloud_saves.snapshot`, `roles.permissions_json`, `ai_hub_user_quotas.{telemetry_json,quota_windows_json}`) use column type `json` (not `jsonb`), so decode/bind safely via `serde_json::Value` or `sqlx::types::Json<T>` without unsafe `::jsonb` casts.
- Existing Supabase tables for auth & AI Hub include `anima_cloud_saves`, `user_identities`, `roles`, `ai_hub_admin_sessions`, `password_reset_tokens`, `rate_limit_events`, `failed_login_counters`, `ai_hub_workspaces`, `ai_hub_workspace_memberships`, `ai_hub_platform_quota_resets`, `ai_hub_user_quotas`, and `ai_hub_user_quota_agents` — keep new `CREATE TABLE IF NOT EXISTS` migrations 100% compatible with those exact names and column types.
- For existing production databases, never overwrite historical Alembic tables destructively; keep migrations idempotent (`IF NOT EXISTS`) and bridge via `0000_baseline`.

## 3. Unified Auth, Cookies, Password Hashing & Security

- **Single `JWT_SECRET` Source of Truth:** Read `JWT_SECRET` and `BONKIMALS_TICKET_SECRET` through `core_common::EnvConfig`; fail fast on startup when `ENVIRONMENT=production` uses empty or default secrets.
- **Browser Cookie + Bearer Contract (`platform-web` compatibility):**
  - `POST /api/auth/login`, `/register`, `/refresh` must support both JSON Bearer token and `Set-Cookie: devnexus_session=<token>; HttpOnly; Secure; SameSite=None; Path=/` (cross-origin Vercel -> Render).
  - `POST /api/auth/refresh` and `GET /api/auth/me` must check `Authorization: Bearer` first and fall back to the `devnexus_session` cookie.
  - `POST /api/auth/logout` must revoke persisted session state in DB (`ai_hub_admin_sessions`) and emit a `Max-Age=0` `Set-Cookie` to clear `devnexus_session`.
- **Password Verification & Constant-Time Checks:**
  - Support verifying `pbkdf2_sha256$`, legacy `pbkdf2$`, `$2b$`/`$2a$` (bcrypt), and `$argon2id$` hashes; rehash legacy logins to current `pbkdf2_sha256$600000$` or argon2id when migrating.
  - Always use constant-time equality (`subtle::ConstantTimeEq`) for password digests and HMAC ticket signatures — never `==` or `!=` on byte slices.
- **Rate Limiting & CORS:**
  - Extract client IP through `TrustedProxyConfig` rather than blindly trusting the first `X-Forwarded-For` entry.
  - Keep explicit origin allowlists when `allow_credentials(true)` is enabled (never wildcard `*`), and enforce `WsOriginGuard` on every WebSocket upgrade endpoint (`/api/bonkimals/ws/v2`, `/api/battle-pets/ws/*`, `/api/slither/ws/*`, `/api/admin/agentflow/*`).

## 4. Contract-First Parity (`ts-rs` + `utoipa`)

- Keep shared HTTP DTOs and game protocol structs synchronized via `crates/api-contracts` (`utoipa`) and `games/bonkimals/bm-protocol` (`ts-rs`) directly into `platform-web/src/types/generated/` and `src/features/bonkimals/transport/protocol.generated.ts`.
- Never return `todo!()`, `unimplemented!()`, hardcoded fake stats (`pet_count: 0`, `skin_id: "gold"`), or leak internal SQL/panic traces in HTTP responses. Keep the FastAPI error envelope `{"detail": "..."}` consistent where `platform-web` expects it.

## 5. Mandatory Verification Commands

> **Anti-Lag Guardrail (DO NOT REVERT):** Keep `.cargo/config.toml` (`jobs = 6`, `rust-lld.exe`) and `Cargo.toml` dev/test profiles (`debug = 1`, `[profile.dev.package."*"] debug = false`). Run targeted `-p <crate>` commands during parallel worker edits and full `--workspace` gates sequentially.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
cargo build --release --bin platform-api
```
