# PHASE 3.5 – VALKEY & AUTHENTICATION ASYNC FAILURE INVESTIGATION

**Date:** 2026-11-12  
**Mode:** Forensic investigation (READ-ONLY). No fixes implemented.  
**Report:** `platform-api/docs/dead-code-audit/PHASE_3_5_VALKEY_AUTH_INVESTIGATION.md`

---

## 1. Executive summary

- **Previously reported failures were not reproducible in the current local test environment.** Targeted safe runs passed: `tests/test_performance_regression.py` + `tests/test_battle_pets_api.py` (6 passed), `tests/test_anima_accounts.py` (5 passed), `tests/test_faction_survival_ticket.py` (8 passed), `tests/test_versions_api.py` + `tests/test_valkey.py` (32 passed). No `/api/ready` coroutine/subscriptable failure and no `AdminSessionVerifier.issue`/`issue_shared_session` coroutine misuse were observed.
- **Working-tree code currently shows async-consistent Valkey readiness and session issuance paths in most inspected call sites**, but **git provenance is unresolved** for major auth/Valkey/runtime changes (many modified/untracked files vs HEAD). Current state cannot be reliably attributed to pre-3.4.3, 3.4.3, 3.4.3.2, or post-cleanup work without owner confirmation.
- **Confirmed async defect (inspection):** `app/routes/anima_accounts.py:logout_session` is synchronous and calls `AdminSessionVerifier.revoke(...)` (async in working tree) without `await`, risking un-awaited coroutine execution and incomplete session revocation in that path. Confidence: `HIGH_CONFIDENCE` (code inspection), `MEDIUM_CONFIDENCE` (runtime/user-visible impact pending dedicated logout-revocation test).
- **Valkey integration is optional/unconfigured in tests but can affect production readiness.** `valkey_health_check()` returns `unconfigured` when `VALKEY_URL` is absent; `app/main.py` marks readiness not ready in production if Valkey status is not `ok`. `init_valkey()` fails open on connection errors. Async correctness is plausible in inspected code, but client API/lifecycle compatibility and environment dependencies remain risks.
- **No evidenced causal link to Phase 3.4.3 Capital Flow removal.** Prior reported failures may reflect an earlier intermediate working-tree state, environment/config differences, or concurrent uncommitted changes; evidence insufficient for definitive attribution.

**Final decision:** `ROOT_CAUSES_PARTIALLY_CONFIRMED`

## 2. Scope and safety statement

- **Scope:** Primary `C:\laragon\www\platform-api`; frontend `C:\laragon\www\platform-web` inspected only for git baseline/context (independent repos). No sibling projects inspected. Workspace parent not treated as git.
- **Safety:** Read-only investigation. No production source/tests/config/env/Valkey/auth/session/ticket/middleware/DB/schema/data modified. No migrations run. No files deleted/restored/formatted/lint-fixed. No `git reset/checkout/restore/clean/stash`. No staging/commits. No secrets/tokens/cookies/credentials exposed. No production/external service connections initiated. No data-mutating commands executed.
- **Tests executed:** local, non-production pytest invocations against current working tree/fixtures (SQLite/in-memory as configured); no production DB/Valkey targeted. Groups run independently.
- **Files changed by this investigation:** **only** this report file (created).

## 3. Git baseline

### Backend (`platform-api`)
| Item | Value |
|---|---|
| Git root | `C:/laragon/www/platform-api` |
| Branch | `master` |
| HEAD | `9244140b02537765d649bcd919ddbc0592838b7b` (`Add project configuration, dependencies, and comprehensive tests`) |
| Remotes | `origin https://github.com/conghiep1997/platform-api.git` (fetch/push) |
| `git status --short` | 76 entries observed |

