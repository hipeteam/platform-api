# PHASE 3.5.1 – AUTH-001 FIX PLANNING & ASYNC CALL-SITE REVIEW

**Date:** 2026-11-12  
**Mode:** Investigation, design, and fix planning (READ-ONLY). **No fixes implemented.**  
**Report:** `platform-api/docs/dead-code-audit/PHASE_3_5_1_AUTH_FIX_PLAN.md`

---

## 1. Executive summary

- **AUTH-001 remains confirmed in the current working tree.** `app/routes/anima_accounts.py:logout_session` (`@auth_router.post("/logout", status_code=204)`, exposed via `/api/auth/logout`) is synchronous (`def`) and invokes async `AdminSessionVerifier.revoke(token, request)` without `await`. In the working-tree verifier implementation, `revoke` performs DB-backed session invalidation (lookup/insert/update + commit) inside an async coroutine; calling it without `await` can leave the coroutine unexecuted, so server-side revocation may not occur before/at response time.
- **Async call-site audit:** 29 relevant authentication/session verifier call sites inspected (excluding DB `session.refresh(...)` and unrelated `asyncio.create_task` usages). **1 defect/suspicious unawaited async call:** `anima_accounts.logout_session -> verifier.revoke` (AUTH-001). Other audited verifier async methods are awaited in async contexts; `AdminSessionVerifier.verify` is synchronous in current implementation and sync calls are correct. No `asyncio.run()` misuse found in app/tests; `asyncio.run()` appears only in `scripts/codex_quota_agent.py` (standalone script context).
- **Recommended remediation:** **Option A (minimal):** convert `logout_session` to `async def` and `await verifier.revoke(token, request)` while preserving route path/method/status/response behavior and cookie-clearing semantics. This matches FastAPI async route support and existing async logout patterns (`/api/ai-hub/auth/logout`, Love Lab lock path).
- **Behavior/contract:** existing logout appears best-effort/idempotent from client perspective (frontend clears local session in `finally`), but server-side revocation currently depends on verifier behavior: when `request` is passed, `revoke` verifies the token first (can raise 401 for invalid/revoked/expired/missing/inactive sessions) before revoking; missing token path returns 204 and clears cookies. Any change to error/success semantics requires explicit approval.
- **Valkey follow-up (separate scope):** readiness/Valkey lifecycle remains design/environment risk (VAL-002) and failed-login/rate-limit degradation policy remains product/security decision (AUTH-003); no Valkey code/config changes proposed in this phase.
- **Provenance:** `UNRESOLVED_PROVENANCE` for key auth/Valkey changes. `app/routes/anima_accounts.py` and `app/services/ai_hub/security.py` are modified vs HEAD with mixed/overlapping intent (async verifier migration present; logout await omitted). Implementation must be narrowly scoped and protective of unrelated worktree changes.

**Final readiness decision:** `READY_WITH_APPROVAL_REQUIRED`

---

## 2. Phase 3.5 findings recap

| Finding | Severity | Confidence | Status recap | Relevance to 3.5.1 |
|---|---|---|---|---|
| **AUTH-001** | MEDIUM | Root cause `HIGH_CONFIDENCE`, impact `MEDIUM_CONFIDENCE` | Sync `logout_session` calls async `AdminSessionVerifier.revoke` without `await`; revocation coroutine may not execute. | **Primary target.** Revalidated below. |
| **VAL-001** | INFO | Historical `UNKNOWN`, absent-now `HIGH_CONFIDENCE` | Prior `/api/ready` coroutine-subscriptable failure not reproduced; current readiness awaits async health check. | Out of fix scope; test-matrix follow-up only. |
| **AUTH-002** | INFO | Absent-now `HIGH_CONFIDENCE`, historical `UNKNOWN` | Prior `issue_shared_session`/`AdminSessionVerifier.issue` coroutine misuse not reproduced; most call sites await async verifier APIs. | Call-site audit completed to prevent recurrence. |
| **VAL-002** | LOW | `MEDIUM_CONFIDENCE` | Valkey lifecycle/API compatibility and prod readiness policy remain environment/design risks. | Follow-up test matrix only. |
| **AUTH-003** | LOW | `MEDIUM_CONFIDENCE` | Failed-login/rate-limit consistency and fail-open behavior under Valkey degradation/multi-instance remain policy risks. | Follow-up test matrix only. |

**Prior test evidence (Phase 3.5, local, non-production):** performance regression + Battle Pets 6 passed; Anima accounts 5 passed; Faction Survival ticket 8 passed; versions + Valkey 32 passed (**51 passed total**). Full backend suite not executed. No fixes implemented.

---

## 3. Current Git baseline

### Backend (`C:\laragon\www\platform-api`)
| Item | Value |
|---|---|
| Git root | `C:/laragon/www/platform-api` |
| Branch | `master` |
| HEAD | `9244140b02537765d649bcd919ddbc0592838b7b` (`Add project configuration, dependencies, and comprehensive tests`) |
| Remotes | `origin https://github.com/conghiep1997/platform-api.git` (fetch/push) |
| `git status --short` | 76+ entries observed (modified, deleted, untracked); preserved unchanged in this phase. |

