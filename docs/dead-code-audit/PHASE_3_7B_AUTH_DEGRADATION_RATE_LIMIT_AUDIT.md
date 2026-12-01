# PHASE 3.7B – AUTHENTICATION DEGRADATION & RATE-LIMIT AUDIT

**Date:** 2026-11-12 (UTC)  
**Mode:** Read-only forensic audit + remediation planning. **No implementation, no policy/config/test/code changes, no auth/rate-limit/Valkey data mutation.**  
**Depends on:** Phase 3.7A architecture findings (actual Valkey client/lifecycle/readiness behavior).  
**Scope:** Backend primary. Frontend inspected for material effect: **no direct evidence** of frontend-side logic that changes backend Valkey degradation/rate-limit correctness; frontend retry/session UX may be affected by backend responses but was not modified or deeply behavior-tested here.

---

## 1. Executive summary

- **Actual architecture (confirmed):** two related but distinct protection mechanisms exist: (1) **HTTP request rate limiting middleware** (`app/security.py`) using Valkey sliding-window Lua eval when `VALKEY_URL` configured, else local in-memory fallback; configured Valkey client/eval errors **fail-open** (allow). (2) **Failed-login tracking in `AdminSessionVerifier`** (`app/services/ai_hub/security.py`) using Valkey Lua scripts when configured; **check fails-closed 503** on client-none/eval error when configured, while **record/reset can fall back to local memory** on some unavailable/eval-error paths; unconfigured uses local fallback. AI Hub and Love Lab login endpoints use verifier check/record/issue flows. Anima account login/register use separate in-memory `limit_auth_attempts` in `app/routes/anima_accounts.py` (not Valkey-backed).
- **Key degradation/security concerns (partially confirmed/potential risks):** AUTH-003A mixed fail-open/fail-closed/fallback semantics across components and methods create inconsistent protection and availability under Valkey outage; AUTH-003B `record_failed_login` fallback-to-local when Valkey configured but failing can undercount distributed failures; AUTH-003C client-key derivation differs (`request.client.host` in auth routes/issue vs trusted-proxy-aware `extract_client_ip_from_request` in middleware and verifier refresh), creating bypass/evasion and observability inconsistency risks; AUTH-003D per-process in-memory fallbacks/state not shared across instances and reset on restart; AUTH-003E logging includes `client_ip/client_key` and raw error substrings in some paths (privacy/cardinality/diagnostic exposure considerations).
- **Multi-instance:** with healthy shared Valkey, Lua-script counters are designed for shared atomic-ish updates (code-level intent), but real distributed correctness/concurrency is **NOT_VERIFIED**. With Valkey outage, instances can diverge (middleware may fail-open allow; failed-login checks may fail closed 503; some record/reset paths may update local memory only), enabling availability impact and/or threshold inconsistency.
- **AUTH-001 regression protection:** proposed Phase 3.7 batches do **not** require changing `POST /api/auth/logout`, `logout_session` async/await, revocation semantics, cookie deletion, 204 success behavior, or existing verify-before-revoke behavior.

**Overall Phase 3.7B assessment:** `PARTIALLY_CONFIRMED` (significant code-level evidence; real outage, concurrency, and multi-instance behaviors `NOT_VERIFIED`).

---

## 2. Baseline and Git state

### Backend
| Item | Value |
|---|---|
| Root | `C:/laragon/www/platform-api` |
| Branch | `master` |
| HEAD | `9244140b02537765d649bcd919ddbc0592838b7b` |
| Status | 76 pre-existing modified/deleted/untracked entries (preserved). Auth/Valkey-relevant: `M app/security.py`, `M app/services/ai_hub/security.py`, `M app/routes/ai_hub.py`, `M app/routes/love_lab.py`, `M app/routes/anima_accounts.py`, `M tests/test_ai_hub_admin_auth.py`, `M tests/test_anima_accounts.py`, `?? app/valkey_client.py`, `?? tests/test_valkey.py`, `?? app/utils/network.py`, etc. (`UNRESOLVED` provenance) |

### Frontend
| Item | Value |
|---|---|
| Root | `C:/laragon/www/platform-web` |
| Branch | `master` |
| HEAD | `53b903242ef934490c34e25dcbee9888823fbdee` |
| Status | 56 pre-existing modified/untracked entries (preserved). No material backend auth-degradation logic identified. |

---

## 3. Authentication architecture inventory

