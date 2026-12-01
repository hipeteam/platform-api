# Technical Audit — FastAPI Backend

**Repository:** `C:\Projects\dev-tool-platform\platform-api`
**Audit date:** 2026-11-12
**Status:** Findings derived from direct source reads. UNKNOWNS marked explicitly.
**Classification:** Each finding is FACT (directly observed), ASSUMPTION (reasonable inference), or RECOMMENDATION (auditor opinion).

---

## 1. Architecture Assessment

### 1.1 Application Structure (FACT)

The application follows a layered architecture with clear separation:

```
Entry points (main.py, run.py, app/main.py)
    ↓
Middleware (rate limiting, CORS, security headers, request ID)
    ↓
Routers (app/routes/*) — thin handlers, delegate to services
    ↓
Services (app/services/*) — business logic, domain operations
    ↓
Models (app/models/*) — SQLAlchemy ORM definitions
    ↓
Database (SQLite dev / PostgreSQL prod) via Alembic migrations
```

**Assessment:** The layered structure is sound and follows FastAPI best practices. Route handlers are thin and delegate to service layer. FACT: `app/main.py:166-178` registers all routers with `/api` prefix (except gateway and realtime_ops which have no prefix or their own).

### 1.2 App Factory Pattern (FACT)

`create_app()` in `app/main.py:80` accepts `Settings` and `Engine` parameters, enabling dependency injection for testing. FACT: `conftest.py` uses this pattern with `create_app(app_settings=..., db_engine=...)`.

**Assessment:** Excellent testability. The factory pattern allows overriding settings and database engine per test.

### 1.3 Middleware Stack (FACT)

Order of middleware application (inner to outer):
1. `rate_limit_middleware` — `app/main.py:138`
2. `add_security_headers` — `app/main.py:140-154` (X-Request-ID, nosniff, DENY, CSP)
3. `CORSMiddleware` — `app/main.py:156-164`

**Assessment:** Security headers applied after rate limiting means rate-limited responses also get security headers. Good defense-in-depth. CSP is `default-src 'self'` which is restrictive but may need adjustment for frontend assets.

### 1.4 Lifespan Management (FACT)

`app/main.py:86-107`:
- Validates production settings on startup
- Connects to database (`SELECT 1`)
- Starts Faction Survival tick task (30 Hz)
- Cancels tick task and shuts down room manager on exit

**Assessment:** Clean startup/shutdown. The 30 Hz tick loop is in-process only — no distributed coordination. FACT: `app/main.py:198-212` shows `_run_faction_survival_ticks` running at `1/30` second interval.

---

## 2. Code Quality Review

### 2.1 Type Hinting (ASSUMPTION)

Python files use type hints extensively (e.g., `app/services/ai_hub/orchestration.py`, `app/services/ai_hub/usage.py`, `app/services/ai_hub/routing.py`). No type checker is configured (per `docs/ui-implementation-baseline.md`).

**Assumption:** Type hints are present but not enforced. Adding mypy/pyright would catch type errors early.

### 2.2 Error Handling (FACT)

- `app/services/ai_hub/orchestration.py:50-51`: Raises `RuntimeError` when account selection is blocked — no custom exception hierarchy.
- `app/services/ai_hub/workspaces.py:51`: Raises `PermissionError` for workspace access denied — converted to HTTP 403 in `require_workspace_role`.
- `app/security.py`: Rate limit middleware — implementation not fully read.
- `app/main.py:144-148`: Returns 413 JSON for oversized request bodies.

**Assessment:** Error handling is inconsistent — mix of `RuntimeError`, `PermissionError`, `HTTPException`. No standardized error envelope observed across all domains. RECOMMENDATION: Create a custom exception hierarchy with standardized error responses.

### 2.3 Logging and Observability (FACT)

`app/observability.py` provides:
- `configure_logging()` — JSON logging setup
- `record_event()` — Counter metrics
- `Timer` — timing context manager

FACT: Events recorded include `database_connecting`, `database_connected`, `database_connection_failed`, `cors_configured`, `faction_survival_tick_failed`.

**Assessment:** Structured JSON logging is good. Metrics are in-memory only (Counter, Timer). No external metrics export (Prometheus, etc.) observed.

### 2.4 Security Headers (FACT)