**Key modified (tracked):** `.env.example`, `README.md`, `alembic/env.py`, `app/config/settings.py`, `app/main.py`, `app/models/__init__.py`, `app/observability.py`, `app/routes/ai_hub.py`, `app/routes/anima_accounts.py`, `app/routes/battle_pets.py`, `app/routes/love_lab.py`, `app/security.py`, `app/services/ai_hub/security.py`, `app/services/anima_save_guard.py`, `docker-compose.yml`, `docs/API_VERSIONING.md`, `docs/audit/OPTIMIZATION_ROADMAP.md`, `docs/audit/TECHNICAL_AUDIT.md`, `requirements.txt`, `scripts/backup_legacy_versions.py`, `tests/conftest.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_anima_accounts.py`, `tests/test_performance_regression.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`, `tests/test_users_and_quotas_api.py`.  
**Deleted (tracked):** Capital Flow domain files (3.4.3 scope).  
**Untracked (notable):** `app/deprecation.py`, `app/feature_flags.py`, `app/metrics.py`, `app/utils/`, `app/valkey_client.py`, MCP docs, `docs/dead-code-audit/*`, `test_output.txt`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py`, `tests/test_valkey.py`.

### Frontend (`C:\laragon\www\platform-web`)
| Item | Value |
|---|---|
| Git root | `C:/laragon/www/platform-web` |
| Branch | `master` |
| HEAD | `53b9032` (`refactor: streamline Love Lab API authentication and session management`) |
| Status | 56 changed/untracked entries (ongoing Faction Survival/Anima Arena work + docs); preserved. |

**Relevant history (backend):** `9244140` touched auth/session/valkey-adjacent and test/config paths; prior commits include `17aca71`, `2ae165b`, `2cc75bd`, `865064a`, `495a924` etc. `git blame` range attribution was not reliably obtainable in this environment.

---

## 4. AUTH-001 source-level verification

### 4.1 Exact current implementation (working tree)

**Route:** `app/routes/anima_accounts.py`
- `router = APIRouter(prefix="/anima/accounts", ...)`
- `auth_router = APIRouter(prefix="/auth", ...)` registered in app as `app.include_router(anima_accounts.auth_router, prefix="/api")` (`app/main.py`)
- Effective endpoint: **`POST /api/auth/logout`**, `status_code=204`

```python
@auth_router.post("/logout", status_code=204)
def logout_session(request: Request, response: Response) -> None:
    try:
        token = get_session_token(request)
    except HTTPException as error:
        if error.status_code != 401:
            raise
        token = None
    verifier = get_identity_verifier(request)
    if token and isinstance(verifier, AdminSessionVerifier):
        verifier.revoke(token, request)
    delete_session_cookies(response, request)
