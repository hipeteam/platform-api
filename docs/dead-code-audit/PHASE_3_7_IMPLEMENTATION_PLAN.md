# PHASE 3.7 IMPLEMENTATION PLAN

## 1. Executive summary

This document constitutes the implementation-ready planning output for Phase 3.7. It is a plan-only artifact and does not change runtime behavior, tests, configuration, migrations, deployment files, or application code.

### Repository status recorded before planning

- Backend repo: `C:/laragon/www/platform-api` on branch `master` at `HEAD 9244140b02537765d649bcd919ddbc0592838b7b`
- Frontend repo: `C:/laragon/www/platform-web` on branch `master` at `HEAD 53b903242ef934490c34e25dcbee9888823fbdee`
- Backend working tree: existing modified/untracked files preserved; provenance recorded as `UNRESOLVED` for overlapping changes.
- Frontend working tree: existing modified/untracked files preserved; no material Valkey/auth degradation logic identified in frontend code paths inspected.

### Confirmed facts

- `app/valkey_client.py` owns the global async Valkey client and pool lifecycle. `init_valkey()` and `close_valkey()` are invoked from `app/main.py` lifespan startup and shutdown.
- `app/security.py` uses a Valkey-backed atomic sliding-window Lua script when configured; when Valkey is configured but unavailable or errors, it returns a fail-open response (`allow`) for general HTTP rate limiting.
- `app/services/ai_hub/security.py` uses failed-login tracking via a Valkey Lua script when configured. `AdminSessionVerifier.check_login_allowed()` is fail-closed when Valkey is configured but unavailable; `record_failed_login()` and `reset_failed_login()` may fall back to local in-memory state when Valkey is unavailable or errors.
- `app/main.py` uses `/api/health` as liveness-only and `/api/ready` for dependency readiness. In production, a non-`ok` Valkey status currently contributes to non-ready status.
- `app/routes/ai_hub.py` and `app/routes/love_lab.py` derive the failed-login key from `request.client.host` while `app/services/ai_hub/security.py` uses `extract_client_ip_from_request(request)` during refresh; middleware also uses `extract_client_ip_from_request`.
- `app/utils/network.py` contains trusted-proxy-aware IP extraction, but auth route use is not fully consistent with the middleware and verifier paths.
- `AUTH-001` remains closed; the plan explicitly does not reopen logout semantics or the existing `logout_session` async/await contract.

### Recommendation

The Phases 3.7A and 3.7B findings support a single coherent direction: implement a differentiated readiness model and a strict shared atomic counter abstraction, with a durable shared fallback that is explicitly chosen and reviewed before enabling in production. The recommended default architectural direction is: keep Valkey as the primary shared path, do not silently permit in-memory process-local fallback outside a clearly isolated development mode, and require any fallback to be shared across instances and durable across restarts.

This plan intentionally does not implement code, migrations, or infrastructure changes. It proposes the safe architecture and batch sequencing required for a future implementation after explicit approval.

---

## 2. Approved D1-D5 decision register

### D1 — Readiness strategy: C — Differentiated readiness

- Confirmed requirement: readiness must discriminate between liveness and capability-specific dependency readiness.
- Requirement impact: `/api/health` remains a liveness concept; `/api/ready` should reflect capability-specific dependencies without implying a single global readiness boolean is universally correct.
- Planning outcome: define capability-by-capability readiness for DB, migration state, Valkey, auth/session verification, and general API rate limiting and report degraded status without exposing sensitive infra internals.

### D2 — Authentication degradation strategy: D — Durable shared fallback

- Confirmed requirement: if Valkey is unavailable, auth and rate-limit counters must use a durable shared fallback, not a process-local memory store.
- Requirement impact: fallback must be shared across backend instances and survive process restarts.
- Planning outcome: evaluate existing DB-backed shared counter patterns before selecting a fallback technology; no new infra dependency is assumed or approved.

### D3 — Multi-instance consistency: A — Strict shared atomic counters

- Confirmed requirement: all backend instances must observe consistent shared counters under concurrency.
- Requirement impact: check/increment/reset semantics must be atomic and shared; per-process counters are unacceptable.
- Planning outcome: define a shared atomic counter abstraction and require concurrency-safe DB or shared-store semantics for both Valkey and fallback paths.

### D4 — Counter semantics: A — Preserve existing semantics

- Confirmed requirement: preserve thresholds, windows, TTLs, lockout semantics, and existing response contracts.
- Requirement impact: no sliding windows or new lockout strategies unless separately approved.
- Planning outcome: preserve existing 60-second API rate-limit window and 300-second failed-login window as the current semantics unless later evidence shows otherwise.

### D5 — Logout contract: unchanged

- Confirmed requirement: AUTH-001 remains closed; the async `logout_session` flow, revocation semantics, endpoint path, cookie behavior, and success contract remain unchanged.
- Planning outcome: no logout redesign is included in Phase 3.7.

---

## 3. Source verification evidence (mandatory inspection)

The following source files were inspected read-only. Exact file/function references are recorded below.

### 3.1 `app/valkey_client.py`

| Symbol | Location | Behavior |
|---|---|---|
| `get_valkey_client()` | line 26 | Returns global `_valkey_client` (`Optional[redis.Redis]`). |
| `is_valkey_configured()` | line 38 | Returns `bool(settings.valkey_url)`. |
| `is_valkey_available()` | line 45 | Returns configured AND client not None. |
| `init_valkey()` | line 56 | Creates pool + Redis client, `PING`s. On `RedisError` logs warning, leaves client `None`, does **not** raise (app starts degraded). |
| `close_valkey()` | line 105 | Closes client and pool on shutdown. |
| `valkey_health_check()` | line 136 | Returns `status=unconfigured` if no URL; `status=unavailable` if client None or `PING` fails; `status=ok` on success. |
| `RATE_LIMIT_SCRIPT` | line 144 | Lua sliding-window script: `ZREMRANGEBYSCORE key -inf window_start_sec`, `ZCARD key`, if `count >= limit` returns `{0, retry_after_sec}` from oldest entry score, else `ZADD key now_sec now_sec-random` and `EXPIRE key ceil(window_sec)+1`, returns `{1, 0}`. |
| `FAILED_LOGIN_SCRIPT` | line 178 | Lua rolling-window script: `HMGET key window_start failures`; if `stored_window_start == nil` sets to `now_sec`; if `now_sec - stored_window_start >= window_sec` resets `window_start=now_sec`, `failures=0`; otherwise keeps `window_start` and `failures += 1`; `HMSET` new state; `EXPIRE key ceil(window_sec)+1`; if `failures >= max_failures` returns `{0, failures}` else `{1, failures}`. |
| `FAILED_LOGIN_RESET_SCRIPT` | line 214 | `DEL key`; returns `1`. |
| `FAILED_LOGIN_GET_SCRIPT` | line 220 | Read-only check; returns `{1, failures}` or `{0, 0}` if window expired. |

**CONFIRMED:** Valkey is configured through settings; if `VALKEY_URL` is not set, the app continues without initializing Valkey. `init_valkey()` failure leaves client as `None` and allows startup to continue.

### 3.2 `app/security.py`