| Component | File/function | Storage backend | Key dimensions | Expiration | Failure behavior |
|---|---|---|---|---|---|
| HTTP request rate limit middleware | `app/security.py:rate_limit_middleware`, `_rate_limit_valkey`, `_rate_limit_local` | Valkey sorted set (`devnexus:ratelimit:{client_ip}`) when configured; else in-memory `request_history` dict | Client IP from `extract_client_ip_from_request` (trusted-proxy aware) | Sliding window 60s (`WINDOW_SECONDS`), Lua removes old entries and sets key expiry; local prunes timestamps | **Valkey configured but client None/eval error: fail-open allow** + warning logs. Returns 429 with `Retry-After` when denied. OPTIONS and `/api/health` bypass; dev/test localhost/testclient bypass. |
| Failed-login check (verifier) | `app/services/ai_hub/security.py:AdminSessionVerifier.check_login_allowed`, `_failed_login_valkey`, `_failed_login_local` | Valkey hash/script key `devnexus:failed_login:{client_key}` when configured; else local `_failed_attempts_local` | `client_key` (caller-provided; routes pass `request.client.host or "unknown"`; refresh path in verifier uses `extract_client_ip_from_request`) | Window 300s (`FAILED_LOGIN_WINDOW_SECONDS`), max 10 failures; Lua resets window on expiry and sets key TTL; local resets on window expiry | **Valkey configured + client None/eval error in `_failed_login_valkey`: fail-closed 503** `Authentication service temporarily unavailable`. Valkey unconfigured: local fallback allow/check logic. Over limit: 429. |
| Failed-login record | `AdminSessionVerifier.record_failed_login` | Valkey when configured and client available; fallback to local on client None/eval error; local when unconfigured | Same keying as above | Same window semantics | **Configured but unavailable/error during record can fall back to local in-memory** (warning logged), creating potential distributed undercount/inconsistency. |
| Failed-login reset | `AdminSessionVerifier.reset_failed_login` | Valkey `DEL` when configured/client available; local pop when unconfigured; logs warnings/errors if Valkey issues | Same key | N/A (delete/reset) | May not clear distributed state on Valkey errors while check path is strict; can contribute to inconsistent state. |
| Session issuance/reset side effect | `AdminSessionVerifier.issue` | Calls `check_login_allowed` and `reset_failed_login`; persists session in DB | `client_key` + identity/session token hash | Session TTL configured by verifier/settings | If check raises (429/503), issue aborts; DB persistence errors mapped to 503. |
| AI Hub admin login | `app/routes/ai_hub.py:admin_login` | DB user auth + verifier failed-login tracking + DB-backed admin session issuance | `client_key = request.client.host or "unknown"` (not trusted-proxy helper) | As verifier/session settings | Check before auth; records failed login on invalid credentials; issues session/reset on success; rollback revokes issued token on workspace setup failure. |
| Love Lab unlock/login | `app/routes/love_lab.py:unlock_love_lab` | DB admin auth + verifier failed-login tracking + shared session issuance | `client_key = request.client.host or "unknown"` | As verifier/session settings | Similar to AI Hub (check, record on failure, issue on success). |
| Anima account login/register throttling | `app/routes/anima_accounts.py:limit_auth_attempts`, `login_account`, `register_account` | In-memory per-process `AUTH_ATTEMPTS` deque map | `"{action}:{ip}"` with `request.client.host` (bypasses `testclient` and test env) | 900s rolling window, max 10 login / 5 register per IP | 429 on excess; no Valkey/distributed consistency. Separate from verifier failed-login. |
| Session verification/revocation | `app/services/ai_hub/security.py` (`verify`, `refresh`, `revoke`, `get_session_token`, cookie helpers) | DB `AdminSession` (+ legacy token path) | Token hash/cookies/headers | Session expiry/revocation flags | **AUTH-001 closed:** logout now awaits async revoke. Not a Valkey dependency. |
| Password verification (admin/system) | `app/services/system_users.py:authenticate_admin_user` | DB-backed user/password hash | Username/password | N/A | Constant-ish flow using dummy hash when user missing/inactive/non-admin; returns None on failure. |

**Notable architecture observation:** failed-login keying and HTTP rate-limit keying use different client identity sources/helpers in parts of the codebase (`request.client.host` vs `extract_client_ip_from_request`), and different storage/consistency models exist across endpoints.

---

## 4. Failed-login flow

