# Platform API (Pure Rust Cargo Workspace)

Unified Pure Rust backend (`axum` + `tokio` + `sqlx` + `rapier3d`) serving all platform APIs and realtime game engines from a single binary (`bin/platform-api`).

## Workspace Layout

- `bin/platform-api/`: Sole composition root (`EnvConfig`, lazy `DbPool`, `AuthService`, CORS, security headers, body limits, `/api/health`, `/api/ready`, `/metrics`, graceful `SIGTERM` shutdown).
- `crates/core-common/`: Unified `EnvConfig`, production secret validation, trusted-proxy client IP extraction, constant-time byte comparison, and `ErrorResponse` envelope (`{"detail": "..."}`).
- `crates/core-db/`: `sqlx` PostgreSQL pool (`statement_cache_capacity = 0`, `5..=8` connections for Supabase Supavisor `:6543`), migrations runner, and shared repositories.
- `crates/core-auth/`: Unified Cookie (`devnexus_session`) + Bearer authentication, DB session revocation (`ai_hub_admin_sessions`), password change/OTP reset, cloud save optimistic locking (`anima_cloud_saves`), PBKDF2 constant-time verification, `LoginRateLimiter`, and admin seeding.
- `crates/api-contracts/`: Shared HTTP DTOs with `ts-rs` TypeScript export to `../platform-web/src/types/generated/contracts.generated.ts`.
- `crates/svc-ai-hub/`: AI Hub gateway (`/v1/*`) and admin API (`/api/ai-hub/*`).
- `crates/svc-agentflow/`: AgentFlow DAG orchestration (`/api/admin/agentflow/*`).
- `crates/svc-love-lab/`: Love Lab Studio (`/api/love-lab/*`).
- `crates/svc-versions/`: Version & changelog API (`/api/versions/*`).
- `games/bonkimals/`: `bm-protocol`, `bm-sim` (native `rlib` + `wasm32`), and `bm-realtime` (`/api/bonkimals/*`).
- `games/anima-arena/`: Anima Arena (`/api/battle-pets/*`).
- `games/slither-arena/`: Slither Arena (`/api/slither/*`).
- `migrations/`: Idempotent `sqlx` PostgreSQL migrations (`0001`..`0010+`).

## Quick Start

1. Copy environment template and configure values:
   ```bash
   cp .env.example .env
   ```
2. Run the unified server (connects lazily to `DATABASE_URL` and applies `migrations/` in the background):
   ```bash
   cargo run -p platform-api
   ```
3. Check liveness, readiness, and metrics:
   ```bash
   curl http://127.0.0.1:3000/api/health
   curl http://127.0.0.1:3000/api/ready
   curl http://127.0.0.1:3000/metrics
   ```

## Environment Variables

| Variable | Required | Default | Description |
| --- | --- | --- | --- |
| `PORT` | No | `3000` | HTTP/WebSocket bind port |
| `ENVIRONMENT` | No | `development` | `development` or `production` (enforces non-default >= 32 char secrets in production) |
| `DATABASE_URL` | Prod | - | PostgreSQL connection URL (use Supabase `:6543` pooler in production) |
| `DB_MAX_CONNECTIONS` | No | `8` | Requested pool size (clamped to `5..=8`) |
| `JWT_SECRET` | Prod | Dev fallback | HS256 signing secret (>= 32 chars in production) |
| `BONKIMALS_TICKET_SECRET` | Prod | Dev fallback | HMAC secret for Bonkimals WS tickets (>= 32 chars in production) |
| `CORS_ORIGINS` | No | `http://localhost:3000,http://127.0.0.1:3000,https://*.vercel.app` | Comma-separated exact origins or host wildcards |
| `TRUSTED_PROXIES` | No | Empty | Comma-separated trusted proxy IPs/CIDRs for `X-Forwarded-For` extraction |
| `ADMIN_SEED_USERNAME` | No | - | Optional initial admin username seeded idempotently on startup |
| `ADMIN_SEED_PASSWORD` | No | - | Password for initial seeded admin when `ADMIN_SEED_USERNAME` does not yet exist |

## Verification & CI Parity

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bm-sim --no-default-features --features wasm --target wasm32-unknown-unknown
```