| Symbol | Location | Behavior |
|---|---|---|
| `MAX_REQUESTS` | line 17 | `300`. |
| `WINDOW_SECONDS` | line 18 | `60`. |
| `request_history` | line 43 | `dict[str, list[float]]` per-process in-memory rate-limit state. |
| `_rate_limit_valkey(client_ip)` | line ~48 | Fail-open: if client None returns `(True, 0)`; on eval error returns `(True, 0)`. Uses `RATE_LIMIT_SCRIPT`. |
| `_rate_limit_local(client_ip, now)` | line ~75 | Per-process sliding list; prunes entries older than `now - WINDOW_SECONDS`; if `len(history) >= MAX_REQUESTS` returns `(False, retry_after)`. |
| `rate_limit_middleware(request, call_next)` | line ~95 | Skips OPTIONS and `/api/health`; bypasses localhost in non-production; if `is_valkey_configured()` uses `_rate_limit_valkey` else `_rate_limit_local`; returns 429 with `Retry-After` on deny. |

**CONFIRMED:** Middleware rate limiting fails open when Valkey is configured but unavailable or errors. Local fallback is per-process only (`request_history` dict), not shared across instances.

### 3.3 `app/services/ai_hub/security.py`

| Symbol | Location | Behavior |
|---|---|---|
| `FAILED_LOGIN_WINDOW_SECONDS` | line 25 | `300`. |
| `FAILED_LOGIN_MAX_ATTEMPTS` | line 27 | `10`. |
| `AdminSessionVerifier._failed_attempts_local` | `__init__` | `dict[str, tuple[float, int]]` per-process failed-login fallback state. |
| `AdminSessionVerifier._failed_login_valkey(client_key, now_ns)` | line ~69 | Fail-closed: if configured but client None raises 503; on eval error raises 503. Runs `FAILED_LOGIN_SCRIPT`. Returns `(failures, allowed)`. |
| `AdminSessionVerifier._failed_login_local(client_key, now)` | line ~110 | Per-process rolling window; increments failures; allowed if `failures < MAX_ATTEMPTS`. |
| `AdminSessionVerifier.check_login_allowed(client_key)` | line ~136 | If configured calls `_failed_login_valkey` (which increments failures); else local. If not allowed raises 429. |
| `AdminSessionVerifier.record_failed_login(client_key)` | line ~170 | If configured and client available runs `FAILED_LOGIN_SCRIPT` (increments); if client None or eval error falls back to `_failed_login_local` silently. |
| `AdminSessionVerifier.reset_failed_login(client_key)` | line ~196 | If configured and client available `FAILED_LOGIN_RESET_SCRIPT` (`DEL`); on error logs warning only; if not configured pops local entry. |
| `AdminSessionVerifier.issue(...)` | line ~219 | `check_login_allowed(client_key)` then `reset_failed_login(client_key)` then persists `AdminSession` row and commits. |
| `AdminSessionVerifier.revoke(token, request, ...)` | line ~340 | Verifies token (if request present), marks `AdminSession.revoked=True` or inserts revoked legacy row, commits. On non-HTTPException error raises 503. |
| `AdminSessionVerifier.verify(token, request)` | line ~285 | Sync DB lookup of `AdminSession` by `token_hash`; checks revoked/expiry; returns identity or 401/503. |

**CONFIRMED:** `check_login_allowed()` and `record_failed_login()` are separate operations, and both mutate state (both increment via `FAILED_LOGIN_SCRIPT`). `check_login_allowed` is fail-closed (503); `record_failed_login` falls back to local memory; `reset_failed_login` logs warning silently on error.

### 3.4 `app/routes/ai_hub.py`

- `admin_login` (line ~85): `client_key = request.client.host if request.client else "unknown"`; calls `verifier.check_login_allowed(client_key)`; on invalid user calls `verifier.record_failed_login(client_key)` then 401; on success calls `verifier.issue(identity, client_key, ...)`.
- `logout` (line ~160): extracts token, `await verifier.revoke(token, request)`, `delete_session_cookies(response, request)`, returns 204.
- `refresh_session` (line ~180): `verifier.refresh(old_token, request)` which uses `extract_client_ip_from_request(request)` for client_key.

### 3.5 `app/routes/love_lab.py`

- `unlock_love_lab` (line ~250): `client_key = request.client.host if request.client else "unknown"`; `verifier.check_login_allowed(client_key)`; on invalid admin `verifier.record_failed_login(client_key)` then 401; on success `verifier.issue(identity, client_key, ...)`.

### 3.6 `app/routes/anima_accounts.py`

| Symbol | Location | Behavior |
|---|---|---|
| `AUTH_ATTEMPTS` | line 43 | `dict[str, deque[float]]` per-process in-memory Anima throttling state. |
| `limit_auth_attempts(request, action, maximum)` | line 46 | Skips in test env; `ip = request.client.host`; key `f"{action}:{ip}"`; prunes entries older than 900s; if `len(history) >= maximum` raises 429 "Thử lại sau vài phút."; appends `now`. |
| `logout_session(request, response)` | line ~395 | `@auth_router.post("/logout", status_code=204)`; `async def`; extracts token (suppresses 401 to None); `await verifier.revoke(token, request)` if token and verifier is `AdminSessionVerifier`; `delete_session_cookies(response, request)`; returns 204. |

**CONFIRMED:** Anima login/register throttling uses a separate per-process local deque (`AUTH_ATTEMPTS`), 900-second window, keyed by `action:ip`, using `request.client.host`. Not shared across instances.

### 3.7 `app/utils/network.py`

| Symbol | Location | Behavior |
|---|---|---|
| `TrustedProxyConfig` | line ~14 | Parses comma-separated CIDRs from `settings.trusted_proxy_cidrs`; `is_trusted(ip)` checks membership. |
| `extract_client_ip(headers, remote_addr, x_forwarded_for, x_real_ip)` | line ~52 | If no trusted proxies configured, returns `remote_addr`. If direct connection from trusted proxy, trusts `X-Real-IP` then first non-trusted IP in `X-Forwarded-For`. If direct connection not from trusted proxy, returns `remote_addr`. |
| `extract_client_ip_from_request(request)` | line ~118 | Builds headers dict, `remote_addr = request.client.host if request.client else "unknown"`, delegates to `extract_client_ip`. |

**CONFIRMED:** Trusted-proxy helper exists but is not used consistently across auth routes (ai_hub/love_lab/anima use raw `request.client.host`; middleware and refresh use `extract_client_ip_from_request`).

### 3.8 `app/main.py`

| Symbol | Location | Behavior |
|---|---|---|
| `lifespan` | line ~110 | Validates production settings, `SELECT 1` DB check, `await init_valkey()`, yields, shutdown cancels tick task, `dispose_engine()`, `await close_valkey()`. |
| `health_check()` | line ~330 | `GET /api/health`; returns `{"status": "ok"}`; no dependency checks. Liveness-only. |
| `readiness_check()` | line ~335 | `GET /api/ready`; checks database, migration head (production only), Valkey; returns `{"status": "ready", "checks": {...}}` 200 or `{"status": "not_ready", ...}` 503. In production, Valkey status != "ok" forces `overall_ready = False`. |

### 3.9 `app/database/session.py`

| Symbol | Location | Behavior |
|---|---|---|
| `engine` | module level | `create_engine(settings.database_url)`; SQLite uses `StaticPool`/`check_same_thread=False`; else `pool_pre_ping=True`, pool_size/max_overflow/pool_recycle/pool_timeout from settings. |
| `SessionLocal` | module level | `sessionmaker(autocommit=False, autoflush=False, bind=engine)`. |
| `get_db()` | module level | Yields `SessionLocal()`, closes in finally. |
| `dispose_engine()` | module level | `engine.dispose()`. |

**CONFIRMED:** Backend already uses SQLAlchemy and a shared database; DB is shared across instances, survives restarts, is durable. Alembic migrations managed in `alembic/versions/` (head `202611100005` per `settings.alembic_expected_head`).