Every HTTP response receives:
- `X-Request-ID` (uuid4 or from header)
- `X-Content-Type-Options: nosniff`
- `X-Frame-Options: DENY`
- `Content-Security-Policy: default-src 'self'`

**Assessment:** Strong baseline security headers. CSP may need refinement for frontend asset loading.

---

## 3. Security Audit

### 3.1 Authentication (FACT)

**AI Hub identity:** `app/services/ai_hub/security.py` defines `AuthenticatedIdentity` and `require_identity` dependency. `UnconfiguredIdentityVerifier` returns 503 until OIDC/JWT configured. FACT: `test_ai_hub_security_boundary.py:27-35` verifies fail-closed behavior.

**Admin sessions:** `AdminSessionVerifier` persists hashed bearer tokens in DB with in-memory cache. FACT: `test_ai_hub_admin_auth.py:40-78` tests full login/logout flow with cookie (`secure`, `samesite=none`).

**Gateway API keys:** `aikh_*` prefix, SHA-256 hashed. FACT: `app/services/ai_hub/gateway_keys.py`.

**Assessment:** Authentication is well-designed but incomplete — identity provider not configured in production. Fail-closed is the correct default.

### 3.2 Authorization (FACT)

Workspace membership + role-based access control in `app/services/ai_hub/workspaces.py`. Admin users can auto-grant themselves owner role on any workspace (lines 32-49).

**Assessment:** Admin escalation path exists — intentional for dev/admin workflow but should be audited for production.

### 3.3 CORS (FACT)

`app/config/cors.py`:
- `parse_allowed_origins()` rejects wildcards (`*`) and paths (`https://example.com/path`)
- `normalize_origin()` strips paths, normalizes case/port, rejects `null` and userinfo
- `is_origin_allowed()` checks exact match with default port normalization

FACT: `test_cors.py` validates all these behaviors including WebSocket origin rejection.

**Assessment:** Excellent CORS implementation — strict allowlist, no wildcards, path rejection.

### 3.4 Secrets Management (FACT)

- `.env` contains a Supabase connection string with username and password (line 3) — **CREDENTIAL EXPOSED IN REPO**
- `EnvironmentSecretProvider` uses `env://VARIABLE_NAME` references — raw values never enter persistence
- `UnconfiguredSecretProvider` raises RuntimeError (fail-closed)

**Assessment:** `.env` with production credentials should not be committed. RECOMMENDATION: Remove `.env` from version control, add to `.gitignore`, use secret manager in production.

### 3.5 Rate Limiting (FACT)

`app/security.py` — in-memory per-process rate limit middleware. Not shared across workers/instances.

**Assessment:** Ineffective in multi-worker production (gunicorn with 4 workers per STRUCTURE.md). RECOMMENDATION: Redis-backed distributed rate limiting.

### 3.6 Path Traversal Protection (FACT)

`app/integrations/capital_flow/storage.py` — `RawArtifactStorage.put()` rejects `../` suffixes. FACT: `test_capital_flow_security.py:9-11` verifies this.

**Assessment:** Good defense against path traversal attacks.

### 3.7 HTTP Client Security (FACT)

`app/integrations/capital_flow/http.py` — HTTPS-only, allowlisted hosts. FACT: `test_capital_flow_security.py:14-16` verifies allowlist enforcement.

**Assessment:** Prevents SSRF and unencrypted external calls.

### 3.8 Production Settings Validation (FACT)

`validate_production_settings()` in `app/main.py:56-77` rejects:
- SQLite in production
- Missing/weak faction survival ticket secret (< 32 chars or "placeholder")
- Missing or non-HTTPS CORS origins
- Unparseable CORS origins

**Assessment:** Strong production guardrails. Prevents accidental insecure deployment.

---

## 4. Performance Assessment

### 4.1 Database (FACT)

- SQLAlchemy 2.0+ with `sessionmaker(autoflush=False, expire_on_commit=False)`
- `get_db` dependency yields sessions
- SQLite default, PostgreSQL via `DATABASE_URL`
- Alembic migrations for schema management

**Assessment:** Standard SQLAlchemy setup. No connection pooling configuration observed beyond SQLAlchemy defaults. `echo` not explicitly configured.

### 4.2 Caching (FACT)