**Modified (tracked, key):** `.env.example`, `README.md`, `alembic/env.py`, `app/config/settings.py`, `app/main.py`, `app/models/__init__.py`, `app/observability.py`, `app/routes/ai_hub.py`, `app/routes/anima_accounts.py`, `app/routes/battle_pets.py`, `app/routes/love_lab.py`, `app/security.py`, `app/services/ai_hub/security.py`, `app/services/anima_save_guard.py`, `docker-compose.yml`, `docs/API_VERSIONING.md`, `docs/audit/OPTIMIZATION_ROADMAP.md`, `docs/audit/TECHNICAL_AUDIT.md`, `requirements.txt`, `scripts/backup_legacy_versions.py`, `tests/conftest.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_anima_accounts.py`, `tests/test_performance_regression.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`, `tests/test_users_and_quotas_api.py`.  
**Deleted (tracked):** Capital Flow domain modules/scripts/support/tests and related files (3.4.3 scope).  
**Untracked:** `app/deprecation.py`, `app/feature_flags.py`, `app/metrics.py`, `app/valkey_client.py`, MCP/docs files, `docs/dead-code-audit/*`, `test_output.txt`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py`, `tests/test_valkey.py`.

### Frontend (`platform-web`)
| Item | Value |
|---|---|
| Git root | `C:/laragon/www/platform-web` |
| Branch | `master` |
| HEAD | `53b9032` (`refactor: streamline Love Lab API authentication and session management`) |
| Status | 56 changed/untracked entries (ongoing Faction Survival/Anima Arena work + baseline doc note); preserved, not modified. |

### Relevant history (inspected)
- `9244140` (HEAD) touched relevant app/routes/services/tests/config/docs paths.
- Prior: `f18ea7e`, `10c9391`, `0909415`, `17aca71`, `2ae165b`, `2808776`, `2cc75bd`, `865064a`, `644809b`, `495a924`, `ec1e262`, `df6431e`, `f66f3cf`, `e082298`.

## 4. Change provenance matrix

| Path | Current status | Observed delta vs HEAD (evidence) | Provenance | Confidence | Notes |
|---|---|---|---|---|---|
| `app/main.py` | Modified | Adds Valkey init/close/health, metrics/flags/GZip/logging/shutdown refactor; removes capital-flow router/model/prod validation | **MIXED_CHANGES** | Medium | 3.4.3 removals + concurrent Valkey/observability work; hunk attribution unprovable. |
| `app/valkey_client.py` | Untracked | Async client/lifecycle/health/Lua scripts (`init_valkey`, `close_valkey` via `aclose()`, `valkey_health_check`) | **UNRESOLVED** | Low | Not in HEAD; intent/timing unknown. |
| `app/routes/anima_accounts.py` | Modified | `issue_shared_session` async/awaits `verifier.issue`; register/login/refresh async and await issuance/refresh; logout sync calls `verifier.revoke` without await (HEAD sync) | **MIXED_CHANGES / UNRESOLVED** | Medium | Logout await omission is concrete defect in current state. |
| `app/services/ai_hub/security.py` | Modified | Async Valkey-backed failed-login tracking; `issue/refresh/revoke/check_login_allowed/record_failed_login/reset_failed_login` async; DB sessions retained | **UNRESOLVED** | Medium | Major contract change vs HEAD sync implementation. |
| `app/security.py` | Modified | Async rate limiting with Valkey script + local fallback | **UNRESOLVED** | Medium | Valkey-related; request-path impact. |
| `app/config/settings.py` | Modified | Added `valkey_*` and ops/observability settings; removed `capital_flow_*` | **MIXED_CHANGES** | Medium | Domain removals + additions. |
| `docker-compose.yml` | Modified | Removed capital-flow scheduler/raw-artifacts/envs; added valkey service/volume/env | **MIXED_CHANGES** | Medium | Cleanup + infra additions. |
| `tests/conftest.py` | Modified | Removed `capital_flow_read_source="fixture"` | **PHASE_3_4_3_CHANGE (likely)** | Medium | Domain decoupling. |
| `tests/test_anima_accounts.py` | Modified | Added save-guard/day-7/afk/anti-cheat cases | **UNRESOLVED** | Medium | Not domain-removal driven. |
| `tests/test_performance_regression.py` | Modified | Domain-decoupled contract/sanity recovery | **PHASE_3_4_3_2_CHANGE (content)** | High | Verified by rerun/docs. |
| `tests/test_faction_survival_ticket.py` | Base present (not modified in diff) | Ticket issuance/validation | **PRE_EXISTING_CONFIRMED (base)** | High | Passed in current run. |
| `tests/test_versions_api.py` | Base present | Health/readiness/version tests | **PRE_EXISTING_CONFIRMED (base)** | High | Passed in current run. |
| `tests/test_valkey.py`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py` | Untracked | New tests in working tree | **UNRESOLVED** | Medium | `test_valkey.py` passed (mocked). |
| `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `tests/test_users_and_quotas_api.py`, `tests/test_ai_hub_admin_auth.py` | Modified | Await async verifier methods | **UNRESOLVED** | Medium | Consistent with async verifier migration. |
| `.env.example`, `requirements.txt`, `app/observability.py`, untracked `app/{deprecation,feature_flags,metrics}.py` | Modified/untracked | Observability/feature/Valkey-related additions | **UNRESOLVED** | Low-Medium | Not cleanup-attributable. |

**Provenance limitations:** `git blame` ranges could not be reliably obtained in this environment; line-level ownership and introduction time for uncommitted/untracked changes unknown. Overlapping files cannot be cleanly separated.

## 5. Valkey architecture and lifecycle

### 5.1 Client lifecycle (observed)
- **Creation:** `app.valkey_client.init_valkey()` creates module-global pool/client (`redis.ConnectionPool.from_url`, `redis.Redis`), then `await client.ping()`. Client assigned after successful ping.
- **Configuration gate:** `is_valkey_configured()` → `bool(settings.valkey_url)`.
- **Initialization:** `create_app()` lifespan awaits `init_valkey()` after DB connectivity check, before faction-survival tick task.
- **Shutdown:** lifespan `finally` cancels/awaits tick task (bounded), shuts down room manager, disposes DB engine, awaits `close_valkey()` (closes client via `aclose()` and disconnects pool, best-effort with logging).
- **Sharing/scope:** process-global client/pool per worker/process; shared distributed state relies on Valkey service.
- **Pre-init/post-shutdown:** `get_valkey_client()` may return `None`; callers handle by fail-open/unconfigured/unavailable paths.
- **Reconnect/errors:** no explicit reconnect loop; init catches `RedisError` and leaves client unavailable (app continues); runtime helpers catch exceptions and generally fail-open.

### 5.2 Async correctness (observed)
- Async APIs awaited in inspected paths: `init_valkey/close_valkey/valkey_health_check`, `client.eval/ping`, rate-limit and failed-login Valkey helpers.
- `readiness_check` is async and `await`s `valkey_health_check()` before subscripting result.
- No blocking sync Redis calls observed in async paths.
- Potential compatibility risk: `close_valkey` uses `await _valkey_client.aclose()` (dependency/API-version compatibility not verified here).

### 5.3 Settings/compose/tests
- **Settings:** `valkey_url` optional; connect/socket timeouts, max connections, health-check interval configurable.
- **Docker Compose:** adds Valkey service/volume/password/healthcheck and backend `VALKEY_URL`/dependency in working tree (deploy parity unverified).
- **Tests:** `tests/test_valkey.py` mocks Redis/settings; `tests/conftest.py` leaves Valkey unconfigured (unconfigured readiness path in non-prod tests).

## 6. Readiness call graph and contract

### 6.1 Call graph (observed)
`GET /api/ready` → `app.main.create_app.readiness_check` (async)  
→ DB check: `text("SELECT 1")` in thread executor; failure => `database=error`, `overall_ready=False`  
→ `await valkey_health_check()` (`app.valkey_client`)  
  → unconfigured (`VALKEY_URL` missing): `{status:"unconfigured", ...}`  
  → client `None`: `{status:"unavailable", ...}`  
  → `await client.ping()` ok/error: `{status:"ok"}` or `{status:"unavailable", ...}`  
→ `checks["valkey"]=status`; if `app_env==production` and status != `ok`: `overall_ready=False`  
→ 200 ready or 503 not_ready with `checks`.

### 6.2 Intended vs observed
| Aspect | Intended (inferred) | Observed |
|---|---|---|
| Liveness | Process alive, no dependency checks | `/api/health` returns 200 ok/service |
| DB | Required | DB failure => not ready |
| Valkey | Required for distributed rate-limit/failed-login in production (per code intent) | Prod: non-`ok` (incl. unconfigured) => 503; non-prod: reported but not forced not-ready by Valkey alone |
| Optional deps | Not readiness failures | Google Drive/email not checked |
| Boundedness | Timeouts configured | Redis connect/socket timeouts set; DB threaded; no explicit overall readiness timeout wrapper observed |
| Caching | Request-time checks | No readiness cache observed |

## 7. Valkey failure analysis (previously reported)

| Item | Evidence |
|---|---|
| Reported symptom (3.4.3.1) | `/api/ready` `TypeError: 'coroutine' object is not subscriptable` at Valkey readiness |
| Current code | `readiness_check` awaits `valkey_health_check()` before reading status; `valkey_health_check` returns dict. No coroutine-subscript pattern observed. |
| Safe reproduction | `tests/test_versions_api.py tests/test_valkey.py` → **32 passed**; `test_performance_regression.py` readiness contract → **PASS**. |
| Determinism/environment | Not reproduced now; historical cause may be intermediate state or environment-specific. |
| Production risk | Valkey misconfig/unavailability intentionally yields 503 in production; no confirmed async misuse now. |
| Link to 3.4.3 cleanup | **No causal evidence.** |

**Assessment:** previously reported readiness coroutine failure **not reproducible and not supported by current inspected implementation**; historical/intermediate cause **UNKNOWN**.

## 8. Anima Arena authentication/session flow

### 8.1 Observed flow (working tree)
1. **Entry points:** `/api/anima/accounts/register|login|refresh|logout`, `/api/auth/refresh|logout`, save/profile endpoints.
2. **Account validation:** DB-backed user/password checks; appropriate HTTP errors.
3. **Session issuance:** async `issue_shared_session(...)` builds identity, awaits `AdminSessionVerifier.issue(...)`, sets session cookie, returns token/expiry.
4. **Persistence:** `AdminSessionVerifier.issue` (async) performs failed-login check/reset, generates opaque token, stores hashed session row in DB (subject/roles/scopes/expiry/revoked), commits via session factory.
5. **Token/ticket generation:** opaque bearer/session token; legacy dotted game token path remains for transition compatibility. Faction Survival tickets are separate (HMAC-signed, player-scoped).
6. **Verification:** `get_session_token` + `get_identity_verifier` + `verify` load DB session by hash, enforce expiry/revocation/active user; legacy token fallback supported.
7. **Refresh:** async route awaits `verifier.refresh(...)` (verify old, issue new, revoke old).
8. **Logout/invalidation:** logout clears cookies; verifier revocation marks DB session revoked or records legacy revocation.

### 8.2 Inspection findings
- Register/login/refresh and `issue_shared_session` are async and await async verifier APIs in working tree; AI Hub/Love Lab routes and related tests also await async methods.
- **Defect (AUTH-001):** `logout_session` is `def` and calls `verifier.revoke(token, request)` without `await` while `AdminSessionVerifier.revoke` is async (DB write). May leave revocation unexecuted.
- HEAD baseline used sync verifier/route methods; migration to async is present but not fully consistent at logout call site.

## 9. Faction Survival ticket/session flow

### 9.1 Observed flow
1. **Issuance:** `POST /api/realtime/games/faction-survival/ticket` requires authenticated Anima player (`Depends(require_player)`), validates ticket secret, returns HMAC-SHA256 signed ticket scoped to `player_id/room_id/gameId/protocolVersion/expiresAt/nonce` (optional `preferredRole`) and `ws_url`.
2. **Auth context:** player identity from verified session, not request body.
3. **Realtime validation:** WebSocket `FS_JOIN` validates ticket via `asyncio.to_thread(validator.validate, ...)` for room scope, expiry, replay/nonce, and validity; invalid/unavailable cases rejected/closed.
4. **Relationship:** ticket issuance depends on Anima auth; independent of async verifier issue/refresh contract except upstream authentication.

### 9.2 Assessment
- Ticket endpoint logic synchronous and passed in tests. No reproduced ticket/session issuance failure.

## 10. Failure reproduction matrix

| Group | Scope | Command executed | Result | Counts | Dependencies/env notes | Classification |
|---|---|---|---|---:|---|---|
| D (regression protection) | `tests/test_performance_regression.py`, `tests/test_battle_pets_api.py` | `python -m pytest -q tests/test_performance_regression.py tests/test_battle_pets_api.py` | **PASS** | 6 passed, 6 warnings | Local fixtures/SQLite; Valkey unconfigured | Not reproduced |
| B (Anima Arena) | `tests/test_anima_accounts.py` | `python -m pytest -q tests/test_anima_accounts.py` | **PASS** | 5 passed, 6 warnings (deprecation) | Local DB/fixtures | Not reproduced |
| C (Faction Survival) | `tests/test_faction_survival_ticket.py` | `python -m pytest -q tests/test_faction_survival_ticket.py` | **PASS** | 8 passed | Local fixtures; dev ticket secret in tests | Not reproduced |
| A (Readiness/Valkey) | `tests/test_versions_api.py`, `tests/test_valkey.py` | `python -m pytest -q tests/test_versions_api.py tests/test_valkey.py` | **PASS** | 32 passed | Mocked Redis in valkey tests; app tests with Valkey unconfigured | Not reproduced |

**Not run:** full backend suite, frontend tests/build, DB-mutating/external-service/prod-connected commands. No flaky reruns required. No `ENVIRONMENT_BLOCKED` for selected safe groups (real-Valkey/production-parity conditions remain unverified).

## 11. Root-cause findings

| Finding ID | Severity | Component | Failure | Root cause | Provenance | Reproduction | Impact | Confidence | Remediation (future, not implemented) | Regression tests required | Dependencies |
|---|---|---|---|---|---|---|---|---|---|---|---|
| VAL-001 | INFO | `app/main.py`, `app/valkey_client.py` | Prior: `/api/ready` coroutine not subscriptable | Not reproducible/supported in current code (awaited async health check). Historical cause unknown. | `UNRESOLVED` | Prior 3.4.3.1 report; current readiness/version/perf tests PASS | No confirmed current impact | `HIGH_CONFIDENCE` (absent now), `UNKNOWN` (historical) | If reproduced, enforce awaited normalized dependency checks and add readiness state matrix tests | Readiness tests: DB×Valkey states, prod/non-prod | Settings, Redis client |
| VAL-002 | LOW | `app/valkey_client.py`, `app/main.py`, compose/settings | Potential lifecycle/API/env edge cases | Best-effort init/fail-open behavior and async Redis API assumptions; prod readiness strict on Valkey not-ok. Not confirmed by tests. | `UNRESOLVED` | Inspection; mocked `test_valkey.py` PASS | `POTENTIAL_IMPACT` on production readiness/ops | `MEDIUM_CONFIDENCE` | Verify pinned Redis API (`aclose`/close), align readiness policy, add real-Valkey integration coverage if needed | Valkey lifecycle/health/readiness integration tests | Redis/Valkey service, config |
| AUTH-001 | MEDIUM | `app/routes/anima_accounts.py:logout_session`, `AdminSessionVerifier.revoke` | Logout may not revoke persisted session | Sync logout calls async `revoke(...)` without `await`; coroutine may not execute. | `MIXED_CHANGES` / `UNRESOLVED` | Code inspection of logout call site vs async verifier; no targeted post-logout revocation test executed | `POTENTIAL_IMPACT` on session invalidation/security window | `HIGH_CONFIDENCE` (defect), `MEDIUM_CONFIDENCE` (impact extent) | Make logout async and await revoke consistently; preserve cookie clearing semantics | Logout revocation tests (token invalid after logout), refresh-after-logout, cross-route logout | DB session store, verifier |
| AUTH-002 | INFO | `app/services/ai_hub/security.py`, `app/routes/anima_accounts.py`, related routes | Prior: `issue_shared_session`/`AdminSessionVerifier.issue` coroutine misuse | Not reproduced now; working tree mostly awaits async verifier APIs and relevant tests pass. HEAD had sync contract. | `UNRESOLVED` / `MIXED_CHANGES` | Prior 3.4.3.1 report; current anima/faction-ticket/valkey tests PASS | No confirmed current impact from reported symptom | `HIGH_CONFIDENCE` (absent now), `UNKNOWN` (historical) | Audit/enforce async verifier call-site consistency (incl. logout) | Session issuance/refresh/logout/failed-login regression tests | Verifier contract |
| AUTH-003 | LOW | `AdminSessionVerifier` failed-login tracking, Valkey scripts/local fallback | Throttling consistency/risk in degraded modes | Fail-open on Valkey errors and local fallback semantics differ from distributed Valkey tracking. Not a demonstrated failure. | `UNRESOLVED` | Inspection; mocked tests PASS | `POTENTIAL_IMPACT` on brute-force throttling consistency | `MEDIUM_CONFIDENCE` | Define fail-open/fail-closed policy per env; add outage/multi-instance tests | Failed-login throttling tests across Valkey states | Valkey availability, IP keying |

**Confirmed code defect:** AUTH-001. **Historical/unreproduced:** VAL-001, AUTH-002. **Environment/config/design risks:** VAL-002, AUTH-003.

## 12. Protected-domain impact matrix

| Domain | Classification | Evidence |
|---|---|---|
| Anima Arena / authentication | `POTENTIAL_IMPACT` | Core auth/session tests passed; AUTH-001 may weaken logout revocation. Provenance unresolved. |
| Faction Survival | `NO_IDENTIFIED_IMPACT` | Ticket tests passed (8/8); issuance/validation scoped correctly in exercised paths. |
| Battle Pets | `NO_IDENTIFIED_IMPACT` | `test_battle_pets_api.py` passed. |
| Pet World | `NOT_VERIFIED` | No targeted tests executed. |
| FastAPI realtime/WebSocket | `NO_IDENTIFIED_IMPACT` (limited) | Faction Survival WS/ticket validation exercised; prior realtime ops/scheduler evidence on record. |
| World Boss scheduling/wake | `NOT_VERIFIED` (runtime/external) / `NO_IDENTIFIED_IMPACT` (registration) | Endpoint present; not re-executed in this phase. |
| Version APIs | `NO_IDENTIFIED_IMPACT` | `test_versions_api.py` passed (7/7). |
| Backlog2Redmine / AI Hub / Love Lab | `NOT_VERIFIED` | Not directly exercised; async verifier awaits present in modified routes but unvalidated here. |

## 13. Security implications

- **Session invalidation (AUTH-001):** un-awaited async revoke may leave server-side session valid until expiry, increasing exposure window after logout.
- **Production readiness (VAL-002):** strict not-ready on Valkey non-ok in prod can affect availability but may protect distributed security controls.
- **Fail-open behavior:** Valkey init/rate-limit/failed-login tracking may fail open on errors, trading abuse resistance for availability.
- **No secrets exposed** in investigation artifacts/outputs.

## 14. Remediation recommendations (future phase, not implemented)

1. **AUTH-001 (priority):** make logout async and await `verifier.revoke(...)`; audit all async verifier call sites for missing awaits.
2. Formalize/enforce async `AdminSessionVerifier` interface and call-site consistency.
3. Confirm/align production Valkey readiness policy and unconfigured behavior; document operational contract.
4. Verify Redis asyncio client API compatibility (`aclose`/pool disconnect) against pinned dependency; add lifecycle/timeout coverage.
5. Define fail-open vs fail-closed policy for rate-limit/failed-login under Valkey degradation; add multi-instance/outage tests.
6. Separate and review concurrent uncommitted Valkey/auth/observability changes before remediation.

## 15. Required regression tests (for future remediation)

- Logout invalidates token/cookie across Anima/auth routes (immediate reuse rejected).
- Refresh issues new token and revokes old token (success/failure/edge cases).
- Readiness matrix: DB ok/fail × Valkey ok/unavailable/unconfigured × prod/non-prod.
- Async verifier call-site coverage: issue/refresh/revoke/check/record/reset awaited in all routes.
- Valkey init/ping/command failure modes and expected fail-open/fail-closed behavior.
- Faction Survival ticket auth/scoping/replay/expiry preserved.
- Protected-domain smoke: Anima accounts, Faction Survival tickets/runtime subset, Battle Pets, version APIs, realtime scheduler/wake.

## 16. Unresolved questions and missing evidence

- Exact introduction time/author/intent of untracked and uncommitted Valkey/auth/observability changes.
- Whether prior reported failures occurred in an earlier intermediate state or different environment/config.
- Production/staging behavior with real Valkey (configured/unavailable/partitioned) and actual deployment settings.
- Real runtime manifestation of un-awaited logout revoke under current event loop/test client behavior.
- Full backend suite, frontend/auth-client contract validation, and Backlog2Redmine/AI Hub/Love Lab/Pet World targeted coverage.
- Installed/pinned Redis/Valkey client version and `aclose()` compatibility in target environments.

## 17. Exact files inspected

**Backend:** git metadata via commands; `app/main.py`, `app/valkey_client.py`, `app/routes/anima_accounts.py`, `app/routes/faction_survival.py`, `app/services/ai_hub/security.py` (HEAD + working), `app/security.py`, `app/config/settings.py`, `docker-compose.yml`, `tests/conftest.py`, `tests/test_anima_accounts.py`, `tests/test_faction_survival_ticket.py`, `tests/test_valkey.py`, `tests/test_versions_api.py`, `tests/test_performance_regression.py`, `tests/test_battle_pets_api.py`, `pyproject.toml`, `pytest.ini`, prior `docs/dead-code-audit/*` context.  
**Frontend:** git root/status/HEAD/branch only.

## 18. Commands executed and results

| Command | Working dir | Result |
|---|---|---|
| `git rev-parse --show-toplevel; git branch --show-current; git rev-parse HEAD; git remote -v; git status --short` | backend | Success (master, 9244140, 76 status entries). |
| `git log --oneline -15 -- <relevant paths>` | backend | Success. |
| `git blame -L...` (selected ranges) | backend | Failed due shell parsing in this environment; blame not obtained. |
| `git diff -- ...` (`app/main.py`, `app/routes/anima_accounts.py`, `app/security.py`, `app/config/settings.py`, `app/services/ai_hub/security.py`, `tests/conftest.py`, `tests/test_anima_accounts.py`) | backend | Success (CRLF warnings observed). |
| `git show HEAD:app/services/ai_hub/security.py` / `git show HEAD:app/routes/anima_accounts.py` (selected) | backend | Success (sync HEAD behavior confirmed). |
| `rg -n "verifier\.(issue|refresh|revoke|check_login_allowed|record_failed_login)" app tests` | backend | Success (identified awaited/non-awaited call sites, including logout revoke). |
| `Select-String`/`Get-Content` inspections | backend/frontend | Success. |
| `python -m pytest -q tests/test_performance_regression.py tests/test_battle_pets_api.py` | backend | **PASS** (6 passed, 6 warnings). |
| `python -m pytest -q tests/test_anima_accounts.py` | backend | **PASS** (5 passed, 6 warnings). |
| `python -m pytest -q tests/test_faction_survival_ticket.py` | backend | **PASS** (8 passed). |
| `python -m pytest -q tests/test_versions_api.py tests/test_valkey.py` | backend | **PASS** (32 passed). |
| Frontend git baseline (`status/HEAD/branch`) | frontend | Success. |

## 19. Explicit statement of files changed by this investigation

- **Changed:** `platform-api/docs/dead-code-audit/PHASE_3_5_VALKEY_AUTH_INVESTIGATION.md` (created).
- **Not changed:** no production source, tests, env/secret config, Valkey/auth/session/ticket/middleware implementation, DB schema/data, migrations, dependency manifests, Docker/CI/deployment infra, or frontend files. No files deleted/restored/formatted. No git staging/commits/reset/restore/clean/stash. All pre-existing modified and untracked files preserved.

---