### 3.10 Tests inspected

| Test file | Relevant coverage |
|---|---|
| `tests/test_valkey.py` | Valkey lifecycle init/close/health; trusted proxy IP extraction; `FAILED_LOGIN_SCRIPT` behavior (multiple invocations, window expiry, `check_login_allowed`, `reset_failed_login`); `RATE_LIMIT_SCRIPT` structure. Marked `integration` tests exist (8 deselected in safe run). |
| `tests/test_ai_hub_admin_auth.py` | `record_failed_login`, `check_login_allowed`, login/logout flow, wrong password 401, production admin login. |
| `tests/test_security_regression.py` | Protected route 401, login failures, expired token, Anima register/login throttling, `request_history` cleared between tests. |
| `tests/test_anima_logout_auth001.py` | AUTH-001 regression: revoke persists, await-before-cookie-deletion, missing token 204, repeated revoked token 401, DB failure 503, session isolation. |

---

## 4. HIGH-001 — Failed-login window semantics (verified against source)

### 4.1 Exact behavior confirmed from `FAILED_LOGIN_SCRIPT` (valkey_client.py:178-213)

1. **`window_start` anchoring:** `window_start` is anchored to the timestamp of the **first failure in the current window**. It is set to `now_sec` only when `stored_window_start == nil` (first ever) or when the window has expired (`now_sec - stored_window_start >= window_sec`). It is **not updated on every failure**.

2. **Algorithm classification:** The failed-login tracker is a **rolling window anchored to first failure** (fixed-duration window, reset on expiry). It is **not** a sliding window. The HTTP rate limiter (`RATE_LIMIT_SCRIPT`) is the true sliding window (sorted set with per-event scores). These are distinct algorithms and must not be conflated.

3. **TTL refresh:** `EXPIRE key math.ceil(window_sec) + 1` is executed on every invocation of `FAILED_LOGIN_SCRIPT`, so TTL is refreshed after every failure (and every `check_login_allowed` call, since that also runs the script).

4. **300-second boundary:** When `now_sec - stored_window_start >= 300`, the script resets `window_start = now_sec` and `failures = 0`. At the exact boundary, the window expires and a new window begins with the current request as the first failure.