- In-memory rate limiting only (`app/security.py`)
- In-memory AI Hub admin session cache (`AdminSessionVerifier`)
- In-memory Faction Survival rooms (`FactionSurvivalRoomManager`)
- No Redis, no Memcached, no application-level query cache

**Assessment:** No distributed cache. All caching is per-process. RECOMMENDATION: Add Redis for session caching and rate limiting in production.

### 4.3 Async/Sync (FACT)

- `create_app` lifespan is async
- Faction Survival tick loop is async (30 Hz)
- WebSocket endpoints are async
- Most service methods are synchronous (SQLAlchemy sync Session)
- `call_with_controlled_retry` and `call_with_timeout` in `app/services/ai_hub/providers/service.py` suggest async provider calls

**Assessment:** Mixed sync/async pattern. Service layer is mostly synchronous (blocking DB calls), which could limit throughput under load.

### 4.4 Pagination (UNKNOWN)

No explicit pagination patterns observed in reviewed code. RECOMMENDATION: Verify pagination implementation across list endpoints.

### 4.5 Query Optimization (UNKNOWN)

No `selectinload`, `joinedload`, or query hints observed. RECOMMENDATION: Review for N+1 query issues.

---

## 5. Testing Assessment

### 5.1 Test Infrastructure (FACT)

- `pytest.ini` — pytest configuration
- `conftest.py` — TestClient fixture, sqlite in-memory DB, `create_app` override
- Test command: `python -m pytest -q -p no:cacheprovider tests`

FACT: ~30+ test files covering all major domains.

### 5.2 Test Coverage by Domain

| Domain | Test files | Coverage assessment |
|---|---|---|
| Version Management | test_versions_api.py | Good |
| AI Hub | test_ai_hub_security_boundary.py, test_ai_hub_admin_auth.py, test_opencode_gateway_contract.py | Good for auth/security |
| Capital Flow | test_capital_flow_*.py (7 files) | Good |
| Faction Survival | test_faction_survival_*.py (5 files) | Good |
| Realtime Scheduler | test_realtime_scheduler.py, test_realtime_ops.py | Good |
| CORS | test_cors.py | Good |
| Love Lab / Pet World | test_love_and_pet_api.py | Basic |
| Slither Arena | test_slither_arena_api.py | Basic |
| System Users | test_system_users.py | Basic |
| Anima Accounts | test_forgot_password.py | Basic |
| Production settings | test_production_settings.py | Good |
| Observability | test_observability.py | Basic |

### 5.3 Coverage Gaps (ASSUMPTION)

- No direct tests for `pet_world/engine.py` or `pet_world/battle_engine.py`
- No direct tests for `anima_save_guard.py`
- No direct tests for `google_drive_service.py`
- No direct tests for `platform_quota_resets.py` API
- No direct tests for `jobs.py` state machine
- Migration downgrade not explicitly tested
- No load/performance tests
- No security penetration tests

**Assessment:** Good unit test coverage for core domains. Missing integration tests and performance tests.

### 5.4 Batch 4: Security, Observability, and Email (FACT)

Batch 4 changes implemented during 2026-11-12:

| Item | Status | Summary | Evidence |
|---|---|---|---|
| M4 | COMPLETED | `tests/test_security_regression.py` — 23 tests covering auth (missing/invalid/expired credentials, fail-closed AI Hub, forgot-password 404), authorization (admin routes without role, claim-starter/save require auth), input validation (invalid email/password/OTP, oversized snapshot, missing fields, invalid JSON), secrets (no stack traces, no secrets in health/ready), rate limiting (health exempt), concurrency (unique request IDs). All pass. | `tests/test_security_regression.py` |
| M5 | NOT_REQUIRED | Google Drive integration not implemented. Evidence: no Google packages in requirements files; no internal imports of `google_drive_service`; `MIGRATION_GUIDE.md` says "no longer using Google Drive"; `migrate_to_github.py` drops `google_drive_file_id` column; `FEATURE_INVENTORY.md` says "Not wired to routes"; active version flow uses GitHub release URLs. | `MIGRATION_GUIDE.md`, `migrate_to_github.py`, `FEATURE_INVENTORY.md`, `requirements*.txt` |
| M6 | COMPLETED | `app/services/email_provider.py` — abstract `EmailProvider` base class; `app/services/smtp_email.py` — `SmtpEmailProvider` with STARTTLS, timeout, config error handling; `app/services/otp_email.py` — refactored to use `SmtpEmailProvider` with `get_email_provider()`; `tests/test_email_provider.py` — 12 mock-based tests (no real SMTP). All pass. | `app/services/email_provider.py`, `app/services/smtp_email.py`, `app/services/otp_email.py`, `tests/test_email_provider.py` |
| M8 | COMPLETED | `app/security.py` — `sanitize_request_id()` with `_REQUEST_ID_RE` regex (UUID or 8-128 char alphanumeric), `uuid4` fallback for invalid/missing IDs. `app/main.py` — uses `sanitize_request_id`, `record_event` calls with `request_id` for `request_started`/`request_too_large`/`request_completed`. | `app/security.py`, `app/main.py` |
| M10 | COMPLETED | `/api/health` remains pure liveness (no DB query). `/api/ready` returns structured `{"status", "service", "checks"}` with database and migrations checks; optional deps (Redis, Google Drive, email) not reported as failures; no secrets leaked. | `app/main.py` |

Full regression suite: 229 passed, 3 deselected. Ruff: clean on all new/changed files (pre-existing violations only). Mypy: clean on new service files; pre-existing SQLAlchemy Column type errors only on `app/security.py` and `app/main.py`.

---

## 6. Infrastructure & Deployment

### 6.1 Docker (FACT)

- `Dockerfile` — container image definition
- `docker-compose.yml` — database + backend + scheduler services

**Assessment:** Containerized deployment supported. Content of Dockerfile not fully reviewed.

### 6.2 Migrations (FACT)

5 Alembic migrations:
1. `202611100001_initial_production_schema.py` — initial schema
2. `202611100002_seed_initial_production_data.py` — seed data
3. `202611100003_ai_hub_admin_sessions.py` — AI Hub admin sessions
4. `202611100004_password_reset_tokens.py` — password reset tokens
5. `202611100005_faction_survival_ticket_nonces.py` — faction survival nonces

`alembic/env.py` imports all model modules for autogenerate metadata.

**Assessment:** Migration history is linear and well-organized. Readiness endpoint checks migration version (`app/main.py:188-192`).

### 6.3 Environment Configuration (FACT)

- `.env.example` — template (no secrets)
- `.env` — contains production Supabase credentials (**should not be committed**)
- `requirements.txt` — production dependencies
- `requirements-dev.txt` — dev/test dependencies

**Assessment:** `.env` with credentials is a security concern. `.env.example` is the correct pattern for templates.

### 6.4 Process Management (FACT)

- Development: `uvicorn main:app --reload`
- Production (per STRUCTURE.md): `gunicorn app.main:app -w 4 -k uvicorn.workers.UvicornWorker`
- Render: `uvicorn main:app --host 0.0.0.0 --port $PORT`

**Assessment:** Multiple deployment options documented. Gunicorn with 4 workers recommended for production but in-memory rate limiting won't work across workers.

---

## 7. Data Model Assessment

### 7.1 Models (FACT)

Models imported in `app/main.py:16-23`:
- `version` — version management
- `ai_hub` — UserIdentity, Workspace, WorkspaceMembership, ProviderAccount, CredentialReference, RoutingPolicy, ActivityEvent, UsageEvent, PlatformQuotaReset
- `capital_flow_persistence` — DataSource, Dataset, Series, Observation
- `love_pet` — Love Lab pets
- `battle_pet` — Battle pets
- `slither_arena` — Slither arena records
- `anima_account` — Anima accounts
- `system_user` — System users

FACT: `app/database/session.py` defines `Base` and all models register with `Base.metadata`.

**Assessment:** Comprehensive model coverage across all domains. All models properly registered with SQLAlchemy metadata.

### 7.2 Migrations (FACT)

All 5 migrations reviewed. Initial schema creates all core tables. Subsequent migrations add AI Hub sessions, password reset tokens, and faction survival nonces.

**Assessment:** Migration sequence is logical. No destructive migrations observed.

---

## 8. API Design Assessment

### 8.1 Route Organization (FACT)

