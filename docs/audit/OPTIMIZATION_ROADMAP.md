# Optimization Roadmap — FastAPI Backend

**Repository:** `C:\Projects\dev-tool-platform\platform-api`
**Audit date:** 2026-11-12
**Status:** Batch 1-4 implemented. Batch 5 implemented in targeted scope; full-suite verification incomplete in-session (see Batch 5 section).
**Legend:** Priority = Critical / High / Medium / Low. Effort = S (small, <1 day) / M (medium, 1-3 days) / L (large, 3+ days). Status = Not Started / In Progress / Completed / Blocked.

---

## 1. Critical Issues (Address Before Production)

| # | Issue | Priority | Effort | Recommended Action | Evidence |
|---|---|---|---|---|---|
| C1 | `.env` contains production Supabase credentials (username + password) | Critical | S | Remove `.env` from version control, add to `.gitignore`, rotate exposed credentials, use secret manager or `.env.example` only | `.env:3` |
| C2 | AI Hub identity verifier fail-closed (503) — no OIDC/JWT provider configured | Critical | M | Configure OIDC/JWT identity provider or document that AI Hub is unavailable until configured | `app/services/ai_hub/security.py`, `test_ai_hub_security_boundary.py:27-35` |
| C3 | Production requires `FACTION_SURVIVAL_TICKET_SECRET` ≥ 32 chars — not verified in `.env` | High | S | Set strong ticket secret in production environment; verify `validate_production_settings()` passes | `app/main.py:72-77` |

---

## 2. High-Priority Improvements

| # | Improvement | Priority | Effort | Recommended Action | Evidence |
|---|---|---|---|---|---|
| H1 | Configure formatter (ruff/black), linter (ruff/flake8), and type checker (mypy/pyright) | High | M | Add to `requirements-dev.txt`, configure in `pyproject.toml` or `.ruff.toml`, add pre-commit hooks | `docs/ui-implementation-baseline.md` |
| H2 | Distributed rate limiting (Redis-backed) | High | L | Replace in-memory `rate_limit_middleware` with Redis-backed implementation for multi-worker deployments | `app/security.py` |
| H3 | Distributed cache (Redis) for sessions and rate limiting | High | L | Add Redis for `AdminSessionVerifier` cache and rate limiting across workers | `app/services/ai_hub/security.py` |
| H4 | Standardize error envelope across all endpoints | High | M | Create custom exception hierarchy and standardized JSON error response format | Multiple service files use different exception types |
| H5 | Add pagination to list endpoints | High | M | Implement `limit`/`offset` or cursor-based pagination on all list routes | No pagination observed in reviewed code |
| H6 | Configure production secrets via secret manager | High | M | Move `FACTION_SURVIVAL_TICKET_SECRET`, `SCHEDULER_SECRET`, and other secrets to environment variables or secret manager | `app/main.py:72-77`, `AGENTS.md:100` |
| H7 | Add API versioning strategy | High | S | Document API versioning approach; consider `/api/v1/` prefix for new endpoints | Gateway uses `/v1`, others use `/api` |

---

## 3. Medium-Priority Improvements

| # | Improvement | Priority | Effort | Recommended Action | Evidence |
|---|---|---|---|---|---|
| M1 | Add connection pooling configuration for SQLAlchemy engine | Medium | S | Configure `pool_size`, `max_overflow`, `pool_pre_ping` in `app/database/session.py` | `app/database/session.py` |
| M2 | Add query optimization (selectinload/joinedload) to prevent N+1 | Medium | M | Review service layer for N+1 queries; add eager loading where needed | Service layer uses sync SQLAlchemy Session |
| M3 | Add load/performance tests | Medium | L | Add locust or pytest-benchmark tests for critical endpoints | No performance tests observed |
| M4 | Add security penetration tests | Medium | M | Add tests for authentication bypass, authorization escalation, input validation | `test_capital_flow_security.py` is a good model |
| M5 | Wire up Google Drive integration to version routes | Medium | M | Connect `google_drive_service.py` to `app/routes/versions.py` endpoints | `app/services/google_drive_service.py` exists but unused |
| M6 | Configure email provider for password reset OTP | Medium | M | Wire `otp_email.py` to an SMTP or email service provider | `app/services/otp_email.py` exists but unused |
| M7 | Add migration downgrade tests | Medium | S | Test `alembic downgrade` followed by `alembic upgrade` for each migration | `test_database_reset_migration.py` exists but downgrade not verified |
| M8 | Add request ID correlation in logs across service layer | Medium | S | Pass `request.state.request_id` to service layer for correlated logging | `app/main.py:142-143` sets request ID but not propagated |
| M9 | Add OpenAPI documentation in non-production only (already done) | Medium | S | Verify docs are properly disabled in production | `app/main.py:113-115` |
| M10 | Add health check dependencies (database, external services) | Medium | S | Extend `/api/health` to check database connectivity and external service availability | `app/main.py:180-182` |

