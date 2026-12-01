# PHASE 3.6 – AUTH-001 CONTROLLED REMEDIATION REPORT

**Date:** 2026-11-12  
**Mode:** Narrow controlled remediation (AUTH-001 only). No unrelated refactor, no Valkey/auth-policy changes, no staging/commit/git restore/reset/clean/stash.  
**Report path:** `platform-api/docs/dead-code-audit/PHASE_3_6_AUTH001_REMEDIATION_REPORT.md`

---

## 1. Executive summary

- **Final decision:** `AUTH001_FIXED_AND_VERIFIED`
- **AUTH-001 fixed:** `POST /api/auth/logout` (`app/routes/anima_accounts.py:logout_session`) is now `async def` and correctly `await`s `AdminSessionVerifier.revoke(token, request)` before deleting session cookies.
- **Persisted invalidation verified:** focused regression proves `AdminSession.revoked` becomes `True` in the test DB and the same token is rejected by `GET /api/anima/accounts/me` with 401 after logout.
- **Await-before-response verified:** deterministic instrumentation proves revocation coroutine starts and completes before cookie deletion/response completion (`revoke_start -> revoke_end -> delete_cookies`), with no sleep-based timing.
- **Focused/related regressions:** AUTH-001 tests 8 passed; existing Anima accounts 5 passed; AI Hub admin auth + user/quota API 11 passed; Faction Survival ticket 8 passed; versions + Valkey 32 passed (8 skipped, integration-marked); performance regression + Battle Pets 6 passed (**77 passed, 8 skipped total** in combined Step 2–6 run groups executed as documented).
- **Contract/security notes:** endpoint path/method, no-token 204 behavior, cookie deletion on success/missing-token paths, verifier-based revocation semantics, and exception propagation preserved. Awaiting revoke makes existing verifier behavior observable for presented revoked/invalid/expired tokens and DB failures (401/503) that could previously be masked by the unawaited coroutine; this is existing service behavior surfacing, not a new policy.
- **Scope preserved:** source change limited to `app/routes/anima_accounts.py` (AUTH-001 await fix on current working-tree state) plus new focused test `tests/test_anima_logout_auth001.py` and this report. No Valkey, Faction Survival source, schema/migration, dependency, Docker/CI/infra, frontend, or unrelated auth-architecture changes. All pre-existing/unrelated worktree modifications remain.

---

## 2. Original AUTH-001 finding

| Item | Value |
|---|---|
| Finding | `AUTH-001` |
| Endpoint | `POST /api/auth/logout` (`auth_router`, mounted as `/api/auth/logout`) |
| Function / file | `logout_session` in `app/routes/anima_accounts.py` |
| Root cause | Synchronous route called asynchronous `AdminSessionVerifier.revoke(token, request)` without `await` |
| Effect | DB-backed session revocation coroutine could be dropped/unexecuted before response/cookie handling, leaving server-side session revocation unreliable |
| Severity / confidence | MEDIUM; root-cause HIGH_CONFIDENCE, impact MEDIUM_CONFIDENCE |
| Approved remediation | Option A (minimal): convert `logout_session` to `async def` and `await verifier.revoke(token, request)`; preserve contract |

---

## 3. Pre-implementation Git baseline

**Backend:** `C:\laragon\www\platform-api` (git root `C:/laragon/www/platform-api`)  
**Branch:** `master`  
**HEAD:** `9244140b02537765d649bcd919ddbc0592838b7b` (`Add project configuration, dependencies, and comprehensive tests`)  
**Remote:** `origin https://github.com/conghiep1997/platform-api.git`