All routers registered in `app/main.py:166-178`:
- `versions.router` → `/api`
- `capital_flow.router` → `/api`
- `ai_hub.router` → `/api`
- `gateway.router` → (no prefix, likely `/v1`)
- `love_lab.router` → `/api`
- `pet_world.router` → `/api`
- `battle_pets.router` → `/api`
- `faction_survival.router` → `/api`
- `realtime_ops.router` → (no prefix, likely `/api/scheduler`)
- `slither_arena.router` → `/api`
- `anima_accounts.auth_router` → `/api`
- `anima_accounts.accounts_router` → `/api`
- `anima_accounts.router` → `/api`

**Assessment:** Consistent `/api` prefix for most routers. Gateway and realtime_ops have different prefix patterns — verify for consistency.

### 8.2 Error Envelope (UNKNOWN)

No standardized error envelope observed. FastAPI default HTTPException returns `{"detail": "..."}`. RECOMMENDATION: Standardize error response format.

### 8.3 Authentication Patterns (FACT)

- AI Hub: `Depends(require_identity)` — bearer token
- Gateway: API key auth (`aikh_*` prefix)
- Admin sessions: cookie + bearer token
- Anima: OTP/password reset

**Assessment:** Multiple auth patterns coexist. Consider unifying under a single authentication dependency.

---

## 9. Summary of Top Problems

| # | Problem | Severity | Type | Evidence |
|---|---|---|---|---|
| 1 | `.env` contains production Supabase credentials | High | Security | `.env:3` |
| 2 | AI Hub identity fail-closed (503) until OIDC/JWT configured | High | Functional | `app/services/ai_hub/security.py` |
| 3 | No formatter, linter, or type checker configured | Medium | Code Quality | `docs/ui-implementation-baseline.md` |
| 4 | In-memory rate limiting not distributed | Medium | Performance | `app/security.py` |
| 5 | No distributed cache (Redis, etc.) | Medium | Performance | No cache infrastructure observed |
| 6 | Love Lab default password "1997" | Medium | Security | `app/services/love_lab/security.py` |
| 7 | Inconsistent error handling (RuntimeError, PermissionError, HTTPException) | Low | Code Quality | Multiple service files |
| 8 | No standardized error envelope | Low | API Design | No error envelope pattern observed |
| 9 | Migration downgrade not explicitly tested | Low | Testing | test files sampled |
| 10 | Capital Flow Radar read-only, no live ingestion | Medium | Functional | `app/integrations/capital_flow/` |

---

## 10. Evidence State

All findings above are FACT (directly observed from source code) unless marked ASSUMPTION or RECOMMENDATION. File references use `file_path:line_number` format. No secrets are exposed in this document (`.env` contents referenced but not reproduced). No external APIs were called.

---

## Batch 5: Observability, Operational Reliability & API Governance (implemented 2026-11-12)

**Status:** IMPLEMENTED for L1/L3/L4/L5/L6/L7 and app-side optional exporter for L2 in targeted scope. **Full test-suite verification incomplete in this session** (run interrupted/timeout before final summary; one mid-run failure marker observed, cause not captured). Ruff/mypy not executed (modules unavailable in active environment).