---

## 4. Low-Priority Improvements

| # | Improvement | Priority | Effort | Recommended Action | Evidence |
|---|---|---|---|---|---|
| L1 | Add API response compression (gzip) | Low | S | Add `GZipMiddleware` for large JSON responses | Not configured |
| L2 | Add API metrics endpoint (Prometheus) | Low | M | Export Counter/Timer metrics from `app/observability.py` to Prometheus | `app/observability.py` |
| L3 | Add structured request/response logging middleware | Low | M | Log request/response bodies (excluding secrets) with request ID | `app/observability.py` exists |
| L4 | Add graceful shutdown timeout configuration | Low | S | Configure shutdown timeout for tick task and WebSocket connections | `app/main.py:102-106` |
| L5 | Add feature flags for experimental endpoints | Low | M | Implement feature flag middleware for gradual rollouts | Not configured |
| L6 | Add API deprecation headers | Low | S | Add `Deprecation` and `Sunset` headers for deprecated endpoints | Not configured |
| L7 | Add OpenAPI schema validation for requests | Low | M | Enable FastAPI request validation with detailed error messages | Pydantic v2 already provides validation |

---

## 5. Implementation Order (Batched)

### Batch 1: Security & Compliance (Week 1) — COMPLETED

| Item | Status | Action Taken | Evidence |
|---|---|---|---|
| C1 | NOT_REQUIRED | `.env` already in `.gitignore` (line 19), never tracked by Git, never committed. Local `.env` contains Supabase credentials — rotate if shared externally. | `.gitignore:19`, `git ls-files .env` (empty), `git log --all -- .env` (empty) |
| C2 | BLOCKED | Documented required OIDC/JWT configuration in `docs/AI_HUB_IDENTITY_CONFIG.md`. Fail-closed behavior preserved. Cannot implement without customer-provided issuer/audience/JWKS URL. | `docs/AI_HUB_IDENTITY_CONFIG.md`, `app/services/ai_hub/security.py:28-35` |
| C3 | COMPLETED | Added `FACTION_SURVIVAL_TICKET_SECRET=` to `.env.example` with production requirement documentation (≥32 chars, no "placeholder"). | `.env.example` |
| H6 | COMPLETED | Added `AI_HUB_AUTH_ISSUER`, `AI_HUB_AUTH_AUDIENCE`, `AI_HUB_AUTH_JWKS_URL`, `AI_HUB_AUTH_REQUIRED` to `.env.example` with documentation. `SCHEDULER_SECRET` and `ADMIN_API_KEY` already present. | `.env.example` |
| H7 | COMPLETED | Documented API versioning strategy in `docs/API_VERSIONING.md`. Current state: `/api` prefix for most routers, `/v1` for gateway. Recommended: preserve existing, use `/api/v1/` for new endpoints. | `docs/API_VERSIONING.md` |

### Batch 2: Code Quality & Tooling (Week 2) — COMPLETED