### 4.1 AI Hub admin login (`app/routes/ai_hub.py:admin_login`)
1. Resolve `AdminSessionVerifier` from app state; derive `client_key = request.client.host if request.client else "unknown"` (no trusted-proxy normalization).
2. `await verifier.check_login_allowed(client_key)` (may raise 429 or 503 depending on backend/state).
3. Authenticate admin user against DB (`authenticate_admin_user`).
4. On invalid credentials: `await verifier.record_failed_login(client_key)` then raise 401 `Invalid admin credentials`.
5. On success: update `last_login_at`, build identity, `await verifier.issue(identity, client_key, session_factory)` which internally does `check_login_allowed` + `reset_failed_login` + DB session persist/commit.
6. Ensure admin workspace/membership; on failure revoke issued token (awaited) and re-raise.
7. Set session cookie and return token/expiry/workspace.

### 4.2 Love Lab unlock (`app/routes/love_lab.py:unlock_love_lab`)
1. Require `AdminSessionVerifier`; `client_key = request.client.host or "unknown"`.
2. `await verifier.check_login_allowed(client_key)`.
3. Authenticate admin; on failure `await verifier.record_failed_login(client_key)` then 401.
4. Build admin identity and `await verifier.issue(...)` (internal check/reset/persist).
5. Set session cookie and return success/token payload.

### 4.3 Anima login (`app/routes/anima_accounts.py:login_account`)
1. `limit_auth_attempts(request, "login", 10)` — local in-memory, 429 after threshold in 900s window (bypassed in test env/testclient).
2. Lookup player by username/email; reject missing/inactive with 404, wrong password with 401.
3. On success update `last_login_at`, commit DB, issue shared session via `issue_shared_session` (verifier `issue` path) and return token.
4. **No verifier `record_failed_login` on failed password/unknown user observed.** Verifier failed-login tracking is not used for Anima credential failures in the same way as AI Hub/Love Lab.

### 4.4 Failed-login tracking internals (`AdminSessionVerifier`)
- **Valkey configured, check path:** Lua `FAILED_LOGIN_SCRIPT` used in `_failed_login_valkey` for check semantics? (code calls eval in check; script increments and returns allowed/failures) and **fails closed 503** if client missing or eval errors.
- **Valkey configured, record path:** attempts eval; on missing client or eval error logs fallback and increments local in-memory counter.
- **Valkey configured, reset path:** attempts DEL; on missing client/error logs warning/error and does not raise in observed paths.
- **Unconfigured:** local in-memory fixed window counters (`_failed_attempts_local`, cleanup when map large).
- **Atomicity:** Valkey path relies on Lua script atomicity (`EVAL`); local path is in-process Python state (not atomic across processes/workers/instances). Concurrent correctness **NOT_VERIFIED**.
- **Reset semantics:** `issue()` resets after successful allowed issuance/check; login endpoints record on credential failure and rely on `issue()` reset on success (AI Hub/Love Lab). Anima path differs.

---

## 5. Rate-limit storage and key design