**`git status --short` (recorded before implementation):** extensive pre-existing worktree state preserved (not reproduced in full here for brevity) including modified tracked files: `.env.example`, `README.md`, `alembic/env.py`, `app/config/settings.py`, `app/main.py`, `app/models/__init__.py`, `app/observability.py`, `app/routes/ai_hub.py`, `app/routes/anima_accounts.py`, `app/routes/battle_pets.py`, `app/routes/love_lab.py`, `app/security.py`, `app/services/ai_hub/security.py`, `app/services/anima_save_guard.py`, `docker-compose.yml`, `docs/API_VERSIONING.md`, `docs/audit/*`, `requirements.txt`, `scripts/backup_legacy_versions.py`, `tests/conftest.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_anima_accounts.py`, `tests/test_performance_regression.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`, `tests/test_users_and_quotas_api.py`; tracked deletions for 3.4.3 Capital Flow cleanup; untracked `app/deprecation.py`, `app/feature_flags.py`, `app/metrics.py`, `app/utils/`, `app/valkey_client.py`, MCP docs, `docs/dead-code-audit/*`, `test_output.txt`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py`, `tests/test_valkey.py`.

**Post-implementation status delta (authorized additions only):** `app/routes/anima_accounts.py` modified further by this phase's minimal AUTH-001 fix (on top of existing working-tree async auth changes in same file); `?? tests/test_anima_logout_auth001.py`; `?? docs/dead-code-audit/PHASE_3_6_AUTH001_REMEDIATION_REPORT.md` (this report). No unrelated files modified, restored, staged, committed, reset, cleaned, or stashed.

**Required reads performed:** `docs/dead-code-audit/PHASE_3_5_VALKEY_AUTH_INVESTIGATION.md`, `PHASE_3_5_1_AUTH_FIX_PLAN.md`, `PHASE_3_4_4_FINAL_CLEANUP_CLOSURE_AUDIT.md`.

---

## 4. Confirmed implementation root cause

**Inspected before edit:** `app/routes/anima_accounts.py` (`logout_session`, route registration, token/cookie handling), `app/services/ai_hub/security.py` (`AdminSessionVerifier.revoke/verify/_load_from_db`, token extraction/cookie helpers), DB session lifecycle via `request.app.state.auth_session_factory`/verifier factory usage, existing logout/session tests (`tests/test_anima_accounts.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_users_and_quotas_api.py`), and frontend logout usage references (read-only, not modified).

**Current implementation at fix point (before):**
```python
@auth_router.post("/logout", status_code=204)
def logout_session(request: Request, response: Response) -> None:
    ...
    if token and isinstance(verifier, AdminSessionVerifier):
        verifier.revoke(token, request)  # async coroutine not awaited
    delete_session_cookies(response, request)
```

**Verifier behavior (confirmed):** `async def revoke(...)` hashes token, resolves session factory, opens DB session, if `request` provided calls sync `self.verify(token, request)` first, finds `AdminSession` by `token_hash`, marks/creates revoked row, commits; raises 503 on non-HTTP DB/service failures and re-raises HTTP exceptions (e.g. 401). Single presented token/session scope.

**Provenance recheck:** defect remained exactly as documented in Phase 3.5.1 at logout handler location; file contained concurrent pre-existing async conversions for register/login/refresh/`issue_shared_session` vs HEAD (unresolved provenance). Minimal logout fix was safely isolatable as a two-line handler change (`def -> async def`, add `await`) without restoring or rewriting the file. **No `IMPLEMENTATION_BLOCKED_PROVENANCE_RECHECK`.**

---

## 5. Exact source change

**File:** `app/routes/anima_accounts.py` (only source file changed)

**Minimal conceptual/actual change:**
```diff
 @auth_router.post("/logout", status_code=204)
-def logout_session(request: Request, response: Response) -> None:
+async def logout_session(request: Request, response: Response) -> None:
     try:
         token = get_session_token(request)
     except HTTPException as error:
         if error.status_code != 401:
             raise
         token = None
     verifier = get_identity_verifier(request)
     if token and isinstance(verifier, AdminSessionVerifier):
-        verifier.revoke(token, request)
+        await verifier.revoke(token, request)
     delete_session_cookies(response, request)