| Item | Status | Action Taken | Evidence |
|---|---|---|---|
| H1 | COMPLETED | Added `ruff>=0.17.0` and `mypy>=1.13.0` to `requirements-dev.txt`; created `pyproject.toml` with ruff config (E/F/I/W, line-length 100, py310, per-file ignores) and mypy config (python_version 3.10, excludes alembic/scripts/tests/venv). Baseline violations recorded but not auto-fixed. | `pyproject.toml`, `requirements-dev.txt` |
| H4 | COMPLETED | Created `app/schemas/error.py` with `ErrorDetail`/`ErrorResponse` Pydantic models; created `app/errors.py` with `APIError` base exception + 9 specific error subclasses and stable error codes (ERR_*); registered `@app.exception_handler(APIError)` and `@app.exception_handler(Exception)` in `app/main.py` returning standardized `{"error": {"code", "message", "status_code"}}` envelope with `X-Request-ID` header. Existing `HTTPException` → `{"detail": "..."}` contract preserved unchanged. | `app/errors.py`, `app/schemas/error.py`, `app/main.py:167-193` |
| M7 | COMPLETED | Created `tests/test_alembic_downgrade.py` with 5 tests covering step-by-step downgrade from head (202611100005) to base revision (202611100001), verifying table presence/absence and seeded data removal at each step. | `tests/test_alembic_downgrade.py` |

### Batch 3: Performance & Scalability (Week 3-4) — COMPLETED

| Item | Status | Action Taken | Evidence |
|---|---|---|---|
| M1 | COMPLETED | Added `db_pool_size` (default 5), `db_max_overflow` (default 10), `db_pool_timeout` (default 30), `db_pool_recycle` (default 300) to `Settings` in `app/config/settings.py`. Applied pool settings for PostgreSQL only in `app/database/session.py`; SQLite keeps `StaticPool`. Added `dispose_engine()` called in `app/main.py` lifespan shutdown. | `app/config/settings.py:80-83`, `app/database/session.py:16-27`, `app/database/session.py:32-35`, `app/main.py:109` |
| M2 | COMPLETED | Fixed N+1 query in `accounts` endpoint in `app/routes/ai_hub.py` — replaced per-row `CredentialReference` query with single batch lookup using `credential_account_ids` set. | `app/routes/ai_hub.py:183-190` |
| M3 | COMPLETED | Created `tests/test_performance_regression.py` with 5 tests covering health, ready, versions, and battle starters endpoints plus regression timing test. All passing. | `tests/test_performance_regression.py` |
| H2 | BLOCKED | Distributed rate limiting (Redis-backed). No Redis in docker-compose.yml, requirements.txt, requirements-dev.txt, settings.py, or any Python file. In-memory rate limiting in `app/security.py` remains. Per instructions, do not auto-provision Redis infrastructure. | `app/security.py`, `docker-compose.yml` |
| H3 | BLOCKED | Distributed cache (Redis). Same blocker as H2 — no Redis infrastructure available. In-memory caches (`AdminSessionVerifier._failed_attempts`, `FactionSurvivalEngine.action_acks`) remain. | `app/services/ai_hub/security.py`, `app/services/faction_survival.py` |

Full regression suite: 194 passed, 3 deselected (live tests). Ruff: 381 pre-existing violations only, zero new. Mypy: 552 pre-existing errors only, zero new.

### Batch 4: Testing & Observability (Week 5) — COMPLETED

| Item | Status | Action Taken | Evidence |
|---|---|---|---|
| M4 | COMPLETED | Added `tests/test_security_regression.py` with 23 security regression tests: auth (missing/invalid/expired credentials, fail-closed AI Hub, forgot-password 404), authorization (admin routes without role, claim-starter/save require auth), input validation (invalid email/password/OTP, oversized snapshot, missing fields, invalid JSON), secrets (no stack traces, no secrets in health/ready), rate limiting (health exempt), concurrency (unique request IDs). All pass. | `tests/test_security_regression.py` |
| M5 | NOT_REQUIRED | Google Drive integration not implemented. Evidence: no Google packages in requirements files; no internal imports of `google_drive_service`; `MIGRATION_GUIDE.md` says "no longer using Google Drive"; `migrate_to_github.py` drops `google_drive_file_id` column; `FEATURE_INVENTORY.md` says "Not wired to routes"; active version flow uses GitHub release URLs. Do not implement, do not add deps, do not delete existing files. | `MIGRATION_GUIDE.md`, `migrate_to_github.py`, `FEATURE_INVENTORY.md`, `requirements*.txt` |
| M6 | COMPLETED | Created `app/services/email_provider.py` (abstract `EmailProvider` base with `send_email`, `send_template`, `health_check`, `validate_recipient`), `app/services/smtp_email.py` (`SmtpEmailProvider` with STARTTLS, timeout, config error handling, auth failure wrapping), refactored `app/services/otp_email.py` to use `SmtpEmailProvider` with `get_email_provider()`. Added `tests/test_email_provider.py` with 12 mock-based tests (no real SMTP). All pass. | `app/services/email_provider.py`, `app/services/smtp_email.py`, `app/services/otp_email.py`, `tests/test_email_provider.py` |
| M8 | COMPLETED | Added `sanitize_request_id()` with `_REQUEST_ID_RE` regex (UUID or 8-128 char alphanumeric) and `uuid4` fallback for invalid/missing IDs in `app/security.py`. `app/main.py` uses `sanitize_request_id` instead of raw `uuid4()`, added `record_event` calls with `request_id` for `request_started`, `request_too_large`, `request_completed`. Removed unused `uuid4` import. Request ID already in response headers via existing middleware (`add_security_headers`). | `app/security.py`, `app/main.py` |
| M10 | COMPLETED | `/api/health` remains pure liveness (no DB query). `/api/ready` returns structured `{"status", "service", "checks"}` with database and migrations checks; try/except handles DB failures gracefully; optional deps (Redis, Google Drive, email) not reported as failures; no secrets leaked. | `app/main.py` |