| Aspect | Observed | Evidence | Assessment |
|---|---|---|---|
| HTTP middleware key | `devnexus:ratelimit:{client_ip}` | `app/security.py:_rate_limit_valkey` | Namespaced; IP-based only |
| Failed-login key | `devnexus:failed_login:{client_key}` | `app/services/ai_hub/security.py` | Namespaced; caller-provided key |
| IP normalization / trusted proxies | Middleware uses `extract_client_ip_from_request` (trusted proxy CIDRs, XFF/X-Real-IP handling); auth routes mostly use raw `request.client.host` for verifier client key | `app/utils/network.py`, `app/security.py`, `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `app/routes/anima_accounts.py`, `verifier.refresh` uses extracted IP | **Inconsistency risk:** protections can key on different identities for same request flow |
| Account normalization | Failed-login keys not account-based; credential endpoints may reveal existence via differing responses (e.g. Anima returns 404 for missing/inactive vs 401 for wrong password) | Route code | `POTENTIAL_RISK` for enumeration/throttling scope mismatch (pre-existing behavior, not introduced by 3.7) |
| TTL/expiration | Rate limit 60s sliding window; failed-login 300s window; Lua sets EXPIRE | Scripts/settings/constants | Consistent in code; clock/time source differences `NOT_VERIFIED` |
| Key cardinality/memory | Middleware local map bounded by cleanup (`MAX_TRACKED_CLIENTS`); failed-login local map cleans when >10k; Valkey keys expire | Code inspection | Potential growth/abuse considerations `NOT_VERIFIED` under load |
| Privacy | Keys may contain IP/client identifiers; logs emit `client_ip/client_key` in warnings/events | `app/security.py`, `app/services/ai_hub/security.py` | **POTENTIAL_RISK** for sensitive logging/high cardinality (no passwords/tokens logged by design) |
| Hashing/collision | No hashing of client keys observed | Inspection | Raw identifiers stored/logged in components; collision risk low but privacy trade-off present |

---

## 6. Valkey degradation behavior

| State | HTTP rate limiting (`app/security.py`) | Failed-login check (`AdminSessionVerifier.check_login_allowed`) | Failed-login record/reset | Evidence | Verification status |
|---|---|---|---|---|---|
| 1. Valkey available | Valkey Lua sliding window; 429 on exceed | Valkey Lua/script path; 429 on exceed | Valkey eval/DEL | `app/security.py`, `app/services/ai_hub/security.py` | `PARTIALLY_CONFIRMED` (mock/unit tests) |
| 2. Temporarily unavailable (configured, client None) | **Fail-open allow** + warning | **Fail-closed 503** | Record/reset may log fallback and use local or warn (no raise in observed paths) | Same modules | `CONFIRMED` by code/tests for key paths |
| 3. Timeout / eval error | **Fail-open allow** + warning | **Fail-closed 503** (eval error wrapped) | Record: fallback to local on eval error; reset: logs warning/error | Same modules | `CONFIRMED` by code/tests (mocked exceptions) |
| 4. Connection refused | Treated as Redis/client errors -> similar to unavailable/error paths | Similar (503 on check) | Similar fallback/logging possibilities | Error handling | `NOT_VERIFIED` with real refused connection |
| 5. Authentication rejected by Valkey | Init/command errors as RedisError/Exception -> unavailable/error handling | Check likely 503; record/reset fallback/log | Same | `app/valkey_client.py`, verifier | `NOT_VERIFIED` |
| 6. Restarting | Transient errors possible | 503 on check failures; middleware may allow | Fallback/local divergence possible | Inferred from handlers | `NOT_VERIFIED` |
| 7. Recovery after outage | If startup init failed, no auto re-init (per 3.7A); runtime recovery depends on driver/client state | May remain unavailable until restart in startup-fail case | Inconsistent | 3.7A findings + code | `PARTIALLY_CONFIRMED` |
| 8. Partial command failures | Eval-specific failures caught broadly | Check 503; record/reset may diverge | Mixed | Broad exception handling | `NOT_VERIFIED` |
| 9. Pool exhaustion | Driver/timeout errors likely | Check 503; middleware fail-open on errors | Possible fallback | Pool config only | `NOT_VERIFIED` |

**Cross-endpoint note:** Anima login/register throttling (`limit_auth_attempts`) is local in-memory only and independent of Valkey/failure states.

---

## 7. Multi-instance consistency

| Model | Counter consistency | Concurrent failed logins | Threshold bypass opportunity | Expiration/reset consistency | Security implications | Operational availability | Verification |
|---|---|---|---|---|---|---|---|
| A. Single instance | Valkey-backed paths consistent if available; local fallbacks process-local | Lua intended atomic; local not cross-process | Limited to local/proxy-key issues | Consistent per backend used | Baseline depends on policy | High if Valkey healthy | `PARTIALLY_CONFIRMED` |
| B. Multiple instances, shared Valkey | Intended shared counters for Valkey paths | Shared state if all use same keys and Valkey healthy | Possible if client-key derivation inconsistent (IP source) or mixed endpoints bypass verifier tracking | Shared TTL/reset in Valkey | Better than local-only, but keying/auth-path gaps matter | Good when healthy | `POTENTIAL_RISK` / `NOT_VERIFIED` under load |
| C. Multiple instances, independent local fallback | **Not shared** across instances | Each instance tracks separately | **Yes, potential distributed bypass** by spreading attempts across instances when local fallback active or when middleware fails open and login checks behave differently | Independent, restart resets | Brute-force resistance can degrade materially | Higher availability in some fail-open paths | `PARTIALLY_CONFIRMED` (code), real exploitability `NOT_VERIFIED` |
| D. Multiple instances, Valkey outage | Divergent: middleware may fail-open; failed-login checks may fail closed 503 on affected routes; record/reset may update local only in some cases | Inconsistent across components/instances | Mixed: some endpoints unavailable (503), others may be under-protected if alternate throttles weak | Inconsistent | Can create denial-of-service or under-protection depending on path | Degraded/unpredictable | `POTENTIAL_RISK` |

**Explicit assessment:** implementation can **potentially allow** distributed failed-login attempts to bypass intended shared thresholds in scenarios involving per-instance local fallback, middleware fail-open behavior, or endpoint-specific throttling differences. This is classified as **POTENTIAL_RISK** (not a confirmed exploited vulnerability) because multi-instance/runtime behavior was not exercised.

---

## 8. Fail-open/fail-closed comparison

| Policy | Security | Availability | Multi-instance consistency | Operational complexity | Main risks |
|---|---|---|---|---|---|
| Option A — Fail-open | Low under outage (brute-force/rate abuse exposure) | High | Poor if protections dropped; local-only not shared | Low | Abuse during dependency outage, inconsistent enforcement |
| Option B — Fail-closed | High for protected actions | Low (auth/features may deny users during outage) | Consistent denial behavior possible | Low-medium | Self-inflicted outage/DoS, user lockout during infra issues |
| Option C — Bounded local fallback | Medium (per-instance only, restart/reset bypass windows) | Medium-high | Poor across instances | Medium | Distributed threshold bypass, memory/TTL management, recovery reconciliation |
| Option D — Durable shared fallback (e.g. DB) | Potentially high if atomic/correct | Medium (DB coupling/load) | Good if shared store | High | Contention, latency, transaction complexity, coupling failures |

**Current state (observed, mixed):** middleware configured-Valkey errors fail-open; verifier failed-login check fails-closed 503 on configured Valkey unavailability/eval error; some record/reset paths fall back locally; unconfigured uses local fallbacks. This is not a single coherent policy.

**Recommendation (proposal only):** `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` — select explicit policy per endpoint class (admin login, shared session issuance, general API rate limiting) with multi-instance requirements (D2/D3), then align check/record/reset/readiness/observability atomically.

---

## 9. Observability

| Capability | Observed | Evidence | Gap/risk |
|---|---|---|---|
| Distinguish Valkey unavailable / fail-open / fallback / fail-closed | Partial structured/extra logs exist (`valkey_failed_login_fail_closed`, `valkey_failed_login_fallback`, `valkey_rate_limit_fail_open`, `rate_limit_exceeded`) | `app/security.py`, `app/services/ai_hub/security.py`, `app/valkey_client.py` | Not complete across all paths/states; no unified metrics confirmed |
| Distinguish 429 rate limit vs 401 invalid credentials vs 503 auth service unavailable | HTTP statuses/messages differ in code paths | Routes/verifier/middleware | Client-visible, but operational correlation/metrics coverage `NOT_VERIFIED` |
| Lockout threshold / counter reset events | Reset/fallback logged in some cases | Verifier logs | No comprehensive counter-state telemetry; possible high-cardinality identifiers |
| Sensitive data exposure risk | No passwords/tokens intentionally logged; `client_ip/client_key` and truncated error strings logged; readiness may include Valkey error reason | Logging calls, `valkey_health_check` | **POTENTIAL_RISK:** IP/identifier logging and error detail exposure; must avoid secrets/tokens/raw credentials |

**Proposed metrics/log events (planning only, no implementation):** counters for `auth_rate_limit_allowed/denied`, `failed_login_check_allowed/denied/unavailable`, `valkey_fallback_activated`, `valkey_command_error`, `auth_degradation_mode` (bounded enum labels only), and readiness dependency status gauges; avoid user IDs/emails/tokens/raw IPs as metric labels.

---

## 10. AUTH-001 regression protection

- **Status:** `AUTH001_CLOSED_VERIFIED` (Phases 3.6 / 3.6.1).
- **Constraint:** Phase 3.7 remediation planning **must not** change `POST /api/auth/logout`, `logout_session` async/await, `await verifier.revoke(...)` semantics, cookie deletion, 204 successful response, or existing verify-before-revoke behavior.
- **Assessment:** No VAL-002/AUTH-003 finding in this audit requires logout semantic changes. Any future proposal affecting logout/idempotency/verify-before-revoke is **OUT_OF_SCOPE for Phase 3.7** and requires separate explicit approval (**Decision D5: keep separate/unchanged**).

---

## 11. Existing test coverage

| Area | File(s) | Type | Coverage | Gaps |
|---|---|---|---|---|
| Valkey client/rate-limit/failed-login unit behavior | `tests/test_valkey.py` | Unit/mock + local | Allow/deny, rate-limit fail-open, failed-login check fail-closed, reset call, script presence, local fallback basics | No full route-level degradation matrix, no record/reset consistency under outage, no IP-keying consistency tests |
| Real Valkey/integration/multi-worker | `tests/test_valkey.py` (marked integration) | Integration | Intended shared script behavior | **NOT_RUN_SAFETY_BOUNDARY** (8 deselected in safe run) |
| Admin auth flows | `tests/test_ai_hub_admin_auth.py` | Integration/API (test env) | Login/session/admin behaviors in configured test setup | Limited Valkey outage/failover assertions |
| Anima auth/accounts | `tests/test_anima_accounts.py`, `tests/test_anima_logout_auth001.py` | Integration/API | Register/login/refresh/save/logout/session contracts | No distributed rate-limit/failed-login policy tests |
| General security/rate-limit regression | `tests/test_security_regression.py` | Integration | Security behaviors (not exhaustively Valkey degradation) | Degradation and multi-instance not covered |

**Safe execution performed:** `python -m pytest -q tests/test_valkey.py -k "not integration"` → **40 passed, 8 deselected, 2 warnings** (exit 0).

---

## 12. Confirmed findings

| Field | Content |
|---|---|
| Finding ID | AUTH-003-OBS1 |
| Severity | MEDIUM |
| Confidence | HIGH |
| Verification status | CONFIRMED |
| Location | `app/security.py:_rate_limit_valkey/rate_limit_middleware`; `app/services/ai_hub/security.py:check_login_allowed/record_failed_login/reset_failed_login` |
| Evidence | Middleware fails open on Valkey client/eval errors when configured. Failed-login check fails closed 503 on client-none/eval error when configured. Failed-login record/reset can fall back to local memory or log warnings on errors while unconfigured uses local fallback. |
| Root cause | Mixed degradation policy implementation across components/methods |
| Impact | Inconsistent availability and protection under Valkey outage; possible undercounting or denial depending on path |
| Reproduction | Confirmed by code and unit/mock tests; runtime outage `NOT_VERIFIED` |
| Recommended action | Define and implement coherent approved policy (D2/D3), align check/record/reset and middleware behavior |
| Approval required | Yes (security/product/ops) |

| Field | Content |
|---|---|
| Finding ID | AUTH-003-OBS2 |
| Severity | MEDIUM |
| Confidence | HIGH |
| Verification status | CONFIRMED |
| Location | `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `app/routes/anima_accounts.py`, `app/services/ai_hub/security.py:refresh`, `app/security.py`, `app/utils/network.py` |
| Evidence | Auth routes/verifier issue paths often pass `request.client.host` as `client_key`; middleware and verifier refresh use `extract_client_ip_from_request` with trusted proxy handling. Different throttling systems also exist for Anima (`limit_auth_attempts`, local in-memory). |
| Root cause | Inconsistent client identity/key derivation and protection mechanisms |
| Impact | Possible throttling bypass/evasion, unfair blocking, inconsistent auditability across proxy deployments and endpoints |
| Reproduction | Confirmed by code inspection; exploitability `NOT_VERIFIED` |
| Recommended action | Standardize trusted identity extraction and keying per approved policy; document endpoint coverage |
| Approval required | Yes (security/ops) |