```

**Verifier target:** `app/services/ai_hub/security.py`
- `async def revoke(self, token: str, request: Request | None = None, session_factory: Callable | None = None) -> None`
- `async def issue(...) -> tuple[str,int]`, `async def refresh(...) -> tuple[str,int]`, `async def check_login_allowed/record_failed_login/reset_failed_login(...)`
- `def verify(self, token: str, request: Request) -> AuthenticatedIdentity` (**synchronous**)
- `def _load_from_db(...) -> AuthenticatedIdentity | None` (**synchronous**)

### 4.2 Revalidation answers

| # | Question | Evidence-based answer |
|---|---|---|
| 1 | Is `logout_session` still synchronous? | **Yes.** `def logout_session(...)` (no `async`). |
| 2 | Is `AdminSessionVerifier.revoke` still asynchronous? | **Yes.** `async def revoke(...)` in working-tree verifier. |
| 3 | What does `revoke` actually do? | Hashes token (`sha256`), resolves session factory (`explicit arg` → `request.app.state.auth_session_factory` → `self._session_factory` → `SessionLocal`), opens DB session (`with factory() as db`), **if `request is not None` calls `self.verify(token, request)` first**, queries `AdminSession` by `token_hash`; if not found inserts a new `AdminSession` row with `subject="revoked-legacy-session"`, empty roles/scopes, `expires_at = now + LEGACY_SESSION_TTL_SECONDS`, `revoked=True`; if found sets `session.revoked = True`; `db.commit()`. |
| 4 | Does it revoke one session, all sessions, or a token? | **One token/session record** identified by `token_hash` (plus verification path tied to presented token). Does not revoke all sessions for subject. |
| 5 | Does it require a database transaction? | Yes, DB write(s) occur within session context; commit performed in verifier. |
| 6 | Does it commit internally or rely on external transaction? | **Commits internally** (`db.commit()`) inside its own DB session scope. |
| 7 | What happens if the session does not exist? | If request provided, `verify` runs first and typically raises 401 for missing/invalid token (so "not exists" as valid revocable DB row may not be reached in normal cases). If no request and row missing, inserts revoked legacy-session marker row and commits (idempotent blacklist-style behavior). |
| 8 | What happens if session already revoked? | If request provided, `verify` raises 401 when DB row is revoked. If reached without request and row exists, sets revoked True and commits (idempotent). |
| 9 | What happens if DB operation fails? | Catches non-HTTP exceptions and raises `HTTPException(503, "Authentication service is unavailable")`; `HTTPException` (e.g. 401 from verify) is re-raised. |
| 10 | Does route return success before revocation completes? | **Yes, in current defective state.** Sync route calls async `revoke` without awaiting, then immediately deletes cookies and returns 204; coroutine may never be awaited/executed. |
| 11 | Can coroutine be garbage-collected without execution? | **Yes.** Un-awaited coroutine object can be GC'd without running; FastAPI will not await it for a sync route return value. |
| 12 | Does current implementation generate unawaited-coroutine warning? | **Likely/possible at runtime** (not captured in audited logout-specific test run because no logout revocation test executed). Prior 3.4.3.1 reported `RuntimeWarning: coroutine ... was never awaited` in related async/session contexts; not reproduced in Phase 3.5 executed groups. |

**Verification result:** **CONFIRMED DEFECT (AUTH-001).**

### 4.3 Frontend logout contract (inspected)

- `platform-web/src/lib/auth-context.tsx`: `logout` does `await api.post('/auth/logout')` then `clearSession()` in `finally` (local/cloud session cleared even if API fails).
- `platform-web/src/services/api.ts`: `/auth/logout` treated as auth endpoint (special refresh handling context).
- AI Hub frontend uses `/ai-hub/auth/logout` (`src/features/ai-hub/api.ts`).
- Love Lab has lock endpoint `/love-lab/lock` (separate contract) and session checks.

**Implication:** preserving `/api/auth/logout` path/method/status and tolerant client behavior is important; server-side revocation must become reliable without breaking client cleanup flow.

---

## 5. Complete async call-site inventory

**Scope searched:** `app/`, `tests/`, `scripts/` for `AdminSessionVerifier.issue|revoke|verify`, `.issue/.revoke/.verify/.refresh/check_login_allowed/record_failed_login/reset_failed_login`, `issue_shared_session`, `revoke_shared_session`. Also scanned for `asyncio.run`, `create_task`, `ensure_future` near revoke/issue/verify patterns. DB `db.refresh(...)` and unrelated async tasks excluded from verifier inventory.

| # | File | Calling function | Target method | Caller type | Awaited | Execution context | Exception handling | Transaction behavior | Finding |
|---|---|---|---|---|---|---|---|---|---|
| 1 | `app/routes/anima_accounts.py:251` | `issue_shared_session` | `AdminSessionVerifier.issue` | async | Yes | HTTP (auth/session issuance helper) | Propagates verifier HTTP/503 errors | Verifier issues token and commits AdminSession internally | SAFE |
| 2 | `app/routes/anima_accounts.py:336` | `register_account` | `issue_shared_session` | async | Yes | HTTP API | Route/DB/verifier exceptions propagate | Account commit before session issuance; issuance has own commit | SAFE |
| 3 | `app/routes/anima_accounts.py:364` | `login_account` | `issue_shared_session` | async | Yes | HTTP API | Propagates | Login update committed before issuance; issuance commits session | SAFE |
| 4 | `app/routes/anima_accounts.py:385` | `refresh_player_session` | `AdminSessionVerifier.refresh` | async | Yes | HTTP API | 503 if verifier unavailable; else propagates | Refresh verifies/issues/revokes with internal commits | SAFE |
| 5 | `app/routes/anima_accounts.py:405` | `logout_session` | `AdminSessionVerifier.revoke` | **sync** | **No** | HTTP API (`/api/auth/logout`) | Missing token 401 suppressed to `None`; non-401 re-raised; revoke exceptions would not be observed if coroutine not awaited | Intended DB revocation+commit inside async revoke coroutine (not awaited) | **DEFECT (AUTH-001)** |
| 6 | `app/routes/ai_hub.py:75` | `admin_login` | `check_login_allowed` | async | Yes | HTTP API | Propagates 429/503 | Valkey/local tracking (no DB tx) | SAFE |
| 7 | `app/routes/ai_hub.py:78` | `admin_login` | `record_failed_login` | async | Yes | HTTP API | Propagates/fail-open per impl | Tracking side effect | SAFE |
| 8 | `app/routes/ai_hub.py:88` | `admin_login` | `AdminSessionVerifier.issue` | async | Yes | HTTP API | On later failure revokes token and re-raises | Verifier commits session; rollback path attempts async revoke | SAFE |
| 9 | `app/routes/ai_hub.py:105` | `admin_login` | `AdminSessionVerifier.revoke` | async | Yes | HTTP API (error/rollback path) | Invoked before re-raise on workspace setup failure | Verifier commit inside revoke | SAFE |
| 10 | `app/routes/ai_hub.py:121` | `logout` | `AdminSessionVerifier.revoke` | async | Yes | HTTP API (`/ai-hub/auth/logout`) | Missing token 401 suppressed; others propagate | Verifier commit inside revoke | SAFE |
| 11 | `app/routes/ai_hub.py:138` | `refresh_session` | `AdminSessionVerifier.refresh` | async | Yes | HTTP API | Propagates | Internal issue/revoke commits | SAFE |
| 12 | `app/routes/love_lab.py:95` | `get_current_love_lab_admin` | `IdentityVerifier.verify` | sync | N/A (sync method) | HTTP/dependency helper | 401 handled to return None; other HTTP errors re-raised | Read-only verification paths | SAFE |
| 13 | `app/routes/love_lab.py:128` | `login` | `check_login_allowed` | async | Yes | HTTP API | Propagates 429 | Tracking side effect | SAFE |
| 14 | `app/routes/love_lab.py:131` | `login` | `record_failed_login` | async | Yes | HTTP API | Propagates | Tracking side effect | SAFE |
| 15 | `app/routes/love_lab.py:144` | `login` | `AdminSessionVerifier.issue` | async | Yes | HTTP API | Propagates | Verifier commit | SAFE |
| 16 | `app/routes/love_lab.py:169` | `lock` | `AdminSessionVerifier.revoke` | async | Yes | HTTP API | 401 token fetch suppressed | Verifier commit | SAFE |
| 17 | `app/services/ai_hub/security.py:313` | `AdminSessionVerifier.refresh` | `verify` (self) | async method calling sync | N/A (sync target) | Service/auth flow | Propagates 401/503 | Read/validation before DB writes | SAFE |
| 18 | `app/services/ai_hub/security.py:317` | `AdminSessionVerifier.refresh` | `issue` (self) | async | Yes | Service/auth flow | Propagates | Issue commits session | SAFE |
| 19 | `app/services/ai_hub/security.py:318` | `AdminSessionVerifier.refresh` | `revoke` (self) | async | Yes | Service/auth flow | Propagates | Revoke commits revocation | SAFE |
| 20 | `app/services/ai_hub/security.py:340` | `AdminSessionVerifier.revoke` | `verify` (self) | async method calling sync | N/A (sync target) | Service/auth flow | HTTPException re-raised | Validation before revocation write | SAFE |
| 21 | `app/services/ai_hub/security.py:422` | `require_identity` dependency | `IdentityVerifier.verify` | sync dependency | N/A (sync target) | HTTP dependency injection | Propagates 401/503 | Read/validation | SAFE |
| 22 | `tests/test_ai_hub_admin_auth.py:114` | `test_admin_login_bruteforce_protection` (async) | `record_failed_login` | async | Yes | Test | Assertion-driven | N/A (mocked/local) | SAFE |
| 23 | `tests/test_ai_hub_admin_auth.py:116` | `test_admin_login_bruteforce_protection` (async) | `check_login_allowed` | async | Yes | Test | Assertion-driven | N/A | SAFE |
| 24 | `tests/test_users_and_quotas_api.py:52` | helper in test | `AdminSessionVerifier.issue` | async | Yes | Test helper | Propagates | DB session fixture/commit as designed | SAFE |
| 25 | `tests/test_users_and_quotas_api.py:78` | helper in test | `AdminSessionVerifier.issue` | async | Yes | Test helper | Propagates | DB | SAFE |
| 26 | `tests/test_users_and_quotas_api.py:137` | helper in test | `AdminSessionVerifier.issue` | async | Yes | Test helper | Propagates | DB | SAFE |
| 27 | `tests/test_valkey.py:355` | test (async/mocked) | `check_login_allowed` | async | Yes | Test | Assertion-driven | Mocked Valkey/local | SAFE |
| 28 | `tests/test_valkey.py:371` | test (async/mocked) | `check_login_allowed` | async | Yes | Test | Assertion-driven | Mocked | SAFE |
| 29 | `tests/test_valkey.py:387` | test (async/mocked) | `check_login_allowed` | async | Yes | Test | Assertion-driven | Mocked | SAFE |

**Additional inspected (not listed as separate row defects):** `tests/test_valkey.py` contains further awaited failed-login tracking calls consistent with async usage; no unawaited verifier coroutine calls found in `app/`, `tests/`, `scripts/`. `revoke_shared_session` symbol not found.

### 5.1 Inventory summary
- **Total relevant call sites inspected:** **29** primary relevant verifier/session call sites inventoried (+ additional consistent awaited tracking calls reviewed in `tests/test_valkey.py`; no additional defects found).
- **Suspicious/unawaited async call sites:** **1** — `app/routes/anima_accounts.py:405` (`AdminSessionVerifier.revoke`, sync caller, not awaited) = **DEFECT (AUTH-001)**.
- **Sync-target calls classified SAFE:** `AdminSessionVerifier.verify` / `IdentityVerifier.verify` usages (sync API in current implementation).
- **Other async hazards searched:** no `asyncio.run()` inside app/test async contexts; no `create_task`/`ensure_future` wrapping verifier revoke/issue/refresh/verify found.

---

## 6. Logout/session contract

### 6.1 Existing contract (from code and client behavior)

| Aspect | Observed existing behavior | Evidence |
|---|---|---|
| Endpoint(s) | `POST /api/auth/logout` (204) in `anima_accounts.auth_router`; separate `POST /api/ai-hub/auth/logout` (204); Love Lab uses `POST /love-lab/lock` (200 JSON) | Backend route definitions; frontend API usage |
| Authentication requirement | No explicit `Depends(require_player/require_identity)`; route attempts to read token, tolerates missing token when `get_session_token` raises 401 | `logout_session` implementation |
| Session identifier | Bearer token from Authorization header or known session cookies (`devnexus_session`, `ai_hub_session`, `devnexus_love_lab_session` via `get_session_token`) | `app/services/ai_hub/security.py:get_session_token` |
| Scope of revocation | Single presented token/session hash only (when revocation executes) | `AdminSessionVerifier.revoke` token-hash lookup |
| Immediate invalidation | Intended for server-side session/token on successful revocation; access token/session cookie cleared client-side by route (`delete_session_cookies`) and frontend clears local state in `finally` | Cookie deletion + verifier revoke design |
| Idempotency | **Partially implied but not guaranteed by current semantics.** Missing token path returns 204. If token present and verifier called, `revoke` verifies token first (request provided) and may raise 401 for already revoked/expired/invalid tokens; without request it can be idempotent by upserting revoked marker for missing row. | `revoke`/`verify` implementation |
| Repeated logout | Depends: missing token/no valid verifier branch => 204; presenting revoked/invalid token likely 401 due verify-before-revoke when request passed. | Code trace |
| Expired/nonexistent session | `verify` rejects expired/missing/revoked/unauthorized cases with 401; logout currently suppresses only 401 from token extraction, not 401 from revoke path. | Code trace |
| Information disclosure | 401 "Authentication required" / 503 "Authentication service is unavailable" are generic; need to avoid introducing session/account enumeration changes. | Error messages |
| DB failure | `revoke` raises 503 on non-HTTP DB/service errors (after re-raising HTTPException) — but in current defective logout this may not surface because revoke is not awaited. | Verifier implementation + AUTH-001 |
| Shared session/tickets | Revokes shared auth session token record used across integrated auth surfaces; does not revoke unrelated domain tickets except through shared session invalidation semantics. | Architecture inspection |

### 6.2 Confirmed implementation behavior vs proposed behavior requiring approval

| Item | Existing/confirmed behavior | Proposed behavior requiring approval |
|---|---|---|
| Awaited revocation | **Currently not reliably executed** due AUTH-001 | Make revocation actually execute/complete (bug fix) — **should be approved as correctness fix** |
| HTTP status on invalid/revoked token presented to `/api/auth/logout` | Potentially 401 from `revoke->verify` if coroutine executed and request provided (currently masked by unawaited bug) | Preserve, normalize, or make idempotent 204 — **requires explicit product/security approval** |
| DB unavailable during logout | Intended 503 from verifier (if executed); currently may be missed | Surfacing 503 vs best-effort 204+cookie clear — **requires explicit approval** |
| Logout without token | 204 and cookies deleted | Preserve (recommended) |
| Cross-client contract alignment | AI Hub logout already async+awaited revoke; Love Lab lock awaits revoke | Harmonization acceptable if contracts preserved; any status/body change needs approval |

---

## 7. Remediation option comparison

| Criterion | **Option A: Convert route to async and await revoke** | **Option B: Keep synchronous route** | **Option C: Service-layer restructuring** |
|---|---|---|---|
| Correctness | **High.** Directly awaits async DB-backed revocation; ensures coroutine executes. | **Low/uncertain.** Safe bridging to async from sync FastAPI route is non-trivial; `asyncio.run()` unsafe if loop active; thread offloading/blocking wrappers add complexity and failure modes. | **Medium-high possible**, but unnecessary if direct await suffices. |
| FastAPI behavior | Native; FastAPI supports `async def` endpoints. Matches existing async auth routes (`ai_hub.logout`, `refresh`). | Sync endpoints run in threadpool; mixing async verifier calls risks event-loop conflicts/detached coroutines. | Depends on design; may still require async route boundary. |
| DB session lifecycle | Preserves verifier-managed session factory/context and internal commit semantics. | Risk of cross-thread/session misuse if forced. | Could centralize lifecycle but increases scope. |
| Transaction semantics | Unchanged (verifier owns commit/exception mapping). | Hard to preserve safely. | Potentially cleaner long-term but larger refactor. |
| Exception propagation | Natural `await` propagation (401/503) subject to chosen contract. | Easy to accidentally swallow or deadlock. | Configurable but more moving parts. |
| Performance | Minimal overhead; non-blocking DB I/O style consistent with async stack. | Blocking/wrapper overhead or correctness issues. | Unknown/increased. |
| Backward compatibility | **Best.** Path/method/status/body can remain identical; behavior becomes correct. | Tempting declaration compatibility but runtime risk. | Higher API/internal contract risk. |
| Security | Restores intended server-side invalidation. | Risk of persistent valid sessions if implemented poorly. | Can improve, but scope risk. |
| Implementation scope | **Minimal** (single route handler + tests). | Small-looking but risky/hacky. | Large (service interfaces, callers, tests). |
| Regression risk | **Low** if contract preserved and isolated. | **High.** | **Medium-high.** |

### 7.1 Recommended approach

**Recommended: Option A — Convert `logout_session` to `async def` and `await AdminSessionVerifier.revoke(...)`.**

**Why:** it is the minimal, framework-native fix aligned with the verifier’s async contract and existing codebase patterns (AI Hub logout/refresh/login rollback, Love Lab lock, Anima refresh/issue flows). It directly removes the un-awaited coroutine defect without redesigning authentication, changing persistence strategy, or introducing event-loop bridging hacks. Direct awaiting is sufficient because revocation already encapsulates DB lookup/write/commit and error mapping.

**Not recommended:** Option B unsafe loop workarounds; Option C restructuring in this remediation phase.

---

## 8. AUTH-001 remediation design (proposed, not implemented)

### 8.1 Minimal proposed change (future implementation only, pending approval)

**Target file (expected):** `app/routes/anima_accounts.py`

**Conceptual diff scope:**
- Change handler declaration: `def logout_session(...)` → `async def logout_session(...)`
- Change revocation call: `verifier.revoke(token, request)` → `await verifier.revoke(token, request)`
- Preserve: decorator `@auth_router.post("/logout", status_code=204)`, route registration, request/response params, token extraction logic, verifier type check, `delete_session_cookies(response, request)`, 204/no-body behavior **unless product/security approves contract adjustment**.

**No change proposed to:** `AdminSessionVerifier.revoke/issue/refresh/verify` implementations, DB schema/models, cookie names/settings, token format, frontend API path, Valkey/security middleware.

### 8.2 Contract decisions to confirm before implementation

Because `revoke(..., request=request)` verifies before revoking and may raise 401 for invalid/revoked/expired/missing sessions, a correctly awaited fix may expose errors previously hidden by AUTH-001. **Approval required** to choose one:

1. **Preserve verifier semantics (strict):** propagate 401/503 as applicable; may return non-204 for presented invalid tokens (behavioral correction, possible client-visible change).
2. **Best-effort idempotent logout (tolerant):** suppress selected revocation errors (e.g. 401 for already-invalid/revoked token) while still always clearing cookies and returning 204; still surface 503 on DB/service failure if required by policy. **Requires explicit security/product approval and careful implementation/testing.**

**Recommendation for planning:** default to **minimal correctness (await + preserve current explicit control flow)**, then explicitly decide error-handling policy in implementation approval. Frontend already clears local session in `finally`, reducing breakage risk for tolerant success responses.

### 8.3 FastAPI/async/DB considerations

- Async route allows awaiting verifier coroutine safely in request event loop.
- Verifier performs synchronous SQLAlchemy operations inside async method using context-managed session factory; this matches existing working-tree usage (issue/refresh/revoke/login paths) but can block event loop under load (pre-existing design concern, out of scope to redesign).
- Internal verifier commit/exception mapping remains source of truth; route should not introduce separate transaction management.

---

## 9. Regression test specifications (design only, not implemented)

> Deterministic assertions required; avoid arbitrary sleeps. Prefer real test DB/session state assertions (persisted `AdminSession.revoked` and/or verification failure) over mock-only "called" checks. At least one test must prove actual session state/verification result changes.

### Test 1 – Successful logout revokes current session
| Field | Spec |
|---|---|
| **Name** | `test_auth_logout_revokes_persisted_session_and_invalidates_token` |
| **Fixtures** | Existing FastAPI test client/app fixture, test DB/session factory, authenticated Anima/admin-compatible user/session issuance helper |
| **Setup** | Register/login (or issue session) to obtain valid token and confirm authenticated request succeeds (e.g. `/api/anima/accounts/me` or `/api/auth/me` as applicable). Capture token hash or locate `AdminSession` row for token. |
| **Action** | `POST /api/auth/logout` with valid Authorization/cookie token. |
| **Expected result** | 204 response, session cookies cleared per contract, server-side session revoked. |
| **Assertions** | (a) response status 204; (b) corresponding `AdminSession.revoked` is `True` in DB **or** subsequent authenticated request with same token returns 401; (c) cookie deletion headers/behavior as applicable in test client. |
| **Cleanup** | Standard fixture teardown/transaction rollback. |
| **DB/mock** | **Real test DB state preferred** (integration). |

### Test 2 – Revocation is actually awaited before response completion
| Field | Spec |
|---|---|
| **Name** | `test_auth_logout_awaits_revocation_before_response` |
| **Fixtures** | App dependency override/monkeypatch for `AdminSessionVerifier.revoke` or instrumented verifier wrapper; synchronization primitive (e.g. `asyncio.Event` or ordered probe) controlled deterministically. |
| **Setup** | Configure revoke coroutine to record "entered" and delay completion until test releases it (or to set completion flag before returning). Ensure request uses valid token path reaching revoke. |
| **Action** | Invoke logout endpoint; observe ordering. |
| **Expected result** | Revocation coroutine completes (awaited) as part of request handling; route does not finish revocation side effect after response due missing await. |
| **Assertions** | Deterministic proof: completion marker set when response received (or entered+completed ordering observed). Avoid timing sleeps; if synchronization needed, use awaitable events/futures. |
| **Cleanup** | Restore patched verifier. |
| **DB/mock** | **Mock/instrumented async function acceptable** for await-ordering proof, but pair with Test 1 for persisted-state proof. |

### Test 3 – Repeated logout / idempotency
| Field | Spec |
|---|---|
| **Name** | `test_auth_logout_repeated_request_behavior_is_contract_compliant` |
| **Fixtures** | Authenticated session fixture. |
| **Setup** | Create valid session token. |
| **Action** | Call `POST /api/auth/logout` twice (second with same token and/or after cookies cleared, as contract dictates). |
| **Expected result** | Behavior matches approved contract (idempotent 204+cookie clear, or documented 401 on already-invalid token) with no server error. |
| **Assertions** | Status codes/body/cookies per chosen contract; no 500; DB state remains revoked without corruption. |
| **Cleanup** | Fixture teardown. |
| **DB/mock** | Real test DB preferred. |

### Test 4 – Missing or expired session
| Field | Spec |
|---|---|
| **Name** | `test_auth_logout_handles_missing_or_expired_session_per_contract` |
| **Fixtures** | Client without auth; expired/revoked session setup helper (DB-manipulated expiry/revoked flag or crafted expired token as supported). |
| **Setup** | (a) no token/cookie; (b) expired session token; (c) revoked session token (if representable). |
| **Action** | `POST /api/auth/logout` for each case. |
| **Expected result** | Missing token case returns 204 and clears cookies (current behavior). Expired/revoked presented token result follows approved contract (401 or idempotent 204). |
| **Assertions** | Explicit per-case status/headers; no secret/token leakage in errors. |
| **Cleanup** | Fixture teardown. |
| **DB/mock** | Real test DB for persisted expiry/revocation states. |

### Test 5 – Revocation database failure
| Field | Spec |
|---|---|
| **Name** | `test_auth_logout_propagates_revocation_db_failure_per_contract` |
| **Fixtures** | Authenticated session; verifier/session factory patched to raise DB/service exception during revoke. |
| **Setup** | Ensure logout reaches revoke path with valid token. |
| **Action** | `POST /api/auth/logout`. |
| **Expected result** | If contract requires surfacing failure: 503 "Authentication service is unavailable" (or existing mapped error) and cookies behavior as approved; if best-effort approved, 204 with cookies cleared but failure logged/handled (requires explicit approval). |
| **Assertions** | HTTP status/detail mapping, no unhandled exception, no coroutine warning, cookie policy as approved. |
| **Cleanup** | Restore patches. |
| **DB/mock** | Controlled failure injection (mock/faulty session factory) appropriate. |

### Test 6 – Session isolation
| Field | Spec |
|---|---|
| **Name** | `test_auth_logout_revokes_only_presented_session` |
| **Fixtures** | Two distinct authenticated users/sessions (or two sessions same user if supported). |
| **Setup** | Issue token A and token B; verify both valid. |
| **Action** | Logout with token A only. |
| **Expected result** | Token A invalidated; token B remains valid and usable. |
| **Assertions** | A rejected on subsequent authenticated call (401) or DB revoked; B still accepted (200 on protected endpoint). |
| **Cleanup** | Fixture teardown. |
| **DB/mock** | Real test DB preferred. |

### Test 7 – Security regression (cannot revoke another user's session without possessing its token)
| Field | Spec |
|---|---|
| **Name** | `test_auth_logout_cannot_revoke_other_users_session_without_token` |
| **Fixtures** | Two users/sessions with distinct tokens. |
| **Setup** | Obtain token for user A and user B. |
| **Action** | Authenticate/logout context for user A must not accept arbitrary other-session identifier (endpoint currently revokes presented token only; verify no alternate session-id parameter exists). Attempt logout without B's token and confirm B unaffected; if any session identifier input exists, attempt unauthorized/cross-user value. |
| **Expected result** | No unauthorized revocation of B's session; B remains valid. |
| **Assertions** | B's protected endpoint still succeeds; A's presented token behavior follows contract; no enumeration leakage. |
| **Cleanup** | Fixture teardown. |
| **DB/mock** | Real test DB preferred. |

### Additional recommended regression tests (post-fix)

| Test | Purpose |
|---|---|
| `test_ai_hub_auth_logout_still_revokes_session` | Guard existing async AI Hub logout path against regressions. |
| `test_auth_logout_sets_cookie_deletion_headers` | Preserve client/session cleanup contract. |
| `test_auth_logout_no_unawaited_coroutine_warnings` | Run with warning capture for logout path. |

---

## 10. Valkey readiness test matrix (VAL-002 follow-up, design only)

> **No readiness contract changes proposed.** Several cases require product/ops confirmation because "expected" depends on deployment policy.

| State | Expected `/api/ready` status (current observed intent) | Response contract considerations | Should affect readiness? | Established by existing behavior? | Product/ops approval required? |
|---|---|---|---|---|---|
| Valkey available, ping OK | 200 `ready` (if DB ok) | `checks.valkey="ok"`, `checks.database` present | Not negatively | Yes (code path) | No for preservation |
| Valkey unavailable/unconfigured, app non-production | 200 possible if DB ok; valkey may report `unconfigured/unavailable` but not force not-ready alone | Checks include valkey status; overall depends on prod flag logic | Policy-dependent | Partially (code inspection/tests context) | **Yes** to confirm non-prod contract |
| Valkey unavailable/unconfigured, app production | 503 `not_ready` when valkey status != `ok` | `checks.valkey` non-ok, overall not ready | **Yes, by current implementation** | Yes (code inspection) | **Yes** to confirm intended prod policy |
| Connection timeout | Likely `unavailable` -> 503 in prod | Reason bounded/redacted | Policy-dependent | Implementation suggests timeout-bounded client settings | **Yes** |
| Connection refused | `unavailable` -> 503 in prod | Error reason captured safely | Policy-dependent | Yes in behavior pattern | **Yes** |
| Client not initialized | `unavailable` or `unconfigured` depending on settings/init result | Fail-open init but strict prod readiness possible | Policy-dependent | Yes | **Yes** |
| Client closed/shutdown race | `unavailable`/error during probe | No hangs/leaks; bounded | Should not crash | Not fully established | **Yes** |
| Health-check exception | `unavailable` | 503 in prod, 200/503 non-prod per policy | Policy-dependent | Yes (exception handled) | **Yes** |
| Cancellation/timeout during readiness | Request cancellation or timeout behavior undefined | Must not hang; bounded | N/A | **Not established** | **Yes** |
| Valkey optional dependency configuration (future) | Configurable | Explicit flag/mode | Product decision | **No** | **Yes** |

**Not assumed:** Valkey must always be mandatory in all environments.

---

## 11. Authentication degradation test matrix (VAL-002 / AUTH-003 follow-up, design only)

| Scenario | Current observed behavior (working tree) | Intentional? | Requires security/product decision? | Test design note |
|---|---|---|---|---|
| Valkey available, single instance | Distributed tracking/rate-limit via Valkey scripts; fallback not used | Likely intended | Confirm | Mock/integration tests for allow/deny/reset windows |
| Valkey unavailable at runtime, single instance | Many paths fail-open or fall back (rate-limit/login tracking helpers catch errors; init logs and continues) | **Unclear** (availability-first) | **Yes** | Simulate client `None`/eval errors; assert explicit expected allow/deny behavior per policy |
| Valkey unconfigured (`VALKEY_URL` missing) | Local in-memory fallback for rate-limit/failed-login in inspected implementation | Likely intended for local/dev | **Yes** (prod expectations) | Assert local fallback behavior and prod readiness interaction |
| Multiple instances, Valkey available | Shared counters/state in Valkey | Intended for distributed consistency | Confirm | Integration/multi-process simulation or contract tests against Valkey |
| Multiple instances, Valkey unavailable | Fallback becomes per-instance memory; distributed enforcement lost | **Probably not desired**, but may be accepted fail-open | **Yes (critical)** | Define expected behavior (fail-open vs fail-closed) |
| Rate-limit state missing/reset | New window allows requests until threshold reached | Expected | Confirm thresholds | Boundary tests with deterministic clock/time control |
| Failed-login state lost/stale | Counters may reset early or not shared; can weaken brute-force protection | Risk under degradation | **Yes** | Validate window TTL/reset semantics and outage behavior |
| Readiness says not ready (prod, Valkey down) but app still serves some paths if running | Possible operational mismatch | Unclear | **Yes** | Align readiness gating, startup, and request-path enforcement policy |

**No fail-open/fail-closed policy invented or changed in this plan.**

---

## 12. Git provenance analysis

| File/component | Evidence | Assessment |
|---|---|---|
| `app/routes/anima_accounts.py` | Modified vs HEAD; working tree contains async `register/login/refresh/issue_shared_session` awaiting async verifier, but sync `logout_session` with unawaited async `revoke`. HEAD had sync verifier contract in related auth flow. | **MIXED_CHANGES / UNRESOLVED_PROVENANCE.** AUTH-001 may be an omission introduced during async migration or may coexist with unrelated edits; exact hunk origin not established. |
| `app/services/ai_hub/security.py` | Modified vs HEAD; converted to async Valkey-backed failed-login tracking and async `issue/refresh/revoke`. | **UNRESOLVED_PROVENANCE.** Major concurrent change relative to cleanup phases. |
| `app/routes/ai_hub.py`, `app/routes/love_lab.py` | Modified to await async verifier methods (including logout/lock/revoke paths). | Consistent with async migration; **UNRESOLVED_PROVENANCE** for timing/author. |
| `app/main.py`, `app/config/settings.py`, `docker-compose.yml`, `app/security.py`, `app/valkey_client.py` (untracked) | Valkey/observability/runtime wiring present; `app/main.py`/settings/compose also include 3.4.3-attributable removals. | **MIXED_CHANGES / UNRESOLVED_PROVENANCE.** |
| `tests/test_anima_accounts.py`, `tests/test_users_and_quotas_api.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_valkey.py` (untracked) | Test additions/adaptations aligned with async/session/save-guard behavior. | **UNRESOLVED_PROVENANCE.** |
| 3.4.3/3.4.3.2 cleanup artifacts | Capital Flow deletions and F-001 recovery clearly evidenced in prior phases; `tests/test_performance_regression.py` recovery attributable to 3.4.3.2. | Cleanup did **not** show evidenced causal link to AUTH-001; but overlapping worktree prevents certainty. |

**AUTH-001 line provenance conclusion:** cannot be conclusively classified as pre-3.4.3, during 3.4.3, or post-3.4.3. **Preserve `UNRESOLVED_PROVENANCE`.** Do not attribute fault to cleanup.

### 12.1 Change-isolation recommendation (future implementation phase)

| Item | Recommendation |
|---|---|
| **Minimal likely implementation files** | `app/routes/anima_accounts.py` (logout handler await/async fix only). Possibly `tests/*` for new/updated regression tests (only if explicitly authorized in implementation phase). |
| **Existing modified files requiring extra protection** | `app/routes/anima_accounts.py` (large concurrent edits), `app/services/ai_hub/security.py`, `app/main.py`, `app/config/settings.py`, `app/security.py`, `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `tests/test_anima_accounts.py`, `tests/conftest.py`, untracked `app/valkey_client.py` and other unrelated work. |
| **Proposed minimal diff scope** | Single-function edit in logout handler (signature + await) with no refactors, no formatting sweep, no import cleanup, no behavior changes outside approved contract. |
| **Tests before/after (safe, local)** | Before: targeted auth/anima/faction-ticket/version-valkey regression subsets already known; after: new AUTH-001 logout regression tests + `tests/test_anima_accounts.py`, `tests/test_faction_survival_ticket.py`, `tests/test_ai_hub_admin_auth.py` (if environment-safe), relevant version/perf smoke. Full suite only if feasible/approved. |
| **Explicitly out of scope** | Valkey implementation/config, verifier refactor, token/cookie schema changes, DB migrations/schema, frontend changes, rate-limit policy, readiness contract changes, cleanup of unrelated modified/untracked files. |

---

## 13. Proposed implementation file scope

| File | Proposed action (future, approval-gated) | Rationale | Scope limit |
|---|---|---|---|
| `app/routes/anima_accounts.py` | Edit `logout_session` only | Fix AUTH-001 unawaited async revoke | No other route/service refactors |
| `tests/` (specific new or existing auth logout test file/module, TBD) | Add/update AUTH-001 regression tests | Prove awaited revocation and persisted invalidation | Only tests necessary for AUTH-001/contract |
| `docs/dead-code-audit/*` (if required by process) | Record implementation/audit outcome | Traceability | No rewrite of prior phase reports |

**No other files expected to change for minimal AUTH-001 remediation.**

---

## 14. Explicitly protected files and components

| Protected item | Reason |
|---|---|
| All pre-existing modified/untracked files not listed in approved minimal scope | Unresolved provenance / user work preservation |
| `app/services/ai_hub/security.py` verifier logic | Out of minimal scope unless a blocking defect proven; high regression/security risk |
| `app/valkey_client.py`, `app/security.py`, Valkey settings/compose/env | VAL-002/AUTH-003 follow-up only; not AUTH-001 fix |
| `app/main.py`, middleware, readiness, lifespan | No readiness/auth bootstrap redesign |
| `app/routes/ai_hub.py`, `app/routes/love_lab.py`, Faction Survival ticket/session/realtime code | Working async paths; avoid collateral behavior changes |
| DB schema/models/migrations/Alembic history | No data/schema changes authorized |
| `.env`, `.env.example`, secrets, Docker/CI/deployment manifests | Security/ops risk; out of scope |
| Frontend repositories/files | Contract preserved; no client changes planned |
| `tests/test_performance_regression.py` recovery, 3.4.x audit reports | Preserve established evidence/history |
| Protected domains/functionality (Backlog2Redmine, AI Hub, Love Lab, Pet World, Battle Pets, Anima Arena/auth, Faction Survival, Slither Arena, version APIs, realtime/WebSocket, World Boss wake) | No regressions permitted |

---

## 15. Implementation risks

| Risk | Level | Mitigation |
|---|---|---|
| Awaiting revoke exposes previously hidden 401/503 behavior (contract shift) | Medium | Decide and approve logout error policy before implementation; add contract tests. |
| Edit in heavily modified file causes accidental merge/format drift or touches unrelated hunks | High (process) | Minimal single-function patch; no formatting; diff review constrained to logout handler. |
| Verifier `verify`-before-revoke semantics make idempotent logout non-trivial | Medium | Explicit test cases for revoked/expired/missing tokens; approval for tolerant handling if needed. |
| Sync SQLAlchemy work inside async verifier/revoke blocks event loop under load | Low (pre-existing) | Out of scope; note only. |
| Hidden dependency on broken behavior (clients/tests assuming 204 despite invalid token) | Medium | Contract inventory + regression tests + frontend behavior considered. |
| Concurrent unresolved auth/Valkey changes mask or compound failures | Medium | Run targeted baseline/after tests; isolate diff; do not modify unrelated files. |
| Full suite instability/timeout obscures regressions | Medium | Use targeted safe suites first; document unexecuted coverage. |

---

## 16. Approval requirements

| Requirement | Why |
|---|---|
| **Explicit approval to implement AUTH-001 fix** (Phase 3.6 or equivalent) | This phase is planning-only. |
| **Logout error/idempotency contract decision** | Awaited revoke may surface 401/503 previously masked; choose strict propagation vs tolerant idempotent 204 policy. |
| **Approval of minimal file scope** (expected `app/routes/anima_accounts.py` + authorized tests/docs only) | Protect unrelated/unprovenanced worktree changes. |
| **Approval to run/modify tests in implementation phase** | No test changes permitted now. |
| **Security/product approval for any readiness or fail-open/fail-closed policy changes** | VAL-002/AUTH-003 matrices identify decisions but no policy is selected. |
| **No broad git restore/reset/cleanup** | Must preserve all current modified/untracked files. |

---

## 17. Final readiness decision

### `READY_WITH_APPROVAL_REQUIRED`

**Justification:**
- AUTH-001 defect is **confirmed** in current working tree with a clear, minimal, technically justified remediation (**Option A: async route + await revoke**).
- Existing logout contract is **partially understood** from code and frontend usage, but correct awaited behavior may expose previously hidden 401/503 outcomes; **error/idempotency policy requires explicit approval**.
- Regression tests are **specified sufficiently** to verify awaited revocation, persisted state/verification change, isolation, failure handling, and security constraints.
- Change scope is **small and isolatable in principle**, but target file has **unresolved provenance/concurrent modifications** and implementation must be carefully constrained.
- No Valkey redesign or schema change is required for AUTH-001.

**Not `READY_FOR_AUTH001_IMPLEMENTATION`** because contract/error-semantics approval and careful isolation against unprovenanced concurrent edits are still required.  
**Not `NOT_READY_PROVENANCE_BLOCKED`** because the defect and minimal fix location are clear enough to plan a controlled patch.  
**Not `NOT_READY_ROOT_CAUSE_UNCLEAR`** because the async/sync mismatch is directly evidenced.

---

## 18. Final response summary (for handoff)

- **Final readiness decision:** `READY_WITH_APPROVAL_REQUIRED`
- **AUTH-001 verification result:** **CONFIRMED** — `POST /api/auth/logout` (`app/routes/anima_accounts.py:logout_session`) is sync and calls async `AdminSessionVerifier.revoke` without `await`; revocation may not execute. Verifier revoke is async, DB-backed, internally committing, and verifies token first when request is provided.
- **Async call sites inspected:** **29** primary relevant verifier/session call sites inventoried (+ additional consistent awaited tracking calls reviewed in `tests/test_valkey.py`; no extra defects found).
- **Suspicious/unawaited call sites:** **1** (`app/routes/anima_accounts.py:405`, AUTH-001).
- **Recommended remediation:** **Option A (minimal):** convert `logout_session` to `async def` and `await verifier.revoke(token, request)`, preserving route contract pending explicit error/idempotency approval.
- **Required regression tests:** Successful logout with persisted invalidation, awaited-revocation proof, repeated logout, missing/expired session, DB failure propagation, session isolation, and unauthorized cross-session revocation prevention (plus optional AI Hub/logout contract guards).
- **Valkey follow-up scope:** VAL-002 readiness/lifecycle compatibility matrix; AUTH-003 failed-login/rate-limit degradation and multi-instance policy matrix (design only, no code/config changes).
- **Provenance limitations:** `UNRESOLVED_PROVENANCE`/mixed changes in auth, Valkey, runtime, and test files; blame unavailable; cannot attribute AUTH-001 to cleanup phases.
- **Approval requirements:** implement authorization, logout error/idempotency policy decision, minimal file-scope approval, test-change approval for implementation phase, no Valkey/policy/contract redesign without security-product approval.
- **Exact report path:** `platform-api/docs/dead-code-audit/PHASE_3_5_1_AUTH_FIX_PLAN.md`
- **Files changed other than the planning report:** **None.**