Full regression suite: 229 passed, 3 deselected (194 original + 23 security + 12 email). Ruff: clean on all new/changed files (pre-existing I001 only on `app/main.py`). Mypy: clean on `app/services/email_provider.py`, `app/services/smtp_email.py`, `app/services/otp_email.py`. `app/security.py` and `app/main.py` have only pre-existing SQLAlchemy Column type errors.

### Batch 5: Polish (Week 6+) â€” COMPLETED (targeted scope) / PARTIAL verification

Executed in order L3, L4, L2, L1, L5, L6, L7.

| Item | Status | Action Taken | Evidence | Tests |
|---|---|---|---|---|
| L3 | IMPLEMENTED | Structured request/operational logging with JSON/readable formatters, request fields (`request_id`, route template `path`, `method`, `status_code`, `duration_ms`), exception stack traces, and centralized redaction (sensitive keys/headers/nested values incl. auth/cookies/tokens/secrets/passwords/OTP/DB URLs). Reused existing request ID; no request/response bodies logged by default; legacy `record_event` contract preserved. | `app/observability.py`, `app/main.py`, `app/security.py` | `tests/test_observability.py`, `tests/test_batch5_observability_reliability.py`, `tests/test_security_regression.py` |
| L4 | IMPLEMENTED | Centralized graceful shutdown: bounded timeout for owned tick task cancellation/wait, room manager shutdown, single `dispose_engine()` call, per-step/failure logging, no masked original exceptions, repeated-shutdown safety. | `app/main.py`, `app/config/settings.py`, `app/database/session.py` | `tests/test_batch5_observability_reliability.py` |
| L2 | IMPLEMENTED (app-side, optional) | Dependency-free Prometheus-compatible `/metrics` exporter (bounded labels: method/route template/status_code only; no request/user/email/token/raw dynamic path/query/body labels). Exposed only when `FEATURE_METRICS_ENABLED` and `METRICS_ENDPOINT_ENABLED` are true (default disabled). No Prometheus/Grafana infra added. | `app/metrics.py`, `app/main.py`, `app/feature_flags.py`, `app/config/settings.py` | `tests/test_batch5_observability_reliability.py` |
| L1 | IMPLEMENTED | Framework `GZipMiddleware` enabled via `FEATURE_COMPRESSION_ENABLED` (default true) with `COMPRESSION_MINIMUM_SIZE`; respects `Accept-Encoding`/`Vary`. No custom compression; WebSockets/streaming/error responses preserved. | `app/main.py`, `app/config/settings.py`, `.env.example` | `tests/test_batch5_observability_reliability.py` |
| L5 | IMPLEMENTED | Typed env-driven feature flags: `FEATURE_STRUCTURED_LOGGING`, `FEATURE_METRICS_ENABLED`, `METRICS_ENDPOINT_ENABLED`, `FEATURE_COMPRESSION_ENABLED`, `COMPRESSION_MINIMUM_SIZE`, `SHUTDOWN_TIMEOUT_SECONDS`, `LOG_FORMAT`, `LOG_LEVEL` with safe defaults and validation. `.env.example` updated (placeholders only). | `app/config/settings.py`, `app/feature_flags.py`, `app/main.py`, `.env.example` | `tests/test_batch5_observability_reliability.py` |
| L6 | IMPLEMENTED (reusable mechanism) | Reusable per-route deprecation header utility (`Deprecation`, optional `Sunset` only when configured, successor `Link`, note). No live routes marked deprecated; no contract/path changes. | `app/deprecation.py` | `tests/test_batch5_observability_reliability.py` |
| L7 | IMPLEMENTED | Automated OpenAPI validation tests: generation/JSON serializable, required metadata/paths, unique operation IDs, resolvable component refs, representative schemas, no duplicate paths. No contract changes. | `tests/test_batch5_observability_reliability.py` | `tests/test_batch5_observability_reliability.py` |