---

## 13. Potential risks

| Field | Content |
|---|---|
| Finding ID | AUTH-003-R1 |
| Severity | HIGH |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | `app/services/ai_hub/security.py`, `app/security.py`, local fallback stores |
| Evidence | Local in-memory counters/fallbacks are per-process; multi-instance deployments with outage/fallback can diverge; middleware may allow requests on Valkey errors |
| Root cause | Non-shared fallback state and mixed fail-open behavior |
| Impact | Distributed brute-force/rate-abuse threshold bypass opportunities during degradation; or inconsistent denial (503/429) |
| Reproduction | Not verified in multi-instance runtime |
| Recommended action | Policy decision D2/D3 + shared/atomic/bounded fallback strategy and multi-instance tests |
| Approval required | Yes (security/product) |

| Field | Content |
|---|---|
| Finding ID | AUTH-003-R2 |
| Severity | MEDIUM |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | `app/services/ai_hub/security.py:record_failed_login/reset_failed_login` |
| Evidence | On Valkey eval/client errors in configured mode, record falls back to local; reset logs and may not restore distributed state; check remains strict 503 on unavailability in key paths |
| Root cause | Inconsistent state mutation behavior under partial failures |
| Impact | Counter drift, false lockout persistence or undercounting depending on sequence/recovery |
| Reproduction | Not verified with real Valkey fault injection |
| Recommended action | Make state transitions atomic/consistent per approved outage semantics |
| Approval required | Yes |