```

**Not changed:** route path/method/decorator/status, dependencies/params, token extraction and 401-from-token suppression, verifier type gate, cookie deletion call, `AdminSessionVerifier` implementation, DB schema/models/migrations, Valkey code/config, middleware, other routes/services, frontend, dependencies, infra.

---

## 6. Logout contract preservation

| Contract element | Status | Evidence |
|---|---|---|
| Endpoint | Preserved | `POST /api/auth/logout`, `status_code=204` unchanged |
| Request/auth lookup | Preserved | `get_session_token(request)` with 401-from-missing-token suppression unchanged |
| Revocation target | Preserved | `AdminSessionVerifier.revoke(token, request)` for presented token when verifier is `AdminSessionVerifier` |
| Cookie deletion | Preserved | `delete_session_cookies(response, request)` still called on missing-token and successful-revocation paths |
| Success response | Preserved for valid/missing-token cases exercised | 204, empty body for valid logout and no-token logout |
| Existing verifier/service exceptions | Preserved/followed | 503 on DB/service failure propagated (now observable); 401 for presented invalid/expired/revoked token propagated by existing `revoke -> verify` contract (previously maskable due missing await) |
| No invented policy | Preserved | No new 401/403/404/503 policy introduced; no silent swallowing of revocation failures; no detached/background revocation |
| Cookie attributes/names | Unchanged | `delete_session_cookies`/settings not modified |

**Contract note (documented, unresolved-policy boundary respected):** presenting an already-revoked/expired/invalid token now returns 401 from existing verifier verification because revocation is actually awaited; this matches AI Hub/Love Lab async revoke behavior and existing verifier semantics. Repeated logout with no token remains 204. Any future idempotent-204 policy for presented invalid tokens requires separate approval.

---

## 7. Regression tests added

**New file:** `tests/test_anima_logout_auth001.py` (focused, deterministic, isolated; uses existing test client/app/session fixtures and local test DB state)

| Test | Purpose | Key assertions |
|---|---|---|
| `test_auth_logout_revokes_persisted_session_and_invalidates_token` | Successful logout + real persisted invalidation | 204, empty body, `AdminSession.revoked == True` in DB, same token rejected by `GET /api/anima/accounts/me` (401), session cookie deletion headers present |
| `test_auth_logout_awaits_revocation_before_cookie_deletion` | Deterministic await-before-response/order proof | Instrumented async revoke + cookie deletion record `['revoke_start','revoke_end','delete_cookies']`; no sleeps |
| `test_auth_logout_missing_token_returns_204_and_clears_cookies` | Missing/anonymous logout contract | 204, empty body, cookie deletion header present |
| `test_auth_logout_repeated_revoked_token_follows_verifier_contract` | Repeated logout behavior under existing verifier semantics | First logout 204 + revoked; second presented-token logout 401 (existing verify-before-revoke contract now observable), DB remains revoked |
| `test_auth_logout_rejects_presented_expired_or_invalid_session_contract` | Expired/invalid presented session | Expired token 401, invalid token 401 (existing verifier behavior) |
| `test_auth_logout_surfaces_revocation_database_failure` | DB revocation failure not swallowed/falsely successful | Controlled session-factory failure yields 503 `Authentication service is unavailable` |
| `test_auth_logout_revokes_only_presented_session` | Session isolation | Token A revoked/invalidated, token B remains valid and usable |
| `test_auth_logout_cannot_revoke_other_users_session_without_token` | Cross-session authorization/security | Possessing token A and logging out does not revoke token B; endpoint has no alternate session-id revocation input |

**Test quality:** deterministic ordering/event assertions (no `sleep`), real DB row checks for revocation/isolation, controlled fault injection for 503, isolated per-test users/tokens/sessions via existing fixtures, no external network/production services, no new dependencies, no broad shared-fixture modification.

---

## 8. Test execution matrix

| Step | Exact command | Result | Passed | Failed | Skipped | Notes |
|---|---|---|---:|---:|---:|---|
| 1a (initial) | `python -m pytest -q tests/test_anima_logout_auth001.py` | **FAIL** | 7 | 1 | 0 | `test_auth_logout_surfaces_revocation_database_failure` returned 204; test fault injection did not cover verifier `verify` path (`first()`) used before revoke under request-bound verification. |
| 1b (test corrected, deterministic) | `python -m pytest -q tests/test_anima_logout_auth001.py` | **PASS** | 8 | 0 | 0 | DB-failure test updated to break query `first()` and override both verifier/request auth session factories; validates existing 503 surfacing. |
| 2 | `python -m pytest -q tests/test_anima_accounts.py` | **PASS** | 5 | 0 | 0 | Deprecation warnings only (`datetime.utcnow`, pre-existing). |
| 3 | `python -m pytest -q tests/test_ai_hub_admin_auth.py tests/test_users_and_quotas_api.py` | **PASS** | 11 | 0 | 0 | Related auth/session/admin tests; 1 pre-existing deprecation warning. |
| 4 | included in combined run: `python -m pytest -q tests/test_anima_accounts.py tests/test_faction_survival_ticket.py tests/test_versions_api.py tests/test_valkey.py tests/test_performance_regression.py tests/test_battle_pets_api.py tests/test_ai_hub_admin_auth.py tests/test_users_and_quotas_api.py` | **PASS** | 77 | 0 | 8 | Protected-domain and regression coverage; 8 skipped in `tests/test_valkey.py` (integration-marked), 15 warnings (unknown `integration` marks + pre-existing `datetime.utcnow` deprecations). |
| 5 | included in Step 4 command | **PASS** | (included) | 0 | 8 | `tests/test_versions_api.py tests/test_valkey.py` covered; no Valkey implementation changes. |
| 6 | included in Step 4 command | **PASS** | (included) | 0 | 0 | `tests/test_performance_regression.py tests/test_battle_pets_api.py` covered. |
| 7 | `python -m py_compile "C:\laragon\www\platform-api\app\routes\anima_accounts.py"` | **PASS** | n/a | n/a | n/a | Syntax/import check for changed source. |

**Not executed:** full backend suite (not required/likely low marginal value vs targeted suites in this scope), frontend tests/build/lint/E2E (frontend not modified), migration commands, external-service/production tests, formatting/lint auto-fixes.

---

## 9. Async call-site verification

Rechecked Phase 3.5.1 verifier/session async inventory focus points:

- **`app/routes/anima_accounts.py:logout_session`**: now `async def` and `await verifier.revoke(token, request)` — **AUTH-001 resolved**.
- **Other audited async verifier usages remain awaited:** `issue_shared_session -> await verifier.issue`, `register/login -> await issue_shared_session`, `refresh_player_session -> await verifier.refresh`, AI Hub login rollback/logout/refresh awaited revoke/issue/refresh/check/reset calls, Love Lab login/lock awaited calls, `AdminSessionVerifier.refresh/revoke` internal awaits/calls consistent.
- **`AdminSessionVerifier.verify` remains synchronous** and sync call sites remain correct (including `revoke -> self.verify` and dependency usage).
- **No new missing `await` introduced in changed scope.**
- **No detached revocation:** no `asyncio.create_task`/`ensure_future` added around revocation; existing unrelated `create_task` usages remain in realtime/battle-pets/runtime areas (untouched).
- **No `asyncio.run()` added;** existing `asyncio.run` occurrences remain only in `scripts/codex_quota_agent.py` and `tests/test_valkey.py` (pre-existing, untouched).

**Newly discovered unrelated issues:** none introduced; pre-existing working-tree async migrations in `anima_accounts.py` (register/login/refresh/issue_shared_session) and other modified auth/Valkey files remain outside this remediation scope.

---

## 10. Security review

- **Fix effect:** restores server-side execution path for presented-session revocation via awaited async verifier call; successful logout now demonstrably revokes persisted `AdminSession` and invalidates token for protected access.
- **Token scope:** revocation targets only the presented token hash (single session), preserving isolation; regression proves other sessions/tokens remain valid.
- **Unauthorized cross-session revocation:** endpoint accepts presented token/cookie only; no session-id parameter added; regression confirms user A logout does not revoke user B.
- **Failure handling:** DB/service failures during revocation surface as 503 (not silently swallowed, not reported as successful revocation) per existing verifier contract.
- **Presented invalid/revoked/expired token:** existing verifier `verify`-before-revoke now observable; returns 401 (not success), avoiding false-positive revocation success claims.
- **Cookie/session cleanup:** cookies deleted on no-token and successful paths as before; no cookie attribute/name/security setting changed.
- **No secrets/tokens exposed:** no logging/response changes added.
- **No Valkey/auth policy change:** AUTH-003 fail-open/fail-closed, rate-limit, readiness, and Valkey behavior untouched.

---

## 11. Protected-domain regression evidence

| Domain/check | Evidence | Result |
|---|---|---|
| Faction Survival (protected) | `python -m pytest -q tests/test_faction_survival_ticket.py` (included in Step 4) | **8 passed**; no Faction Survival source modified |
| Battle Pets | `tests/test_battle_pets_api.py` (Step 4) | **1 passed** |
| Performance/health-version-battle contracts | `tests/test_performance_regression.py` (Step 4) | **5 passed** |
| Versions API / Valkey-adjacent tests | `tests/test_versions_api.py tests/test_valkey.py` (Step 4) | **32 passed, 8 skipped** (integration-marked); no Valkey implementation changes |
| AI Hub admin/session auth | `tests/test_ai_hub_admin_auth.py` (Step 3/4) including logout | **7 passed** |
| Users/quotas and shared session issuance | `tests/test_users_and_quotas_api.py` (Step 3/4) | **4 passed** |
| Existing Anima accounts | `tests/test_anima_accounts.py` (Step 2/4) | **5 passed** |
| Realtime/WebSocket, World Boss scheduler, full protected-domain suite, frontend/E2E | Not executed in this phase | **Not run / external or out-of-scope validation required** |

---

## 12. Final Git diff summary

**Backend diff vs pre-implementation working tree (authorized):**
- `app/routes/anima_accounts.py`: `logout_session` converted to `async def` and `await verifier.revoke(token, request)` added (2 effective lines at handler). File remains modified overall vs HEAD due to preserved pre-existing working-tree async auth changes in the same file; this phase did not revert or broaden them.
- `tests/test_anima_logout_auth001.py`: new untracked focused AUTH-001 regression test file.
- `docs/dead-code-audit/PHASE_3_6_AUTH001_REMEDIATION_REPORT.md`: new untracked report.

**No other backend files changed by this phase.** Frontend unchanged. No staging/commits.

---

## 13. Remaining limitations

- Presented revoked/expired/invalid token to `/api/auth/logout` now returns 401 under existing `revoke(request!=None)->verify` semantics (previously maskable when unawaited); this is existing verifier behavior, but product/security may wish to explicitly approve tolerant idempotent 204 handling in a separate change.
- `AdminSessionVerifier` async methods perform synchronous SQLAlchemy operations (pre-existing design); event-loop blocking under load not addressed.
- Valkey readiness/lifecycle and failed-login/rate-limit fail-open/degradation policies (VAL-002/AUTH-003) remain unaddressed by design.
- Full backend suite not executed; frontend lint/build/E2E not executed; DB migration/external-service tests not executed.
- Pre-existing `datetime.utcnow()` deprecation warnings and unknown `pytest.mark.integration` warnings observed in unrelated tests.
- Worktree contains extensive unresolved-provenance/unrelated modified and untracked files (including auth/Valkey/runtime/frontend-adjacent artifacts) preserved as-is.

---

## 14. Explicit statement of files changed

**Changed by Phase 3.6:**
1. `C:\laragon\www\platform-api\app\routes\anima_accounts.py` — minimal AUTH-001 fix (`logout_session` async + awaited revoke) applied on current working-tree state.
2. `C:\laragon\www\platform-api\tests\test_anima_logout_auth001.py` — new focused regression tests for AUTH-001.
3. `C:\laragon\www\platform-api\docs\dead-code-audit\PHASE_3_6_AUTH001_REMEDIATION_REPORT.md` — this report.

**Not changed by Phase 3.6:** all other files, including all pre-existing modified/untracked backend and frontend worktree files, Valkey implementation/config, Faction Survival source, DB schema/migrations, dependencies, Docker/CI/infra, and frontend.

---

## 15. Recommended next action

1. Obtain explicit approval if a tolerant/idempotent 204 policy is desired for presented already-invalid/revoked/expired logout tokens (current behavior follows existing verifier contract and is now observable).
2. After approval, proceed to separately scoped Valkey/auth-degradation work only if prioritized: VAL-002 readiness/lifecycle policy and AUTH-003 failed-login/rate-limit consistency/fail-open-vs-fail-closed decisions, with dedicated design and regression coverage.
3. Keep all unrelated worktree changes preserved; do not stage/commit as part of this remediation phase without explicit user authorization.

**Wait for explicit approval before any broader authentication, Valkey, cleanup, or commit action.**