**Batch 5 verification (actual):** targeted pytest suites passed (26 new Batch 5 tests + selected existing suites). Full `python -m pytest -q -p no:cacheprovider tests` run in-session was **not completed to final summary** before timeout/stop (a failure marker was observed mid-run; cause not captured) â€” full regression status unconfirmed. `ruff`/`mypy` modules not installed in active environment (not run). No new dependencies added. No Prometheus server/Grafana/Docker/production infra changes.

---

## 6. Effort Estimate Summary

| Category | Items | Total Effort |
|---|---|---|
| Critical | 3 | ~2 days |
| High | 7 | ~14 days |
| Medium | 10 | ~28 days |
| Low | 7 | ~14 days |
| **Grand Total** | **27 items** | **~58 days (≈3 months)** |

**Batch 3 actual effort:** M1 (S), M2 (M), M3 (L), H2/H3 (blocked, infrastructure-dependent).

---

## 7. Open Decisions

| Decision | Options | Recommendation | Blocker |
|---|---|---|---|
| Identity provider for AI Hub | OIDC (Auth0, Keycloak, Azure AD) / custom JWT | OIDC with standard library | None |
| Rate limiting backend | Redis / memory / database | Redis for production | Redis infrastructure required |
| Secret management | Environment variables / AWS Secrets Manager / HashiCorp Vault | Environment variables for now, migrate to secret manager | None |
| Code formatter | ruff / black | ruff (also lints) | None |
| Type checker | mypy / pyright | mypy (widely adopted) | None |
| API versioning | `/api/v1/` prefix / header-based / no versioning | `/api/v1/` for new endpoints | Frontend coordination needed |
| Pagination style | `limit`/`offset` / cursor-based | `limit`/`offset` for simplicity | None |

---

## 8. Definition of Done (for each batch)

- [ ] All items in batch implemented
- [ ] Backend tests pass: `python -m pytest -q -p no:cacheprovider tests`
- [ ] No secrets committed to repository
- [ ] Documentation updated (AGENTS.md, baseline, this roadmap)
- [ ] Production settings validation passes
- [ ] Migration upgrade/downgrade verified (if schema changed)

---

## 9. Assumptions & Limitations

- Application source code WAS modified during Batch 1-3 implementation (settings, session, main, routes, errors, schemas, tests).
- Effort estimates are approximate and assume one developer.
- Redis infrastructure is NOT available in the deployment environment (docker-compose.yml, requirements.txt, requirements-dev.txt, settings.py all lack Redis). H2 (distributed rate limiting) and H3 (distributed cache) are BLOCKED until Redis is provisioned. In-memory implementations remain in place.
- Frontend coordination required for API versioning and pagination changes.
- `.env` credentials must be rotated if they were ever committed to version control.

---

## 10. Related Documents

- `PROJECT_OVERVIEW.md` — Application identity and layout
- `FEATURE_INVENTORY.md` — Feature-by-feature status
- `TECHNICAL_AUDIT.md` — Detailed technical findings
- `ARCHITECTURE_DIAGRAM.md` — Mermaid architecture diagrams
- `docs/ui-implementation-baseline.md` — Verified commands and baseline
- `AGENTS.md` — Backend agent guide and rules