| Field | Content |
|---|---|
| Finding ID | AUTH-003-R3 |
| Severity | LOW |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | `app/security.py`, `app/services/ai_hub/security.py`, `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `app/routes/anima_accounts.py` |
| Evidence | Different endpoints use different throttling/tracking mechanisms and response patterns (e.g. 404 vs 401 in Anima, separate local limiter) |
| Root cause | Heterogeneous auth/throttle implementations |
| Impact | Uneven protection, enumeration hints, inconsistent operator expectations |
| Reproduction | Partially confirmed by code; security impact `NOT_VERIFIED` |
| Recommended action | Inventory and normalize protections under explicit product/security requirements |
| Approval required | Yes |

| Field | Content |
|---|---|
| Finding ID | AUTH-003-R4 |
| Severity | LOW |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | Logging in `app/security.py`, `app/services/ai_hub/security.py`; readiness reason in `app/valkey_client.py` |
| Evidence | Logs include `client_ip/client_key` and truncated error strings; readiness may expose dependency reason |
| Root cause | Observability/debuggability trade-off |
| Impact | Privacy/high-cardinality logging and limited operational detail; possible internal detail exposure |
| Reproduction | Not fully assessed in production-like telemetry pipeline |
| Recommended action | Define sanitized, low-cardinality structured observability plan |
| Approval required | Yes (security/ops) |

---

## 14. Missing tests

| Gap | Proposed deterministic test | Setup/trigger | Expected/assertion | Real Valkey? | Multi-instance? |
|---|---|---|---|---|---|
| Route-level failed-login degradation matrix | `test_admin_login_degradation_matrix` / `test_love_lab_unlock_degradation_matrix` | Valkey configured/unconfigured, client None, eval timeout/error | Status/side effects match approved D2 policy (429/503/401), no counter corruption | Mock + real integration | No, then Yes |
| Record/reset consistency under outage | `test_failed_login_record_reset_consistency_on_valkey_failure` | Force eval errors on record/reset/check separately | No silent divergence; state follows approved semantics | Mock + real | No |
| Middleware fail-open vs auth fail-closed interaction | `test_request_rate_limit_and_login_protection_interaction_during_outage` | Simulate Valkey outage mid-run | Documented/approved combined behavior; readiness/degradation signals consistent | Mock + real | No |
| Multi-instance bypass resistance | `test_distributed_failed_login_threshold_across_instances` | Two app instances/processes, shared Valkey then outage | Threshold enforcement per D3; no unintended bypass beyond accepted policy | Yes | **Yes** |
| Concurrent increments/reset race | `test_failed_login_atomicity_and_reset_race` | Parallel failed logins and successful login/reset | Counters monotonic/consistent per policy; no negative/stale bypass | Yes | Optional |
| Client-key normalization/trusted proxy | `test_failed_login_client_key_uses_trusted_proxy_policy` | Requests via trusted/untrusted proxy headers | Same canonical keying for equivalent clients; spoof resistance per config | No (mock request) | No |
| Restart recovery | `test_failed_login_state_after_restart_and_valkey_recovery` | Populate counters, restart app/Valkey | Behavior matches approved persistence/ephemeral policy | Yes | Optional |
| Anima endpoint protection parity | `test_anima_login_throttle_semantics_documented_and_enforced` | Repeated login/register failures | Expected limiter behavior and endpoint-specific policy alignment | No | No |

---

## 15. Proposed remediation batches

### Batch 3.7B-1 — Failed-login tracking correctness
- **Objective:** Make failed-login check/record/reset state transitions consistent and atomic per approved semantics.
- **Confirmed root causes addressed:** AUTH-003-OBS1 (partial), AUTH-003-R2.
- **Files likely to change:** `app/services/ai_hub/security.py`, `app/routes/ai_hub.py`, `app/routes/love_lab.py`, possibly `app/routes/anima_accounts.py` (only if policy requires parity), tests.
- **Files explicitly excluded:** logout/revoke behavior (AUTH-001), unrelated domains.
- **Implementation steps:** unify configured-outage behavior for check/record/reset; ensure no divergent local fallback unless approved; normalize client key derivation helper usage; harden reset/issue sequencing.
- **Required tests:** degradation matrix, concurrency/race, endpoint regressions.
- **Acceptance criteria:** no silent counter drift; deterministic responses per policy.
- **Rollback considerations:** revert to prior verifier behavior with documented risk.
- **Security impact:** high.
- **Dependencies:** D2, D3, D4.
- **Required approvals:** security/product.
- **Estimated complexity:** HIGH.

### Batch 3.7B-2 — Rate-limit degradation policy
- **Objective:** Apply approved outage policy consistently to HTTP rate limiting and auth protections.
- **Confirmed root causes addressed:** AUTH-003-OBS1, AUTH-003-R1.
- **Files likely to change:** `app/security.py`, `app/valkey_client.py` (health/integration hooks), `app/main.py` (readiness alignment if approved), `app/services/ai_hub/security.py`, config/docs/tests.
- **Files excluded:** logout contract, DB schema, frontend.
- **Implementation steps:** implement selected fail-open/closed/bounded-local/durable-shared strategy; align readiness signaling; add bounded fallbacks and recovery behavior as approved.
- **Required tests:** outage/recovery, multi-instance, abuse-resistance regressions.
- **Acceptance criteria:** behavior matches approved D1/D2/D3; no unintended global outage or silent protection loss.
- **Rollback considerations:** feature flags/config rollback where safe.
- **Security impact:** high.
- **Dependencies:** 3.7A-1/3.7A-2, D1–D3.
- **Required approvals:** security/product/ops.
- **Estimated complexity:** HIGH.

### Batch 3.7B-3 — Observability and regression coverage
- **Objective:** Provide safe visibility and durable regression tests for degradation modes.
- **Confirmed root causes addressed:** AUTH-003-R4 and test gaps.
- **Files likely to change:** logging/metrics modules, `app/security.py`, `app/services/ai_hub/security.py`, `tests/*`.
- **Files excluded:** sensitive data sinks, unrelated features.
- **Implementation steps:** add bounded structured events/metrics (no PII/secrets/high-cardinality labels), document runbooks, add failure-injection/multi-instance test suites.
- **Required tests:** observability assertions (sanitized), integration/failure-injection (safe env), regression suite stability.
- **Acceptance criteria:** operators can distinguish modes; no sensitive leakage; critical scenarios covered.
- **Rollback considerations:** disable metrics/log hooks.
- **Security impact:** medium (improves detection, must avoid leakage).
- **Dependencies:** 3.7B-1/3.7B-2 preferred.
- **Required approvals:** ops/security.
- **Estimated complexity:** MEDIUM.

---

## 16. Approval decisions

### D1 — Valkey outage and readiness
**Evidence:** production readiness fails when Valkey status != `ok` (`app/main.py`), while consumers have mixed degradation behavior; unconfigured Valkey currently yields not-ready in prod.  
| Option | Trade-off | Recommendation |
|---|---|---|
| Whole backend unready | Strong safety signal, potential unnecessary outage | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Only Valkey-required features affected | Higher availability, needs feature-level enforcement/reporting | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Differentiated readiness | Accurate but complex | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |

### D2 — Authentication during Valkey outage
| Option | Trade-off | Recommendation |
|---|---|---|
| Fail-open | Availability high, brute-force/distributed abuse risk high (especially if middleware already allows) | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Fail-closed | Security high, login/admin access may be unavailable (503/denial) | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Bounded local fallback | Partial availability, per-instance bypass/restart reset risk | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Durable shared fallback | Consistency/security potential, DB coupling/complexity | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |

### D3 — Multi-instance rate-limit consistency
| Option | Practical meaning | Recommendation |
|---|---|---|
| Strict shared atomic counters | All relevant instances enforce same thresholds via shared atomic store (Valkey/DB) | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` (strongest security) |
| Bounded eventual consistency | Short windows of divergence acceptable; requires careful design | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Per-instance fallback with accepted limitations | Explicitly accept bypass/reduced protection during fallback | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |

### D4 — Counter and TTL semantics
| Option | Implication | Recommendation |
|---|---|---|
| Fixed window | Current-style windows; simple but boundary effects | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Sliding window | Smoother enforcement; more state/complexity | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Token bucket | Rate shaping; different semantics from failed-login lockouts | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Lockout period after threshold | Stronger brute-force control; UX/availability impact | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |

**No thresholds/durations selected.**

### D5 — Logout idempotency
- **Current behavior:** missing token -> existing 204/cookie-clearing path preserved; presented revoked/expired/invalid token follows existing verify-before-revoke contract (401 observable after AUTH-001 fix). No idempotent-204 policy change authorized.
- **Decision:** **Keep separate from Phase 3.7; unchanged.** Any change requires explicit separate approval. `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` (separate scope).

---

## 17. Limitations

- No real Valkey outage/failover, no production/staging, no multi-instance runtime, no concurrency/load verification.
- Integration tests for real Valkey marked but not run (`NOT_RUN_SAFETY_BOUNDARY`): target DB/flush/namespace/destructive potential not safely established.
- Frontend behavior under backend 429/503 degradation not fully exercised (backend-only primary audit).
- Worktree contains extensive unresolved-provenance concurrent changes; findings reflect inspected current files.
- No implementation, no tests/config/docs modified, no Valkey/auth data mutated.

**Explicit statement:** This report is investigation/planning only. No implementation was performed.