5. **Separate operations:** `check_login_allowed()` and `record_failed_login()` are separate operations. Both invoke `FAILED_LOGIN_SCRIPT`, which **always increments** `failures` by 1. Therefore `check_login_allowed()` is itself a mutating check-and-increment. On a failed login, `admin_login`/`unlock_love_lab` call `check_login_allowed` (increment #1) then `record_failed_login` (increment #2), so each failed login attempt increments the counter twice.

6. **Concurrency:** The entire `FAILED_LOGIN_SCRIPT` body runs as a single Lua `EVAL`, so check-and-increment is atomic within Valkey. However, because `check_login_allowed` already incremented, a concurrent `record_failed_login` for the same attempt will increment again. Two concurrent login attempts serialize on the Lua script; both can pass `check_login_allowed` if failures remain below threshold after each increment, then both increment again on failure.

7. **Threshold blocking:** The script returns `{0, failures}` (blocked) when `failures >= max_failures` (10). The attempt that pushes `failures` to 10 is blocked. Effectively, because each failed attempt increments twice (check + record), approximately 5 failed login attempts are permitted before the 6th `check_login_allowed` blocks (failures reaches 10). This is the **actual, verified behavior** and must be preserved as-is (D4).

8. **Reset on success:** `AdminSessionVerifier.issue()` calls `check_login_allowed(client_key)` (increment), then `reset_failed_login(client_key)` (`DEL` key), then persists the `AdminSession` row and commits. Reset occurs **after the check increment but before session persistence** (within the same `issue()` call, before DB commit).

9. **Error handling:**
   - `check_login_allowed`: fail-closed. If Valkey configured but client None → HTTP 503 "Authentication service temporarily unavailable". On eval error → HTTP 503.
   - `record_failed_login`: **not** fail-closed. If client None or eval error → falls back to `_failed_login_local` silently, returns normally.
   - `reset_failed_login`: logs warning on error, does not raise.

### 4.2 Corrected terminology (do not change semantics)

| Term | Correct usage | Status |
|---|---|---|
| rolling window | `FAILED_LOGIN_SCRIPT` failed-login tracker (300s, anchored to first failure, reset on expiry) | CONFIRMED |
| sliding window | `RATE_LIMIT_SCRIPT` HTTP rate limiter (60s, sorted-set per-event scores) | CONFIRMED |
| fixed window | Not used by current Valkey scripts | N/A |
| lockout | Failed-login protection blocks when `failures >= 10`; reset on success via `DEL` | CONFIRMED |
| threshold | `FAILED_LOGIN_MAX_ATTEMPTS = 10`; `MAX_REQUESTS = 300` | CONFIRMED |

### 4.3 Missing evidence / UNVERIFIED

- The double-increment behavior (check + record = 2 increments per failed attempt) is confirmed from source but **not** asserted by any existing test. Tests call `check_login_allowed` and `record_failed_login` separately without asserting the exact failure count after a full login cycle.
- Concurrent login-attempt behavior at the threshold under real Valkey concurrency is not tested (`NOT_RUN_SAFETY_BOUNDARY`).

---

## 5. HIGH-002 — DB fallback candidate analysis (design, not approved)

Two candidate DB representations are evaluated. Neither is approved; both remain `UNVERIFIED` until prototype validation.

### Candidate 1 — Per-event timestamp records (exact sliding-window equivalent for rate limiting)

**Representation:** A counter-events table keyed by `(counter_scope, client_key, event_ts)` where each allowed/request event inserts one row with a monotonic timestamp.

| Evaluation criterion | Assessment |
|---|---|
| Exact expiration boundary | Rows with `event_ts <= now - window_sec` are deleted before counting; boundary matches `ZREMRANGEBYSCORE` semantics exactly. |
| Timestamp precision | Database `DateTime(timezone=True)` provides microsecond precision; sufficient for 60s window. |
| Concurrent insert/check | Single transaction: `DELETE expired`, `COUNT rows in window`, `INSERT new row`, commit. Atomic within one DB transaction. |
| Atomic check-and-increment | Achieved via `SELECT ... FOR UPDATE` on a scope/row lock or a single serializable transaction wrapping delete+count+insert. |
| Oldest-event calculation | `MIN(event_ts)` over rows in window; `Retry-After = ceil(oldest_ts + window_sec - now)`. |
| TTL/retention and cleanup | Background cleanup deletes rows older than `window_sec + margin`; must not delete rows still in active window. |
| Reset semantics | `DELETE FROM counter_events WHERE scope=? AND client_key=?` (equivalent to `FAILED_LOGIN_RESET_SCRIPT` DEL). |
| Row-lock contention | Same-client requests contend on the scope/client_key lock; cross-client requests do not. |
| Index requirements | Composite index on `(counter_scope, client_key, event_ts)` for the delete/count/query. |
| Transaction isolation | `REPEATABLE READ` or `SERIALIZABLE` to prevent phantom inserts between count and insert; or row lock on a singleton scope row. |
| Failure behavior under contention/timeout | Transaction failure → 503 fail-closed for protected actions; no partial counter state because single transaction. |

**Equivalence verdict:** Per-event records **can** prove exact equivalence to `RATE_LIMIT_SCRIPT` sliding-window semantics (same window boundary, same oldest-event Retry-After, same per-event granularity). For `FAILED_LOGIN_SCRIPT` rolling-window semantics, per-event records are also equivalent but more granular than necessary.

**Status:** `UNVERIFIED` — acceptable only if prototype proves equivalence under concurrency and boundary conditions. **Not approved.**

### Candidate 2 — Aggregate bucket row (window_start + failures count)

**Representation:** One row per `(counter_scope, client_key)` storing `window_start` and `failures` count, updated atomically.

| Evaluation criterion | Assessment |
|---|---|
| Exact expiration boundary | Can match `FAILED_LOGIN_SCRIPT` rolling-window boundary exactly (reset when `now - window_start >= window_sec`). |
| Timestamp precision | Seconds precision sufficient (matches current script which converts ns→sec). |
| Concurrent insert/check | `SELECT ... FOR UPDATE` on the row, read window_start/failures, reset or increment, `UPDATE`, commit. |
| Atomic check-and-increment | Single transaction with row lock; atomic. |
| Oldest-event calculation | Not applicable to aggregate; `Retry-After` approximated as `ceil(window_start + window_sec - now)`, which differs from sliding-window oldest-event math. |
| TTL/retention and cleanup | Row-level TTL via `EXPIRE`-equivalent (delete rows where `window_start < now - retention`). |
| Reset semantics | `UPDATE ... SET failures=0` or `DELETE` row; equivalent to `DEL`. |
| Row-lock contention | Same-client requests serialize on the single aggregate row; higher contention than per-event under burst. |
| Index requirements | Index on `(counter_scope, client_key)`. |
| Transaction isolation | `READ COMMITTED` with `SELECT ... FOR UPDATE` suffices for single-row updates. |
| Failure behavior under contention/timeout | Lock wait timeout → 503 fail-closed; transaction rollback leaves no partial state. |

**Equivalence verdict:** Aggregate bucket row **is** exact-equivalent to `FAILED_LOGIN_SCRIPT` rolling-window semantics (same anchor-to-first-failure, same reset-on-expiry, same threshold). It is **not** equivalent to `RATE_LIMIT_SCRIPT` sliding-window semantics because it cannot track per-event timestamps or compute oldest-event Retry-After identically.

**Status:** `UNVERIFIED` — acceptable for failed-login tracking only if prototype proves equivalence. Not acceptable for HTTP rate limiting without per-event records. **Not approved.**

### 5.1 Rejection rule

Any candidate that cannot preserve current behavior under required boundary and concurrency conditions is rejected. Aggregate bucket is rejected for HTTP rate limiting (cannot preserve sliding-window oldest-event semantics). Per-event records are the only candidate that can satisfy both counter types.

### 5.2 Do not choose or approve a schema or migration in this task

No `alembic` revision, `CREATE TABLE`, or schema change is proposed or approved here. Schema/migration approval is a separate implementation-batch precondition.

---

## 6. HIGH-003 — Distributed authority protocol (design, not proven)

A fencing token checked only in the DB does **not** prove that stale Valkey writes are rejected. The protocol below is a design proposal; it remains `UNVERIFIED` until demonstrated.

### 6.1 Protocol overview

A shared coordination record (in the existing relational database, the durable fallback store) designates the active authoritative counter backend per capability. All instances read the same record before writing shared counters.

Coordination record fields:
- `capability` (e.g., `http_rate_limit`, `admin_failed_login`)
- `active_backend` (`valkey` or `fallback_db`)
- `generation` (monotonic integer, incremented on each authority change)
- `fencing_token` (monotonic per generation; opaque token issued to the authority holder)
- `lease_expires_at` (timestamp)
- `last_heartbeat_at`
- `holder_instance_id`

### 6.2 Protocol steps

1. **Authority acquisition:** An instance that needs to write shared counters in fallback mode attempts to insert/update the coordination record with a `WHERE generation = expected_generation AND (lease_expires_at <= now OR holder_instance_id = self)` conditional update (optimistic concurrency). On success it becomes the authority for that generation and receives a new fencing_token. On conflict (another instance holds the lease), it reads the current record and defers.

2. **Authority renewal:** The authority instance re-updates the lease (`lease_expires_at = now + ttl`, `last_heartbeat_at = now`) with `WHERE generation = current_generation AND holder_instance_id = self` before expiry. Failure to renew → lease expires → another instance may acquire.

3. **Authority expiry:** Lease expiry is time-based. An expired lease with no heartbeat permits re-acquisition by any instance (incrementing generation).

4. **Generation increment:** Incremented on every successful authority acquisition (failover, recovery handoff, lease expiry re-acquire). Monotonic across all instances because the coordination row update is atomic.

5. **Fencing-token validation:** Every write path (Valkey primary write or fallback DB write) includes the current generation + fencing_token. The store rejects writes with a stale generation or fencing_token. For Valkey, this means embedding the fencing token in the key name or a Valkey metadata key checked inside the Lua script; for DB fallback, the coordination row's generation is checked inside the same transaction.

6. **Valkey write authorization:** Before a Valkey counter write, the instance validates that `active_backend == valkey` and its generation/fencing_token match the coordination record. If not, the write is rejected or redirected to fallback.

7. **DB fallback write authorization:** Before a fallback DB counter write, the instance validates `active_backend == fallback_db` and generation/fencing_token match, inside the same transaction as the counter update. Stale generation → transaction rolled back, write rejected.

8. **Stale-instance rejection:** An instance whose generation is older than the coordination record's current generation is a stale instance; all its writes are rejected. This prevents old standby workers from writing after a new primary is elected.

9. **In-flight request handling:** A request captured a generation/fencing_token at start. If the authority changes mid-request, the write is rejected at validation time (stale token). The caller retries with the new generation.

10. **Coordination-store outage:** If the DB coordination record is unavailable, no instance can acquire or validate authority. All shared-counter writes are rejected with 503 (fail-closed). Read-only checks may proceed using the last-known generation if explicitly approved, but writes must not proceed without authority validation.

11. **Valkey recovery:** After Valkey recovers, authority does **not** automatically switch back. A recovery handoff is required: an instance initiates generation increment, sets `active_backend = valkey`, and all instances transition. In-flight fallback writes complete under the old generation; new writes use Valkey under the new generation.

12. **Recovery handoff:** The instance performing handoff waits for a quiescent period or drains in-flight fallback requests before flipping `active_backend`. Generation increment fences stale fallback writes.

13. **Rolling deployments:** New instances join with the current generation from the coordination record. Old instances being terminated stop renewing leases; their leases expire and are not renewed. No dual-write during rollout.

14. **Process restart:** A restarted instance re-reads the coordination record on startup. It does not assume prior authority. It acquires authority if needed under a new generation.

### 6.3 Where current generation is validated (per write path)

| Write path | Validation point | Rejected if |
|---|---|---|
| Valkey counter write (primary) | Lua script reads a Valkey metadata key `devnexus:counter:authority:{capability}` storing `{generation, fencing_token}`; script compares to caller-supplied values | `generation` or `fencing_token` stale → script returns reject, no counter mutation |
| DB fallback counter write | Same SQL transaction reads coordination row and counter row; checks `generation` and `fencing_token` match | Stale → `ROLLBACK`, write rejected, 503 to caller |

### 6.4 Comparison of two genuinely distinct coordination designs

| Design | Coordination store | Authority mechanism | Split-brain defense | Coordination outage behavior | Status |
|---|---|---|---|---|---|
| A — Shared DB lease with fencing tokens | Existing relational DB (coordination row) | Conditional `UPDATE ... WHERE generation = ?` + monotonic fencing token | Strong: single active backend per generation; stale generations rejected | Writes rejected 503; coordination DB is the fallback store itself so outage means both stores unavailable | UNVERIFIED design candidate |
| B — DB-authoritative failover with generation row + row-level ownership | Existing relational DB (coordination row + counter rows) | Generation row is the switch point; counter writes locked to generation | Strong if DB is durable; stale writes rejected by generation mismatch | Same as A; coordination outage = total counter-store outage | UNVERIFIED preferred-if-DB-fallback-approved |

**Distinctness:** Design A emphasizes lease acquisition/renewal/expiry with fencing tokens; Design B emphasizes generation-row switch point with row-level ownership. They are genuinely distinct (lease-centric vs generation-switch-centric), not two names for the same DB lease design.

### 6.5 Dual-write prohibition

Dual-write (writing to both Valkey and DB fallback simultaneously) is **not** recommended and is not part of this plan. Risk of double-counting, stale counters, and split-brain. No reconciliation logic exists. Explicitly rejected as default.

### 6.6 Split-brain limitation

If a safe protocol cannot be demonstrated with currently available primitives, the architecture is `UNVERIFIED` and split-brain prevention is **not** claimed. No implementation batch may proceed without an approved coordination design.

---

## 7. HIGH-004 — Shared counter operation contract

The shared counter abstraction defines exactly four operations. No operation is combined in a way that changes current authentication behavior.

### 7.1 `check_allowed(key, window_seconds, max_attempts, now)`

| Field | Specification |
|---|---|
| Inputs | `key` (counter scope + client identity), `window_seconds`, `max_attempts`, `now` (monotonic/nanosecond timestamp) |
| Outputs | `(allowed: bool, failures: int, retry_after_seconds: int)` |
| Atomicity guarantee | Atomic check; does **not** mutate state (read-only probe). Must be consistent with the store's current generation/fencing token. |
| Error behavior | Store unavailable → 503 fail-closed (protected actions). Coordination stale → retry with new generation. |
| Authority/generation requirement | Must validate current generation/fencing token before reading. |
| Mutates state | No. |
| Caller sequence | Called before permitting an action (e.g., before allowing a login attempt or HTTP request). |
| Concurrency behavior | Read under the store's atomic operation (Lua script or DB transaction); concurrent callers observe a consistent count. |

### 7.2 `check_and_increment(key, window_seconds, max_attempts, now)`

| Field | Specification |
|---|---|
| Inputs | `key`, `window_seconds`, `max_attempts`, `now` |
| Outputs | `(allowed: bool, failures: int, retry_after_seconds: int)` |
| Atomicity guarantee | Atomic check-and-increment (single Lua script or single DB transaction). |
| Error behavior | Store unavailable → 503 fail-closed. Coordination stale → retry. |
| Authority/generation requirement | Must validate current generation/fencing token before mutating. |
| Mutates state | Yes (increments failure count, may refresh TTL/window). |
| Caller sequence | Used where a single atomic check+increment is required (e.g., HTTP rate-limit middleware). |
| Concurrency behavior | Serialized by the store; callers observe monotonically increasing failures within the window. |

### 7.3 `record_failure(key, window_seconds, max_attempts, now)`

| Field | Specification |
|---|---|
| Inputs | `key`, `window_seconds`, `max_attempts`, `now` |
| Outputs | `(failures: int, allowed: bool)` |
| Atomicity guarantee | Atomic increment (single Lua script or single DB transaction). |
| Error behavior | Store unavailable → **do not** silently fall back to process-local memory in production (D2/D3). Return 503 or surface to caller. Local fallback only in explicitly isolated non-production mode. |
| Authority/generation requirement | Must validate current generation/fencing token. |
| Mutates state | Yes (increments failure count). |
| Caller sequence | Called after an actual authentication failure (wrong password), separate from `check_allowed`. |
| Concurrency behavior | Serialized by the store; concurrent failures increment atomically. |

### 7.4 `reset_on_success(key)`

| Field | Specification |
|---|---|
| Inputs | `key` |
| Outputs | `None` (or success boolean) |
| Atomicity guarantee | Atomic reset (single `DEL` or `UPDATE ... SET failures=0, window_start=NULL` in one transaction). |
| Error behavior | Store unavailable → log warning, do not raise (matches current `reset_failed_login` silent behavior); caller must not treat failed reset as authentication success. |
| Authority/generation requirement | Must validate current generation/fencing token. |
| Mutates state | Yes (clears failure state). |
| Caller sequence | Called after successful authentication, after `check_allowed`/`check_and_increment` permitted the attempt. |
| Concurrency behavior | Atomic; concurrent reset and increment serialize on the store. |

### 7.5 Concurrent failed logins at the threshold

Confirmed current semantics (D4): `check_and_increment`-equivalent (via `FAILED_LOGIN_SCRIPT`) blocks when `failures >= max_failures` (10). Because `check_login_allowed` already increments and `record_failed_login` increments again on actual failure, approximately 5 failed login attempts are permitted before blocking. The fallback must preserve this exact count behavior, not a "10 attempts then block" simplification.

`get_state_for_debugging(key)`: optional, requires explicit security/authorization policy. Does not expose raw client identities or sensitive counter data by default. Return aggregated, anonymized state only.

---

## 8. MEDIUM-001 — Circular approval dependency removed

### 8.1 Separated milestones

| Milestone | Purpose | Can perform design work? | Blocks implementation batches? |
|---|---|---|---|
| Architecture decision (this document) | Produce the design, contracts, protocols, and proof requirements | Yes — this is the design work | Yes, until approved |
| Architecture approval | Stakeholders sign off on D1-D5 + this architecture | No — decision only | Yes — gates all batches |
| Implementation batch authorization | Each batch (3.7A-1, 3.7B-1, etc.) authorized individually after its preconditions are met | No — execution only | No — batch-specific |

### 8.2 Corrected dependency graph (Sections 12, 12.1, 13, 19, 20)

```
Architecture decision (this plan, plan-only)
        |
        v
Architecture approval (stakeholder sign-off on D1-D5 + contracts + protocols)
        |
        v
Batch 3.7A-0: Architecture contract formalization (no production code)
        |
        v
Batch 3.7A-1: Valkey lifecycle correctness
        |
        v
Batch 3.7B-1: Shared counter abstraction + operation contracts
        |
        v
Batch 3.7B-2: Durable fallback + degradation behavior (requires fallback candidate approval)
        |
        v
Batch 3.7A-2: Differentiated readiness
        |
        v
Batch 3.7A-3: Resilience and observability
        |
        v
Batch 3.7B-3: Authentication regression + security verification
```

No implementation batch begins until architecture approval is recorded. Batch 3.7A-0 formalizes contracts but makes no production code changes. This breaks the circular dependency: the architecture milestone is allowed to perform the design work needed to obtain approval, and no batch is authorized before approval.

---

## 9. MEDIUM-002 — Client identity transition strategy

### 9.1 Current key derivation paths (verified from source)

| Call site | File:line | Key derivation | Trusted-proxy aware? |
|---|---|---|---|
| HTTP rate-limit middleware | `app/security.py:~95` | `extract_client_ip_from_request(request)` | Yes |
| AI Hub admin login | `app/routes/ai_hub.py:~85` | `request.client.host if request.client else "unknown"` | No |
| Love Lab unlock | `app/routes/love_lab.py:~250` | `request.client.host if request.client else "unknown"` | No |
| Auth session refresh | `app/services/ai_hub/security.py:refresh` | `extract_client_ip_from_request(request)` | Yes |
| Anima login/register throttling | `app/routes/anima_accounts.py:limit_auth_attempts` | `request.client.host` (key `action:ip`) | No |
| `get_session_token` | `app/services/ai_hub/security.py` | Cookie/header extraction (not IP) | N/A |

### 9.2 Trusted-proxy configuration

- `app/config/settings.py`: `trusted_proxy_cidrs: str = ""` (empty by default → `extract_client_ip` returns `remote_addr` directly).
- `app/utils/network.py`: `TrustedProxyConfig` parses CIDRs; `extract_client_ip` trusts `X-Real-IP` / first non-trusted `X-Forwarded-For` only when direct connection is from a trusted proxy.
- IPv4/IPv6 normalization: `ip_address()`/`ip_network()` handle both; no explicit normalization beyond stdlib behavior.
- Missing/unknown identity: `request.client.host if request.client else "unknown"` → `"unknown"` when no client.
- Multiple forwarded IP values: handled by `extract_client_ip` (first non-trusted IP; first if all trusted).
- Different proxy chains between environments: `trusted_proxy_cidrs` is environment-specific; empty in development, must be set explicitly in production.

### 9.3 Counter continuity during key normalization

Switching from `request.client.host` to `extract_client_ip_from_request` changes the derived key whenever a trusted proxy is configured and headers differ from the direct remote address. This breaks counter continuity: existing counter state keyed by the old IP becomes inaccessible under the new key, and lockout/rate-limit state is not transferred.

**Transition analysis (REQUIRES APPROVAL):**
- Do not silently switch key derivation. Changing key derivation without a migration strategy resets lockout/rate-limit state for all clients.
- If normalization is approved, a key-mapping or continuity strategy must be defined (e.g., preserve old keys during a transition window, or explicitly reset all counters at cutover with security review).
- No new client-identity policy is approved by this plan. The transition strategy is a design recommendation pending explicit review.

---

## 10. MEDIUM-003 — Readiness contract

D1 (C — differentiated readiness) is preserved. `/api/health` remains liveness-only.

### 10.1 Definitions

| Concept | Definition |
|---|---|
| Dependency health | Whether a specific dependency (DB, Valkey, fallback) is connected and responding. |
| Capability availability | Whether an application capability (admin auth, HTTP rate limiting, session verification) can serve requests safely given dependency health and failure policy. |
| Aggregate readiness | The final readiness decision presented by `/api/ready`, derived from capability availability per D1. |

### 10.2 HTTP contract (proposed, REQUIRES APPROVAL)

- `/api/health`: `GET` → `200 {"status": "ok"}`. Liveness-only. Unchanged.
- `/api/ready`: `GET` → `200 {"status": "ready", "capabilities": {...}}` when all required capabilities available; `503 {"status": "not_ready", "capabilities": {...}}` when any required capability is unavailable.
- Response schema: structured capability matrix, not a single boolean. Fields could include `database`, `migrations`, `valkey`, `durable_fallback`, `shared_counters`, `admin_auth`, `http_rate_limit`, `session_verification`. Exact schema REQUIRES APPROVAL.
- Must not expose internal infrastructure details beyond the agreed contract.

### 10.3 Capability behavior matrix

| Capability | Only admin auth unavailable | Only HTTP rate limiting unavailable | DB unavailable | Valkey unavailable, fallback works | Both counter stores unavailable |
|---|---|---|---|---|---|
| Admin login | 503 (auth capability down) | Can proceed (rate limit not required for auth) | 503 (session store down) | Proceed via fallback | 503 fail-closed |
| Failed-login tracking | N/A | N/A | 503 | Proceed via fallback | Deny login (fail-closed) |
| Session verification | N/A | N/A | 503 | N/A (DB-backed, not Valkey) | N/A |
| Session revocation | N/A | N/A | 503 | N/A | N/A |
| General HTTP rate limiting | N/A | 503 or degraded (per approved policy) | N/A | Proceed via fallback | Fail-closed or explicitly degraded (policy) |
| Public read-only | Continue | Continue | Continue if no DB dependency | Continue | Continue if not counter-protected |
| Public write/mutation | Continue | Continue or degraded | 503 if DB required | Continue | Fail-closed if counter-protected |
| Health/readiness | Report degraded | Report degraded | Not ready | Report degraded | Not ready |

**Do not** turn optional dependency degradation into a global outage. `/api/ready` reports per-capability status; a single degraded capability does not necessarily make the entire instance non-ready unless policy requires it.

**UNVERIFIED:** Actual consumers of `/api/ready` (orchestrator/load balancer/probes) and frontend consumers are not verified. Mark as `UNVERIFIED` until deployment contract review.

---

## 11. MEDIUM-004 — Endpoint-level dual-storage outage policy

Endpoint groups classified by protection requirements (not merely public/private). Policy recommendations are **not** approved decisions; they require explicit approval.

| Endpoint group | Shared counter required? | Can continue if both stores fail? | Expected HTTP behavior | Security/availability trade-off | Readiness impact |
|---|---|---|---|---|---|
| Admin login | Yes (failed-login check) | No | 503 when counter store unavailable | Fail-closed protects against brute force during outage; availability loss | Capability not ready |
| Failed-login tracking | Yes | No | Deny login (429/503) | Prevents unlimited retries during outage | Capability not ready |
| Session verification | No (DB-backed) | Yes (if DB up) | 401/503 as per DB | Availability preserved via DB | Not ready if DB down |
| Session revocation | No (DB-backed) | Yes (if DB up) | 204/503 | Logout impaired if DB down | Not ready for auth traffic |
| General API rate limiting | Yes | Policy-dependent | 429 when limited; 503 or degraded when store unavailable | Fail-closed protects API; fail-open risks abuse | Capability not ready (if enforced) |
| Public read-only endpoints | No | Yes | 200 | No protection needed | Not impacted |
| Public write/mutation endpoints | Policy-dependent | Policy-dependent | 200/429/503 per policy | Counter protects against abuse | Policy-dependent |
| Anima login/register throttling | Yes (local deque currently) | No (local, not shared) | 429 "Thử lại sau vài phút." | Local bypass across instances; separate from D2/D3 unless approved | OBS-007 disposition below |
| Health/readiness endpoints | No | Yes (if process up) | 200/503 | Liveness vs readiness distinction | N/A |

### OBS-007 disposition — Anima throttling

`limit_auth_attempts` in `app/routes/anima_accounts.py` uses a per-process local deque (`AUTH_ATTEMPTS`), 900-second window, keyed by `action:ip`, using `request.client.host`. It is **not** part of the Valkey/shared-counter system and is **not** covered by D2/D3 unless explicitly included by a separate approval. It remains a separate capability requiring separate approval before inclusion in Phase 3.7 shared-counter scope. Do not silently exclude Anima authentication from the security analysis; document it as out of scope for D2/D3 pending separate approval.

**D5 preserved:** Logout contract unchanged; AUTH-001 closed. No logout redesign.

---

## 12. Additional OBS verification (OBS-001 through OBS-007)

### OBS-001 — Redis Sorted Set member uniqueness (RATE_LIMIT_SCRIPT)

**Source:** `app/valkey_client.py:144`, `ZADD key now_sec now_sec-math.random(1000000000)`.

- Multiple requests in the same score second (`now_sec` integer seconds) receive different random suffixes, so they are stored as distinct sorted-set members. No overwrite from member collision except in the rare case of identical random suffix (1 in 1e9 per pair).
- **Disposition:** `CONFIRMED` as low-risk uniqueness; member collisions are statistically improbable but not impossible. Exact behavior under high concurrency in the same second is `UNVERIFIED` without live Valkey testing.

### OBS-002 — Retry-After

**Source:** `app/valkey_client.py:144` `retry_after_sec = math.ceil(oldest[2] + window_sec - now_sec)` where `oldest[2]` is the oldest entry's score.

- Exact calculation: ceiling of `(oldest_score + window_sec - now_sec)`.
- Rounding: `math.ceil` rounds up to the next integer second.
- Oldest-event behavior: `ZRANGE key 0 0 WITHSCORES` after `ZREMRANGEBYSCORE`, so oldest entry in the current window determines Retry-After.
- Boundary: if the oldest entry is at the window edge, Retry-After ≈ 0–1 seconds; if just entered, ≈ `window_sec`.
- **Disposition:** `CONFIRMED` from source. Boundary conditions not tested with live Valkey → `UNVERIFIED` for real traffic.

### OBS-003 — DB cleanup

- Retention: fallback counter rows must be retained for `window_sec + margin` then cleaned.
- Cleanup concurrency: background cleanup must not delete rows still within the active window; cleanup and counter transactions must not deadlock.
- Protection against deleting active state: cleanup predicate `event_ts <= now - window_sec` (or `window_start <= now - retention`) preserves active-window rows.
- **Disposition:** `REQUIRES APPROVAL` for retention window, cleanup schedule, and locking strategy. Not implemented.

### OBS-004 — DB contention

- Same-client concurrency: requests for the same `key` serialize on the row lock / Lua atomicity; lock scope is per-`key`.
- Cross-client concurrency: no contention across different `key` values (different rows).
- Transaction duration: should be bounded (delete expired + count + insert, or row-lock + update). Long transactions increase pool pressure.
- Pool pressure: SQLAlchemy pool (size 5, overflow 10) shared with all DB traffic; counter transactions add load. Pool exhaustion → connection wait → potential 503.
- **Disposition:** `REQUIRES APPROVAL` for lock scope, transaction duration limits, and pool sizing. Not implemented.

### OBS-005 — Coordination outage

- If the coordination mechanism (DB coordination row) is unavailable independently of Valkey and fallback: no instance can acquire or validate authority/generation. All shared-counter writes rejected 503 (fail-closed).
- Read-only behavior under coordination outage: not defined; `UNVERIFIED` whether last-known generation reads are permitted.
- **Disposition:** `REQUIRES APPROVAL` for coordination-outage policy. Not implemented.

### OBS-006 — Debug state

- `get_state_for_debugging(key)`: optional; requires explicit security/authorization policy.
- Must not expose raw client identities or sensitive counter data; aggregated/anonymized state only.
- **Disposition:** `REQUIRES APPROVAL` for access restrictions and privacy requirements. Not implemented.

### OBS-007 — Anima throttling

- Disposition per MEDIUM-004 table: separate local-deque capability, not part of D2/D3 shared counters unless separately approved. `REQUIRES APPROVAL` for inclusion.

---

## 13. Proposed implementation architecture (design, not implemented)

### 13.1 Shared counter abstraction

Operations: `check_allowed`, `check_and_increment`, `record_failure`, `reset_on_success`, plus optional `get_state_for_debugging` (see HIGH-004). The abstraction hides Valkey vs. fallback store selection and exposes the active authority generation/fencing token.

**Status:** `REQUIRES APPROVAL` for interface and semantics. Not implemented.

### 13.2 Distributed authority / state machine

States (backed by shared coordination record, not local process state):
- `PRIMARY_HEALTHY`, `PRIMARY_DEGRADED`, `PRIMARY_UNAVAILABLE`, `FALLBACK_ACTIVE`, `RECOVERING`, `PRIMARY_RESTORED`.

The state machine reads a shared authority record (active backend, generation, fencing token, lease expiry, holder instance). A local-only state machine is not acceptable for distributed coordination (split-brain risk).

**Status:** `UNVERIFIED` — protocol design in HIGH-003 is a proposal, not proven.

### 13.3 Shared durable fallback candidate

- Existing relational database row/table keyed by `(counter_scope, client_key, ...)`.
- Per-event records for rate-limit sliding-window equivalence; aggregate row acceptable for failed-login rolling-window equivalence.
- Transactional `SELECT ... FOR UPDATE` / single-row UPSERT for atomicity.
- Time-bounded expiry consistent with existing TTLs.
- One migration/schema change only if DB fallback is approved.

**Status:** `UNVERIFIED` — equivalence not proven (HIGH-002). No schema/migration approved here.

---

## 14. Batch dependency graph (no circular gates)

1. **Architecture decision** — this document (plan-only).
2. **Architecture approval** — stakeholder sign-off on D1-D5 + contracts + protocols. Gates all batches.
3. **Batch 3.7A-0 — Architecture contract formalization** (no production code). Formalizes shared counter interface, authority model, equivalence proof plan, outage policy. Precondition: architecture approval.
4. **Batch 3.7A-1 — Valkey lifecycle correctness.** `app/valkey_client.py`, `app/main.py`, `app/config/settings.py`, `tests/test_valkey.py`. Precondition: 3.7A-0.
5. **Batch 3.7B-1 — Shared counter abstraction + correctness.** `app/security.py`, `app/services/ai_hub/security.py`, `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `app/utils/network.py`. Precondition: 3.7A-1.
6. **Batch 3.7B-2 — Durable fallback + degradation behavior.** `app/services/ai_hub/security.py`, `app/security.py`, `app/valkey_client.py`, DB/Alembic only if fallback approved. Precondition: 3.7B-1 + fallback candidate approval + coordination design approval.
7. **Batch 3.7A-2 — Differentiated readiness.** `app/main.py`. Precondition: 3.7B-1.
8. **Batch 3.7A-3 — Resilience and observability.** `app/observability.py`, `app/main.py`, `app/valkey_client.py`, `app/security.py`, `app/services/ai_hub/security.py`. Precondition: 3.7A-2.
9. **Batch 3.7B-3 — Authentication regression + security verification.** `tests/test_ai_hub_admin_auth.py`, `tests/test_valkey.py`, `tests/test_anima_accounts.py`, new security integration tests. Precondition: all prior batches + security review.

**No implementation batch is marked approved.** All batches require separate authorization after preconditions are met.

### 14.1 Approval gates before batch implementation (non-circular)

- Shared counter interface and exact semantics (HIGH-004).
- Atomicity guarantees for Valkey and fallback paths (HIGH-002/HIGH-004).
- Storage authority coordination and generation/fencing mechanism (HIGH-003).
- Failover and recovery protocol (HIGH-003).
- Counter semantic equivalence proof (HIGH-002).
- Dual-storage outage policy (MEDIUM-004).
- Client-key normalization policy (MEDIUM-002).
- Readiness HTTP contract (MEDIUM-003).
- Architecture approval (MEDIUM-001 milestone 2).

These gates are sequential: architecture approval → batch authorization → implementation. No batch implements before its gate is recorded.

---

## 15. File-level change inventory (planned, not executed)

### Core files potentially impacted
- `app/valkey_client.py`
- `app/security.py`
- `app/services/ai_hub/security.py`
- `app/routes/ai_hub.py`
- `app/routes/love_lab.py`
- `app/routes/anima_accounts.py`
- `app/utils/network.py`
- `app/main.py`
- `app/config/settings.py`
- `tests/test_valkey.py`
- `tests/test_ai_hub_admin_auth.py`
- `tests/test_anima_accounts.py`

### Database/infrastructure files only if a durable fallback requires schema support
- `alembic/versions/`
- `app/database/`
- `docker-compose.yml`
- `.env.example`
- Deployment manifests, only if explicitly approved

### Out-of-scope files
- Any Battle Pets, Realtime/WebSocket, Faction Survival, World Boss scheduler, AI Hub gateway orchestration, or unrelated files remain protected and must not be changed for this phase.

---

## 16. Test and verification matrix

| Test area | Required objective | Status |
|---|---|---|
| Valkey lifecycle startup | Test successful startup, failure, recovery | UNVERIFIED |
| Valkey timeout handling | Confirm command timeout behavior and explicit failure transitions | UNVERIFIED |
| Multi-instance shared counter check | Verify identical counters across workers | UNVERIFIED |
| Fallback state machine | Ensure single-authoritative-store semantics | UNVERIFIED |
| Failed-login check semantics | Verify rolling-window anchored-to-first-failure, double-increment, threshold block at 10 | PARTIALLY_CONFIRMED by source; not asserted by tests |
| Rate-limit degradation | Verify fail-open vs explicit fail-closed policy | PARTIALLY_CONFIRMED by source/tests |
| Trusted proxy consistency | Ensure `extract_client_ip_from_request()` and route keying match | VERIFIED as design gap; not implemented |
| Logout regression guard | Confirm logout semantics remain unchanged | CONFIRMED as out of scope (D5) |
| Production readiness matrix | Verify ready state differs by capability | UNVERIFIED |
| DB fallback equivalence | Prototype proving exact sliding-window / rolling-window equivalence | UNVERIFIED |
| Distributed fencing | Prove stale-write rejection across Valkey and DB fallback | UNVERIFIED |

**Important:** The implementation must not run broad destructive or long-lived integration tests without explicit environment approval. No tests are executed as part of this plan-only task.

---

## 17. Security and operational risk register

### Security risks
- Fail-open middleware rate limiting during configured Valkey failure may allow abuse under dependency outage (current behavior).
- Process-local fallback counters are not shared across instances and cannot safely enforce global auth protections.
- Inconsistent client-key derivation across middleware and auth logic can allow threshold bypass or more aggressive locking depending on proxy path.
- Local in-memory failed-login counters can reset on restart and are not suitable as a production fallback.
- `check_login_allowed` double-increments (check + record) — must be preserved exactly (D4), not "corrected" to 10-attempt semantics.

### Operational risks
- Recovery ordering is not defined in the current code; could create long inconsistency windows.
- Connection pool exhaustion and timeouts may make a healthy Valkey service appear degraded.
- Without structured observability, the team may not know whether the app is in primary or fallback mode.

### Risk classifications
- CONFIRMED FACT: the code currently has mixed fail-open/fail-closed semantics (middleware fail-open; `check_login_allowed` fail-closed; `record_failed_login` local fallback).
- POTENTIAL RISK: multi-instance shared counters are not verified against real outage/recovery behavior.
- UNVERIFIED: any real database fallback or multi-worker validation remains to be executed.
- REQUIRES APPROVAL: exact policy for fallback and dual-storage outage behavior; client-key normalization; coordination design.

---

## 18. Database, infrastructure, and deployment impact

### Database impact
- A durable shared fallback may require a dedicated counter table or equivalent schema management if the DB fallback is approved.
- Any schema change must be reviewed for migration safety and downgrade behavior (Alembic).
- The system must not silently rely on local memory or a private process cache in production.

### Infrastructure impact
- No new infrastructure dependency is assumed or approved in this plan.
- The plan evaluates an existing relational DB before selecting a durable fallback technology.
- Deployment changes, if any, are out of scope until the architecture is approved.

### Deployment coordination
- Because this is a production-sensitive auth/rate-limit change, deployment likely requires staging verification and explicit sign-off.

---

## 19. Rollback and recovery strategy

Rollback designed around a reversible state-machine implementation, not a one-line revert.

Required rollback principles:
- Do not silently revert to local in-memory fallback in production.
- Retain explicit state transition logs during rollback or re-enable flows.
- If a fallback implementation is active, ensure rolling back does not lose or double-count already-protected auth or rate-limit counters.
- Do not modify the logout contract or user-session semantics (D5, AUTH-001 closed).

---

## 20. Open questions and approval register

| Question | Available options | Security impact | Operational impact | Evidence required | Recommended option (if supported) | Approval owner | Status |
|---|---|---|---|---|---|---|---|
| Which durable fallback is acceptable for production auth/rate-limit counters? | Existing relational DB; another approved shared store; no fallback until prototype | High | Medium-high | Proof of atomicity, durability, concurrency semantics | Existing relational DB preferred only if semantics proven equivalent | Product + security + platform | REQUIRES_APPROVAL |
| Who owns the authoritative counter store during failover? | Shared DB lease + fencing; DB-authoritative generation row; dual-write (not recommended) | High | Medium | Coordination design with fencing and stale-instance handling | Shared generation/fencing model with single authoritative store | Security + platform | REQUIRES_APPROVAL |
| What is the dual-storage outage policy? | Fail closed for auth; fail closed for protected rate limiting; hybrid for public endpoints | High | Medium | Endpoint-by-endpoint decision matrix | Fail closed for admin auth and protected rate-limit paths | Product + security | REQUIRES_APPROVAL |
| What is the readiness contract? | Single aggregate flag; capability matrix; hybrid | Medium | Low-medium | Compatibility review and consumer confirmation | Capability matrix with liveness + capability states | Platform + product | REQUIRES_APPROVAL |
| How is client identity normalized? | Trusted-proxy helper everywhere; route-local semantics; hybrid | High | Medium | Proof of consistent key derivation across workers/proxies | Shared helper for all auth/rate-limit call sites | Security + engineering | REQUIRES_APPROVAL |
| Is the DB fallback semantically equivalent to current Valkey scripts? | Equivalent sliding window; not equivalent; prototype required | High | Medium | Prototype or isolated test proving exact semantics | Equivalent sliding window with reset-on-success | Security + engineering | REQUIRES_APPROVAL |
| Should Anima throttling join D2/D3 shared-counter scope? | Include; keep separate; hybrid | Medium | Low | Continuity analysis for `AUTH_ATTEMPTS` key migration | Keep separate pending separate approval | Security + engineering | REQUIRES_APPROVAL |

These items must be resolved before Batch 3.7A-0 or any implementation batch begins.

---

## 21. Final recommendation

The recommended Phase 3.7 architecture is:
1. Keep Valkey as the primary shared counter backend when healthy.
2. Add a durable shared fallback using the existing relational database if approved; do not rely on local in-memory counters in production.
3. Introduce a strict shared counter abstraction with the four operations defined in HIGH-004.
4. Enforce explicit state transitions for Valkey outage, fallback activation, and recovery via a shared coordination record (HIGH-003).
5. Keep readiness differentiated by capability (D1); do not collapse dependencies into a single boolean.
6. Preserve the existing logout contract and session semantics; keep AUTH-001 closed (D5).
7. Preserve exact failed-login semantics including the check+record double-increment and threshold block at `failures >= 10` (D4, HIGH-001).
8. Perform batch implementation only after the approval gates above are resolved and each batch is authorized separately (MEDIUM-001).

This recommendation is consistent with decisions D1-D5 and with the source-of-truth findings in `app/security.py`, `app/services/ai_hub/security.py`, `app/valkey_client.py`, `app/main.py`, `app/utils/network.py`, `app/database/session.py`, `app/config/settings.py`, and the audit documents in `docs/dead-code-audit/`.

No implementation has been performed as part of this document. The planning task is complete when the document is reviewed and the required approvals are granted for the next implementation batch.