| Item | Classification | What existed before | Changes | Evidence | Targeted tests |
|---|---|---|---|---|---|
| L3 Structured logging | IMPLEMENTED | `app/observability.py` JSON allowlisted event logger; middleware emitted basic request events and reused Batch 4 sanitized request ID. No formatter with timestamp/log_level/logger_name/message+request fields, no configurable JSON/readable modes, no redaction helper, no exception traceback helper, no duration/route-template request logs. | Added JSON/readable formatters, `configure_logging` (env/flag aware), centralized redaction (`redact_value`, `redact_headers`) for sensitive keys/headers/nested payloads (password/secret/token/api key/authorization/cookie/session/otp/credential/private key/database URL, bearer/basic), `record_exception` with traceback, request middleware logs `request_started`/`request_completed`/`request_too_large`/`request_failed` with `request_id`, `method`, route-template `path`, `status_code`, `duration_ms` (no bodies by default), exception handlers log exceptions with request context. Legacy `record_event` allowlist contract preserved. | `app/observability.py`, `app/main.py`, `app/security.py` | `tests/test_observability.py`, `tests/test_batch5_observability_reliability.py`, `tests/test_security_regression.py` (targeted pass) |
| L4 Graceful shutdown | IMPLEMENTED | Lifespan started DB check + faction-survival tick task; shutdown cancelled task, called room manager shutdown and disposed engine once. No bounded timeout/guarded per-resource logging. | Lifespan shutdown: cancel owned tick task, bounded wait/timeout (`shutdown_timeout_seconds`), timeout/cancel handling, log progress, guarded `FactionSurvivalRoomManager.shutdown()`, single `dispose_engine()` with guarded error logging; does not mask original app exceptions; repeated shutdown safe. Tick loop treats cancellation correctly. | `app/main.py`, `app/config/settings.py`, `app/database/session.py`, `app/services/faction_survival/room_manager.py` (inspected, reused) | `tests/test_batch5_observability_reliability.py` (targeted pass) |
| L2 Prometheus metrics | IMPLEMENTED (app-side, optional) | In-memory counters/timer only; no `/metrics`. No Prometheus server/Grafana/Redis infra. | Added dependency-free Prometheus-compatible registry/exporter with bounded labels only (`method`, route template, `status_code`) and in-progress gauge; `/metrics` exposed only when `FEATURE_METRICS_ENABLED && METRICS_ENDPOINT_ENABLED` (default off). No dynamic IDs/raw paths/query/body/PII labels. No infra changes. | `app/metrics.py`, `app/main.py`, `app/feature_flags.py`, `app/config/settings.py` | `tests/test_batch5_observability_reliability.py` (targeted pass) |
| L1 Response compression | IMPLEMENTED | No compression middleware. | Added framework `GZipMiddleware` gated by `FEATURE_COMPRESSION_ENABLED` (default true) with `COMPRESSION_MINIMUM_SIZE`; respects client encoding/Vary via Starlette. No custom compression; WebSockets/streaming/error responses verified compatible in targeted tests. | `app/main.py`, `app/config/settings.py`, `.env.example` | `tests/test_batch5_observability_reliability.py` (targeted pass) |
| L5 Feature flags | IMPLEMENTED | Typed `Settings` existed; no Batch 5 flags/module. | Added typed env-driven flags with safe defaults/validation and `FeatureFlags` helper: `feature_structured_logging`, `feature_metrics_enabled`, `metrics_endpoint_enabled`, `feature_compression_enabled`, `compression_minimum_size`, `shutdown_timeout_seconds`, `log_format`, `log_level`. Independent flags; disabled metrics not exposed; no runtime mutation. Documented placeholders added to `.env.example`. | `app/config/settings.py`, `app/feature_flags.py`, `app/main.py`, `.env.example` | `tests/test_batch5_observability_reliability.py` (targeted pass) |
| L6 API deprecation headers | IMPLEMENTED (mechanism only) | No deprecation mechanism; no approved deprecated routes. | Added reusable `app/deprecation.py` (`DeprecationInfo.apply` / `apply_deprecation`) for per-route `Deprecation`, optional `Sunset` (only when set), successor `Link`, note header. No live routes marked deprecated; no contract/path/schema changes. | `app/deprecation.py`, `tests/test_batch5_observability_reliability.py` | `tests/test_batch5_observability_reliability.py` (targeted pass) |
| L7 OpenAPI validation | IMPLEMENTED | No OpenAPI validation tests. | Added automated tests for OpenAPI generation/JSON serialization, required metadata/paths, unique operation IDs, resolvable `$ref` components, representative schemas, no duplicate paths. No manual rewrite/contract changes. | `tests/test_batch5_observability_reliability.py` | `tests/test_batch5_observability_reliability.py` (targeted pass) |

**New env vars:** `FEATURE_STRUCTURED_LOGGING`, `LOG_FORMAT`, `LOG_LEVEL`, `FEATURE_METRICS_ENABLED`, `METRICS_ENDPOINT_ENABLED`, `FEATURE_COMPRESSION_ENABLED`, `COMPRESSION_MINIMUM_SIZE`, `SHUTDOWN_TIMEOUT_SECONDS` (placeholders in `.env.example`).
**New dependencies:** none.
**Operational gaps:** Prometheus scraping/Grafana/dashboards not deployed or verified; Redis-backed distributed rate limiting/cache still blocked (H2/H3).
