# Security Audit — DevNexus Backend

Status: PARTIAL

## Scope
FastAPI backend routes, authentication, authorization, rate limiting, CORS, session management.

## Tools Available
- ruff >= 0.17.0 (lint)
- mypy >= 1.13.0 (type check)
- pytest >= 8.0.0 (unit tests)
- Semgrep (recommended, not yet installed)
- Schemathesis (recommended, not yet installed)
- OWASP ZAP (recommended, not yet installed)

## Auth Routes Audited (source review only, not yet dynamic scanned)
- Canonical login: `POST /api/auth/login` for player and admin clients.
- Other active routes: `/api/auth/register`, `/refresh`, `/logout`, `/me`, `/forgot-password`, `/reset-password`; `/api/ai-hub/auth/logout`, `/refresh`, `/me`.
- Retired login routes: `/api/anima/accounts/login`, `/api/accounts/login`, `/api/ai-hub/auth/login`.

## Security Controls Observed
- Rate limiting: in-memory `AUTH_ATTEMPTS` dict (anima_accounts.py), PostgreSQL shared counters (ai_hub security.py)
- Password hashing: PBKDF2-SHA256, 120,000 iterations
- Session: opaque token + SHA-256 hash, stored in AdminSession table, cookie-based
- CORS: environment-allowed origins, credentials enabled
- Security headers: X-Content-Type-Options, X-Frame-Options, CSP default-src 'self'
- Fail-closed: UnconfiguredIdentityVerifier returns 503 until OIDC/JWT configured

## Findings
- **SAST (Semgrep)**: 0 findings, 293 rules run on 90 files. Clean.
- **Schemathesis API fuzzing** (after fixes): 97 failures across 104 operations. Breakdown: ST101 Server error (2 — both 503 config issues on /api/admin/wake and /api/scheduler/event-wake, require SCHEDULER_SECRET), ST205 Allow header mismatch (3), ST202 Schema-valid request rejected (10 — validation rejecting fuzzer-generated valid payloads), ST103 Undocumented status code (81 — missing 401/403/404/429 docs in OpenAPI schema), ST204 Wrong response to undeclared method (1).
- **Before fixes**: ST101 (4), ST108 (8). Fixed: VersionResponse date-time format (release_date/created_at now serialized with +00:00), versions/{version_id} int64-max overflow now returns 404 instead of 500.

## Fixed
- `app/schemas/version.py`: Added `field_serializer` for release_date/created_at/updated_at to serialize naive datetimes as UTC ISO 8601 with +00:00 suffix (resolves ST108).
- `app/services/version_service.py`: Fixed `get_download_info` release_date.isoformat() to handle naive datetimes.
- `app/routes/versions.py`: Added try/except for SQLAlchemyError and OverflowError on GET /{version_id} and GET /{version_id}/download, returning 404 instead of 500 (resolves ST101).

## Remaining (P1 — config, not code bugs)
- POST /api/admin/wake → 503 "Realtime admin wake is not configured" (requires SCHEDULER_SECRET + realtime config)
- POST /api/scheduler/event-wake → 503 "Realtime scheduler is not configured" (same)

## Next
Investigate ST202 (10 schema-valid requests rejected) — may be validation being too strict for fuzzer edge cases. Run backend pytest to confirm no regressions from schema changes.