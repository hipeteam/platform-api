# PHASE 3.7A – VALKEY READINESS & LIFECYCLE AUDIT

**Date:** 2026-11-12 (UTC)  
**Mode:** Read-only forensic audit + remediation planning. **No implementation, no policy/config/test/code changes, no infra/Valkey data mutation.**  
**Scope:** Backend primary (`C:\laragon\www\platform-api`). Frontend (`C:\laragon\www\platform-web`) inspected for material impact: **none identified** (no Valkey/auth-degradation logic in frontend; backend-only investigation sufficient).

---

## 1. Executive summary

- **Architecture (confirmed):** single-process global Valkey async client + connection pool (`redis.asyncio` / `redis>=5.0.0`) owned by app lifespan (`init_valkey` at startup, `close_valkey` at shutdown). No per-request clients, no reconnect/backoff/circuit-breaker logic beyond driver/pool settings.
- **API compatibility (current):** async usage is structurally compatible with inspected implementation (`await ping/eval/aclose/disconnect`, `await valkey_health_check()` in `/api/ready`). **Historical VAL-001 coroutine-subscriptable readiness failure is NOT_REPRODUCED in current code**; retained as historical evidence only.
- **Readiness semantics (confirmed):** `/api/health` is liveness-only. `/api/ready` checks DB (required), migrations in production (required when DB reachable), and Valkey status. **In production, any Valkey status != `ok` makes instance not ready (503)** even if Valkey is unconfigured or unavailable; in non-production, non-ok Valkey does not by itself force not-ready. Readiness currently treats Valkey as a critical production dependency but does not distinguish feature-level degradation (rate limiting vs failed-login tracking vs optional use).
- **Lifecycle/failure behavior (partially confirmed/potential risks):** startup is fail-open on Valkey init failure (app continues with `client=None`). Runtime command failures are handled per consumer (rate limit fail-open; failed-login check fail-closed 503 when Valkey configured but client/eval fails; failed-login record/reset may fall back to local memory). Recovery after outage/restart, pool exhaustion, auth failure, and multi-worker behavior are **NOT_VERIFIED** without controlled real-Valkey failure injection.
- **Confirmed defects:** none newly confirmed as current runtime defects in this audit. **Potential risks / design gaps:** VAL-002A production-readiness coupling to unconfigured/unavailable Valkey, VAL-002B init-fail-open vs strict production dependency expectation, VAL-002C no retry/reconnect/recovery strategy, VAL-002D health check probes only `PING` (not representative of Lua/eval auth paths), VAL-002E missing lifecycle/failure-injection/readiness-transition/multi-instance tests.

**Overall Phase 3.7A assessment:** `PARTIALLY_CONFIRMED` (current behavior documented from code/tests; real dependency-state and multi-instance behaviors largely `NOT_VERIFIED`).

---

## 2. Baseline and Git state

### Backend
| Item | Value |
|---|---|
| Root | `C:/laragon/www/platform-api` |
| Branch | `master` |
| HEAD | `9244140b02537765d649bcd919ddbc0592838b7b` |
| Status summary | Extensive pre-existing modified/deleted/untracked files (76 entries) including Valkey/auth/runtime/config/test changes and audit artifacts. Preserved unchanged. |

**Relevant pre-existing/untracked Valkey-auth files (UNRESOLVED provenance):** `M app/main.py`, `M app/config/settings.py`, `M app/security.py`, `M app/services/ai_hub/security.py`, `M docker-compose.yml`, `M requirements.txt`, `M .env.example`, `?? app/valkey_client.py`, `?? app/utils/network.py`, `?? tests/test_valkey.py`.

### Frontend
| Item | Value |
|---|---|
| Root | `C:/laragon/www/platform-web` |
| Branch | `master` |
| HEAD | `53b903242ef934490c34e25dcbee9888823fbdee` |
| Status summary | 56 pre-existing modified/untracked entries (Faction Survival/Anima Arena/docs). Preserved unchanged. No Valkey material dependency identified. |

**Provenance:** `UNRESOLVED` for overlapping concurrent changes; not inferred from timestamps.

---

## 3. Valkey architecture inventory

| Component | File | Responsibility | Valkey dependency | Lifecycle owner |
|---|---|---|---|---|
| Settings | `app/config/settings.py` (`Settings`) | Declares `valkey_url`, connect/socket timeouts, max connections, health-check interval, SSL options, trusted proxy CIDRs | Configuration source | App settings singleton/instance |
| Client lifecycle module | `app/valkey_client.py` | Global client/pool state, config/availability checks, init/close/lifespan, health check, Lua scripts | `redis.asyncio`, `RedisError` | Module globals (`_valkey_client`, `_valkey_pool`), called by app lifespan |
| App lifespan/readiness | `app/main.py` (`create_app`, `lifespan`, `readiness_check`) | Initializes/closes Valkey, aggregates readiness checks, registers middleware/routes | `init_valkey`, `close_valkey`, `valkey_health_check` | FastAPI lifespan/app factory |
| HTTP rate limiting | `app/security.py` (`_rate_limit_valkey`, `_rate_limit_local`, `rate_limit_middleware`) | Distributed sliding-window rate limit via Lua eval when configured; in-memory fallback when unconfigured; fail-open on Valkey client/error when configured | `get_valkey_client`, `is_valkey_configured`, `RATE_LIMIT_SCRIPT` | Middleware per request |
| Failed-login tracking/session verifier | `app/services/ai_hub/security.py` (`AdminSessionVerifier`) | Failed-login check/record/reset using Valkey Lua scripts when configured (check fail-closed on unavailability/error), local fallback in specific paths; session issue/refresh/revoke/reset side effects | `get_valkey_client`, `is_valkey_configured`, failed-login scripts; DB for sessions | Service instance stored on `app.state.auth_session_verifier` / `ai_hub_identity_verifier` |
| Auth routes | `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `app/routes/anima_accounts.py` | AI Hub/Love Lab login call `check_login_allowed`/`record_failed_login` and issue sessions; Anima login/register use separate in-memory `limit_auth_attempts` and issue shared sessions via verifier | Indirect (verifier/rate limit) | Route handlers |
| Client IP extraction | `app/utils/network.py` | Trusted-proxy-aware IP extraction for rate limiting/security helpers | None (used by Valkey consumers) | Utility |
| Deployment | `docker-compose.yml` | Defines `valkey` service, password/auth, persistence, healthcheck; backend `depends_on` healthy valkey and sets `VALKEY_URL` | External Valkey process | Compose/runtime (not app code) |
| Environment template | `.env.example` | Exposes Valkey env var names (`VALKEY_URL`, timeouts, pool, TLS, password) | Configuration contract | Ops/config |
| Tests | `tests/test_valkey.py`, `tests/conftest.py` | Unit/mock tests for health/init/rate-limit/failed-login scripts/behavior; integration tests marked but deselected in safe runs | Mocks/optional real Valkey | Pytest |

**Patterns identified (evidence-based):** shared global client (`get_valkey_client()` returns module-global `_valkey_client`) and shared global connection pool (`_valkey_pool`) initialized at app startup if configured; lazy **not** used for first connect except “not initialized” state after failed init; per-request operations reuse global client. No per-request client creation observed.

```mermaid
flowchart TD
    A[FastAPI lifespan startup] --> B{VALKEY_URL configured?}
    B -- no --> C[init_valkey: skip, client None]
    B -- yes --> D[Create ConnectionPool + Redis client]
    D --> E[await ping]
    E -- success --> F[Global client/pool ready]
    E -- RedisError --> G[Log warning, set client/pool None, continue startup]
    F --> H[App serves requests]
    C --> H
    G --> H
    H --> I[/api/ready: DB + migrations prod + valkey_health_check/]
    H --> J[rate_limit_middleware]
    H --> K[Auth login: check/record/reset failed login]
    H --> L[Session issue/refresh/revoke]
    J --> M{configured?}
    M -- no --> N[Local in-memory rate limit]
    M -- yes --> O[Valkey Lua eval]
    O -- ok --> P[Allow/429]
    O -- no client/error --> Q[Fail-open allow + warning]
    K --> R{configured?}
    R -- no --> S[Local failed-login fallback]
    R -- yes --> T[Valkey Lua eval]
    T -- ok --> U[Allow/429]
    T -- check unavailable/error --> V[Fail-closed 503]
    T -- record/reset unavailable/error --> W[Fallback local in specific paths + warning]
    H --> X[Lifespan shutdown]
    X --> Y[close_valkey: aclose client, disconnect pool]
```

---

## 4. Client and connection lifecycle

| Aspect | Observed behavior | Evidence | Notes |
|---|---|---|---|
| Initialization | `init_valkey()` checks config; builds pool via `redis.ConnectionPool.from_url(settings.valkey_url, max_connections, socket_connect_timeout, socket_timeout, decode_responses=True, health_check_interval, optional SSL kwargs)`; creates `redis.Redis(connection_pool=...)`; verifies with `await _valkey_client.ping()` | `app/valkey_client.py:init_valkey` | TLS kwargs applied only when `valkey_ssl_enabled` truthy. |
| Startup failure handling | On `RedisError` during init, logs warning, sets client/pool `None`, **does not raise** | `app/valkey_client.py:init_valkey` | App can start degraded relative to configured Valkey. |
| Ownership | Single module-global client/pool shared across app | `app/valkey_client.py` globals + getters | No lock/guard shown around init/close; startup/shutdown are lifespan-controlled. |
| Runtime access | `get_valkey_client()` returns global client; consumers check config/availability | `app/valkey_client.py`, `app/security.py`, `app/services/ai_hub/security.py` | If init failed, configured may be true but client unavailable. |
| Shutdown | `close_valkey()` awaits `client.aclose()` and `pool.disconnect()` with `RedisError` handling, clears globals in `finally` | `app/valkey_client.py:close_valkey`; `app/main.py` lifespan cleanup calls it | Shutdown called after room manager/tick cleanup path; errors logged, not masked broadly. |
| Lifespan composition | `valkey_lifespan()` context manager exists but app uses direct `init_valkey()/close_valkey()` in main lifespan | `app/valkey_client.py:valkey_lifespan`, `app/main.py:lifespan` | No duplicate init observed. |
| Reconnect/retry | No explicit reconnect loop, retry, or backoff | Codebase inspection | Recovery depends on client/pool behavior and subsequent operations; `NOT_VERIFIED`. |

---

## 5. API/version compatibility

| Item | Observed evidence | Assessment |
|---|---|---|
| Declared dependency | `redis>=5.0.0` | `requirements.txt` |
| Import/API style | `import redis.asyncio as redis`; uses `ConnectionPool.from_url`, `redis.Redis(connection_pool=...)`, `await client.ping()`, `await client.eval(...)`, `await client.aclose()`, `await pool.disconnect()` | `app/valkey_client.py`, `app/security.py`, `app/services/ai_hub/security.py` | Compatible pattern for modern redis-py asyncio; exact installed runtime version `NOT_VERIFIED` in this read-only audit. |
| Health-check return/await | `valkey_health_check()` is async and awaited by `/api/ready` | `app/main.py:readiness_check` (`valkey_check = await valkey_health_check()`), `app/valkey_client.py` | **Historical coroutine-subscriptable failure NOT_REPRODUCED** in current code. |
| Exception handling | Catches `RedisError` in init/close/health check; consumers catch broad `Exception` in eval paths with fail-open/fail-closed behaviors | `app/valkey_client.py`, `app/security.py`, `app/services/ai_hub/security.py` | Broad catches can mask specific driver exceptions; behavior documented but robustness `POTENTIAL_RISK`. |
| Deprecated APIs | No obvious deprecated sync calls in inspected Valkey paths; `aclose`/`disconnect` used | Inspection | `NOT_VERIFIED` against all supported redis-py versions. |
| Command compatibility | Uses `PING`, `EVAL`, Lua `ZREMRANGEBYSCORE/ZCARD/ZRANGE/ZADD/EXPIRE/HMGET/HMSET/DEL` | `app/valkey_client.py`, consumers | Valkey/Redis compatibility assumed; not executed against real Valkey in this phase (safe boundary). |

**Classification:**
- Current confirmed defect: **none**.
- Historical failure not reproducible: **prior `/api/ready` coroutine-subscriptable issue**.
- Version compatibility risk: **POTENTIAL_RISK** (dependency floor broad, runtime not pinned/verified here).
- Missing test coverage: **confirmed gap** for real Valkey/lifecycle/failure injection.

---

## 6. Lifecycle state matrix

| State | Current observed behavior | Expected behavior | Evidence | Risk | Verification status |
|---|---|---|---|---|---|
| 1. Startup, Valkey available | Init creates pool/client, pings, logs success; readiness can be `ok` if other required checks pass | Healthy dependency initialized and reflected in readiness | `app/valkey_client.py:init_valkey`, `app/main.py:lifespan`/`readiness_check` | Low | `PARTIALLY_CONFIRMED` (code path; real Valkey not exercised) |
| 2. Startup, Valkey unavailable (configured) | Init catches `RedisError`, logs warning, client/pool `None`, app continues; prod readiness returns 503 with `valkey: unavailable` (client not initialized) | Depends on policy (D1/D2): fail startup, degraded, or feature-scoped | `init_valkey`, `valkey_health_check`, `readiness_check` | Service may run but be non-ready in prod / degraded behavior in consumers | `CONFIRMED` (code), runtime `NOT_VERIFIED` |
| 3. Valkey becomes unavailable after startup | Health check ping fails -> `unavailable`; rate-limit eval errors fail-open allow; failed-login check fails-closed 503 on eval/client error when configured; record/reset may fall back local on client/eval error | Should follow approved degradation policy consistently | `valkey_health_check`, `_rate_limit_valkey`, `AdminSessionVerifier._failed_login_valkey/record_failed_login/reset_failed_login` | Security/availability inconsistency, misleading readiness vs runtime behavior | `PARTIALLY_CONFIRMED` (code/tests), runtime transition `NOT_VERIFIED` |
| 4. Connection timeout | Timeouts configured (`valkey_connect_timeout`, `valkey_socket_timeout`) passed to pool; behavior manifests as connection/Redis errors handled as above | Bounded failure, no hangs | `app/config/settings.py`, pool creation | Request latency/error handling depends on driver and call path | `NOT_VERIFIED` |
| 5. Connection refused | Likely `RedisError` at init/ping/eval -> unavailable/fail-open/fail-closed per path | Same as outage handling | Same handlers | Same as #2/#3 | `NOT_VERIFIED` (no real refused socket test run) |
| 6. Authentication failure | Redis auth error would surface as `RedisError` -> init fail-open at startup, ping/eval failures at runtime | Clear unavailable/unauthorized dependency failure, no secret leakage | `init_valkey`, `valkey_health_check` truncates reason | Reason string may include driver text (truncated to 200 chars) in readiness checks payload/logging context; secrets not intentionally logged | `NOT_VERIFIED` |
| 7. Connection pool exhaustion | `max_connections` configured; exhaustion behavior delegated to redis-py pool/client | Bounded waits/timeouts, observable errors | `settings.valkey_max_connections`, pool creation | Possible request blocking/errors under load | `NOT_VERIFIED` |
| 8. Valkey restart while app running | No explicit reconnect orchestration; depends on driver reconnect/pool and future commands | Transparent recovery or bounded transient errors | No retry code; `health_check_interval` configured | Stale connections/recovery inconsistency possible | `NOT_VERIFIED` |
| 9. Temporary network interruption | Commands/ping may fail transiently; handled per path | Bounded transient failure and recovery | Same as above | Flapping readiness/auth behavior | `NOT_VERIFIED` |
| 10. Valkey recovers after outage | If client was never initialized (startup failed), no automatic re-init path observed; if initialized, recovery depends on driver/pool | Automatic recovery preferred | `init_valkey` only in startup lifespan; `get_valkey_client` returns existing global | **Potential prolonged degraded state after startup-time failure** | `PARTIALLY_CONFIRMED` (no re-init code), runtime `NOT_VERIFIED` |
| 11. Shutdown with active connections | `close_valkey` awaits `aclose`/`disconnect`; tick/task shutdown has timeout handling separately | Graceful cleanup, bounded shutdown | `app/valkey_client.py:close_valkey`, `app/main.py:lifespan` | In-flight command behavior `NOT_VERIFIED` | `PARTIALLY_CONFIRMED` |
| 12. Multiple app workers sharing same Valkey | Global in-process client/pool per worker process; shared external Valkey service; local in-memory fallbacks are per-process | Shared distributed counters for Valkey-backed paths | Architecture inspection, compose (single backend service) | Multi-instance consistency/security risks analyzed in 3.7B | `NOT_VERIFIED` in deployment |

---

## 7. Readiness/liveness analysis

| Probe/area | Observed behavior | Evidence | Classification |
|---|---|---|---|
| `/api/health` | Returns `{"status":"ok","service":...}` only; no dependency checks | `app/main.py:health_check` | **Liveness** (confirmed) |
| `/api/ready` DB check | Executes `SELECT 1`; failure => `database: unavailable`, not ready (503) | `app/main.py:readiness_check` | Required dependency (confirmed) |
| `/api/ready` migrations (prod) | If prod and DB reachable, checks `alembic_version.version_num == settings.alembic_expected_head`; mismatch => `migrations: behind`, not ready; exception => `migrations: unavailable`, not ready | `app/main.py:readiness_check`, `settings.alembic_expected_head` | Required in production (confirmed) |
| `/api/ready` Valkey | Always computes `valkey_health_check()` and stores status (`ok/unconfigured/unavailable`); **in production, non-ok => overall not ready**; in non-prod, non-ok does not force not-ready by itself | `app/main.py:readiness_check`, `app/valkey_client.py:valkey_health_check` | Dependency health influences readiness; policy coupling `POTENTIAL_RISK`/design question |
| `/api/ready` timeouts | No explicit readiness timeout around DB/Valkey checks; relies on driver/socket/connect timeouts and DB behavior | Inspection | Boundedness `NOT_VERIFIED` |
| Optional dependencies | Comment states Google Drive/email optional and not reported as failures | `app/main.py:readiness_check` | Confirmed by comment/code absence |
| Feature availability vs dependency health | Valkey used for distributed rate limiting and failed-login tracking (configured paths), but consumers have mixed fallback/fail-open/fail-closed behavior | `app/security.py`, `app/services/ai_hub/security.py` | **Readiness may not accurately represent feature-level safety/availability** (`POTENTIAL_RISK`) |

**D1-relevant observations:** in production, unconfigured Valkey (`status=unconfigured`) currently makes readiness fail (503), even though failed-login code has local fallback when unconfigured and middleware uses local fallback when unconfigured. This can be interpreted as intentional strict dependency enforcement or as over-coupling; **no policy selected here**.

---

## 8. Timeout/retry/recovery analysis

| Area | Observed | Evidence | Risk |
|---|---|---|---|
| Connect timeout | `valkey_connect_timeout` default 2.0s (0.1–30.0) | `settings`, pool kwargs | Bounded connect attempts expected; `NOT_VERIFIED` under real network faults |
| Socket/command timeout | `valkey_socket_timeout` default 2.0s | `settings`, pool kwargs | Bounds individual operations in principle; Lua/eval duration still workload-dependent |
| Pool size/limits | `valkey_max_connections` default 50 (1–200) | `settings`, pool kwargs | Exhaustion/queuing risk under load `NOT_VERIFIED` |
| Health-check interval | `valkey_health_check_interval` default 30s passed to redis connection pool | `settings`, pool kwargs | Driver-level behavior; not same as app readiness cadence |
| Retry/backoff/circuit breaker | None in application code | Codebase inspection | Transient failures may immediately degrade/fail-open/fail-closed per path |
| Startup retry | None; single init attempt, fail-open continue on error | `init_valkey` | Can remain without client until restart if init failed at startup (`POTENTIAL_RISK`) |
| Shutdown cleanup | Bounded best-effort close/disconnect with exception logging | `close_valkey`, lifespan | Resource leak risk low but `NOT_VERIFIED` |
| Retry storms | No app retries; driver behavior unknown | Inspection | `NOT_VERIFIED` |

---

## 9. Existing test coverage

| Test area | File(s) | Type | Coverage observed | Gaps |
|---|---|---|---|---|
| Valkey client init/close/health/config | `tests/test_valkey.py` (`TestValkeyClient`, parts of observability/secret tests) | Unit/mock (`AsyncMock`, patches) | Configured/unconfigured/init success/failure/close/health statuses; reason strings | No real Redis/Valkey process, no pool exhaustion, no TLS/auth handshake, no restart/recovery |
| Rate limiting | `tests/test_valkey.py` (`TestRateLimiting`) and in-memory/local tests | Unit/mock + local function | Valkey allow/deny/fail-open on eval error/no client; local window behavior | No middleware integration with real app state transitions, no trusted proxy/client-key parity tests, no distributed concurrency against real Valkey |
| Failed-login tracking | `tests/test_valkey.py` (`TestFailedLoginTracking`) | Unit/mock + local method | Allow/deny, fail-closed 503 on eval error/client-none when configured, reset call, local allow/deny | No route-level integration across all auth endpoints, no record/reset fallback consistency assertions, no multi-instance tests |
| Lua scripts | `tests/test_valkey.py` (`TestValkeyLuaScripts`) | Static assertions | Script presence/placeholders/ARGV comments | No execution against real Valkey, no atomicity/race tests |
| Real Valkey integration | `tests/test_valkey.py` (`TestRealValkeyIntegration`, `TestMultiWorker*`) | Integration (marked `@pytest.mark.integration`) | Intended shared counters/lockout scripts against real Valkey | **Not run (safety boundary):** target/flush/key-namespace/destructive behavior not validated for current environment; deselected in safe run (`8 deselected`) |
| Readiness transitions/lifecycle under real dependency states | Not found as dedicated Valkey lifecycle suite | — | Limited indirect coverage elsewhere (e.g. performance tests include `/api/ready` contract in other files) | Startup unavailable, recovery, flapping, prod-unconfigured policy cases not comprehensively covered |
| Auth endpoint behavior under Valkey degradation | Partial (`tests/test_ai_hub_admin_auth.py` etc., not exhaustively Valkey-focused) | Integration/unit mix | Happy path/admin auth in test settings | Missing explicit fail-open/fail-closed/fallback matrix per endpoint |

**Safe execution performed:** `python -m pytest -q tests/test_valkey.py -k "not integration"` → **40 passed, 8 deselected, 2 warnings** (exit 0). Integration-marked tests **NOT_RUN_SAFETY_BOUNDARY**.

---

## 10. Confirmed findings

| Field | Content |
|---|---|
| Finding ID | VAL-001 (historical) |
| Severity | INFO |
| Confidence | MEDIUM |
| Verification status | NOT_REPRODUCED |
| Location | `app/main.py:readiness_check` (awaits health check), `app/valkey_client.py:valkey_health_check` |
| Evidence | Readiness uses `valkey_check = await valkey_health_check()` and indexes returned dict; no coroutine-subscriptable pattern observed. Prior Phase 3.5 reported not reproduced. |
| Root cause | Historical/unknown (insufficient historical runtime evidence) |
| Impact | None confirmed currently; regression risk if future refactor removes await/dict contract |
| Reproduction | Not reproduced in current inspection/safe tests |
| Recommended action | Retain regression coverage for async readiness health-check contract |
| Approval required | No |

| Field | Content |
|---|---|
| Finding ID | VAL-002-OBS1 |
| Severity | LOW |
| Confidence | HIGH |
| Verification status | CONFIRMED |
| Location | `app/main.py:readiness_check`, `app/valkey_client.py:valkey_health_check` |
| Evidence | Liveness `/api/health` has no dependency checks. Readiness checks DB, migrations in prod, and Valkey; in production non-ok Valkey (`ok/unconfigured/unavailable`) forces 503. |
| Root cause | Confirmed implementation/policy coupling in current code |
| Impact | Operational: production instance can be marked not ready due to Valkey state (including unconfigured), affecting traffic routing/availability depending on deployment expectations |
| Reproduction | Confirmed by code trace (no live prod env exercised) |
| Recommended action | Planning: align readiness/dependency classification with approved D1 policy; add explicit tests |
| Approval required | Yes (product/ops/security for D1) |

| Field | Content |
|---|---|
| Finding ID | VAL-002-OBS2 |
| Severity | LOW |
| Confidence | HIGH |
| Verification status | CONFIRMED |
| Location | `app/valkey_client.py:init_valkey`, `app/main.py:lifespan` |
| Evidence | Init failure logs warning and leaves client `None` without raising; startup continues. No automatic re-init after startup failure. |
| Root cause | Confirmed resilience/availability choice in code |
| Impact | Configured Valkey may remain unusable for process lifetime after startup outage until restart; combined with consumer fallback behaviors causes mixed degradation |
| Reproduction | Confirmed by code trace |
| Recommended action | Planning: decide startup/recovery policy and bounded reconnect/init strategy per D1/D2 |
| Approval required | Yes (product/ops) |

---

## 11. Potential risks

| Field | Content |
|---|---|
| Finding ID | VAL-002-R1 |
| Severity | MEDIUM |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | `app/valkey_client.py`, `app/main.py` |
| Evidence | No retry/backoff/reconnect; startup init single-attempt; pool recovery depends on driver defaults/behavior; recovery after outage not orchestrated |
| Root cause | Unknown completeness (driver may mitigate partially) |
| Impact | Prolonged degradation, flapping errors, or unavailable distributed protections after transient/network failures |
| Reproduction | Not attempted against real Valkey |
| Recommended action | Add bounded reconnect/recovery design and failure-injection tests (approval-gated) |
| Approval required | Yes (ops/security/product as applicable) |

| Field | Content |
|---|---|
| Finding ID | VAL-002-R2 |
| Severity | MEDIUM |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | `app/valkey_client.py:valkey_health_check`, `app/main.py:readiness_check` |
| Evidence | Health/readiness probes only `PING`; actual auth/rate-limit paths depend on `EVAL` Lua scripts, keyspace ops, permissions, latency, and pool health |
| Root cause | Health signal narrower than dependency usage |
| Impact | Readiness may pass while critical commands fail, or fail/pass inconsistently with feature behavior |
| Reproduction | Not verified |
| Recommended action | Evaluate representative health checks/timeouts and feature-aware dependency reporting (D1) |
| Approval required | Yes (D1) |

| Field | Content |
|---|---|
| Finding ID | VAL-002-R3 |
| Severity | LOW |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | `app/config/settings.py`, `app/valkey_client.py` |
| Evidence | Broad timeout/pool defaults; no explicit per-command readiness timeout; readiness performs sequential checks without explicit budget |
| Root cause | Not fully specified timeout contract |
| Impact | Slow dependency checks may delay readiness responses/probes under fault conditions |
| Reproduction | Not verified |
| Recommended action | Define and test readiness timeout budget and dependency check timeouts |
| Approval required | Yes (ops) |

| Field | Content |
|---|---|
| Finding ID | VAL-002-R4 |
| Severity | INFO |
| Confidence | MEDIUM |
| Verification status | POTENTIAL_RISK |
| Location | `app/valkey_client.py:valkey_health_check` |
| Evidence | Returns `reason: str(exc)[:200]` from Redis errors in readiness payload |
| Root cause | Diagnostic detail exposure trade-off |
| Impact | Possible leakage of internal topology/error detail (not secret values by design, but should be reviewed) |
| Reproduction | Not verified with real auth/network errors |
| Recommended action | Consider bounded/sanitized reason codes for external probes |
| Approval required | Yes (security/ops) |

---

## 12. Missing tests

| Gap | Proposed deterministic test | Setup/trigger | Expected/assertion | Real Valkey? | Multi-instance? |
|---|---|---|---|---|---|
| Startup unavailable (configured) | `test_startup_continues_when_valkey_unavailable_and_readiness_reflects_policy` | Configure `VALKEY_URL`, force init ping failure | App starts; `/api/ready` status per approved policy (prod/non-prod) | No (mock) and Yes (integration) | No |
| Post-startup outage | `test_valkey_outage_after_startup_updates_health_and_consumer_behavior` | Healthy init, then eval/ping failures | `valkey_health_check` unavailable; rate limit/auth follow approved policy | Yes for realism, mock for unit | No |
| Recovery after startup init failure | `test_valkey_recovers_after_startup_init_failure` | Init fails at startup, Valkey later available | Client re-established or explicit documented non-recovery; no stale unavailable state if recovery supported | Yes | No |
| Pool exhaustion | `test_valkey_pool_exhaustion_is_bounded` | Small pool, concurrent slow commands | Bounded timeout/error, no hang/leak | Yes | Optional |
| TLS/auth failure | `test_valkey_tls_or_auth_failure_handling` | Bad cert/password URL in isolated env | Init/readiness/ops fail safely without secret leakage | Yes (isolated) | No |
| Readiness transition | `test_readiness_transitions_on_valkey_flap` | Toggle available/unavailable | Correct status transitions and HTTP codes | Mock + integration | No |
| Shutdown cleanup | `test_close_valkey_releases_resources_on_shutdown` | Active client/pool | `aclose`/`disconnect` awaited, no leaked tasks/exceptions | Mock; integration optional | No |
| Representative health | `test_readiness_health_represents_eval_capability` | PING ok but EVAL denied/failing | Health/readiness signal matches approved dependency contract | Yes | No |

---

## 13. Proposed remediation batches

### Batch 3.7A-1 — Valkey lifecycle correctness
- **Objective:** Ensure deterministic init/ownership/shutdown and compatibility-safe client lifecycle.
- **Confirmed root causes addressed:** VAL-002-OBS2 (startup fail-open/no re-init) partially; historical compatibility concern guarded.
- **Exact files likely to change:** `app/valkey_client.py`, `app/main.py`, `app/config/settings.py` (if new lifecycle settings approved), related tests.
- **Files explicitly excluded:** `app/routes/anima_accounts.py` logout/session semantics, DB schema/migrations, frontend, unrelated domains.
- **Implementation steps:** define init/reinit policy; add bounded startup/connect behavior per approval; ensure async close/idempotency; add structured lifecycle states.
- **Required tests:** init fail/success/recovery, shutdown cleanup, async API regression.
- **Acceptance criteria:** lifecycle deterministic under approved states; no secret leakage; readiness aligned.
- **Rollback considerations:** revert lifecycle changes; preserve current fail-open init if needed.
- **Security impact:** medium (affects availability of protections).
- **Dependencies:** D1, D2 inputs helpful.
- **Required approvals:** ops/product/security as policy-dependent.
- **Estimated complexity:** MEDIUM.

### Batch 3.7A-2 — Readiness semantics
- **Objective:** Align liveness/readiness/dependency-health/feature-availability reporting with approved policy.
- **Confirmed root causes addressed:** VAL-002-OBS1.
- **Files likely to change:** `app/main.py`, possibly `app/valkey_client.py`, `app/config/settings.py`, readiness tests/docs.
- **Files excluded:** auth policy logic, rate-limit algorithms except reporting hooks if approved.
- **Implementation steps:** classify dependencies (mandatory/optional/feature-scoped), set HTTP/status mapping, add bounded probe timeouts and safe reason codes.
- **Required tests:** prod/non-prod readiness matrix, unconfigured/unavailable/recovered Valkey, migration/DB precedence.
- **Acceptance criteria:** readiness accurately reflects approved contract; no false success/failure outside policy.
- **Rollback considerations:** restore prior probe aggregation.
- **Security impact:** low-medium (traffic routing vs degraded protection visibility).
- **Dependencies:** D1 required.
- **Required approvals:** product/ops/security.
- **Estimated complexity:** MEDIUM.

### Batch 3.7A-3 — Valkey resilience and observability
- **Objective:** Improve bounded failure handling, recovery visibility, and representative health signals.
- **Confirmed root causes addressed:** VAL-002-R1/R2/R3/R4 (risk mitigation).
- **Files likely to change:** `app/valkey_client.py`, `app/security.py`, `app/services/ai_hub/security.py` (metrics/log hooks only if approved), observability modules.
- **Files excluded:** business/auth semantics, logout contract.
- **Implementation steps:** bounded reconnect/backoff if approved; readiness/command timeout budgets; sanitized structured events/metrics for availability/fallback/fail-open/fail-closed.
- **Required tests:** timeout/retry bounds, pool exhaustion, recovery, no secret/PII logging.
- **Acceptance criteria:** failures bounded and observable; no retry storms; privacy preserved.
- **Rollback considerations:** disable new reconnect/metrics paths.
- **Security impact:** medium.
- **Dependencies:** 3.7A-1/3.7A-2 and D1/D2.
- **Required approvals:** ops/security.
- **Estimated complexity:** HIGH.

---

## 14. Approval decisions

### D1 — Valkey outage and readiness
| Option | Evidence-based trade-off | Recommendation |
|---|---|---|
| Whole backend unready when Valkey unavailable | Simple, conservative for deployments where Valkey-backed protections are critical; current prod behavior already moves this way but also fails unconfigured state | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Only Valkey-required features affected | Better availability but requires feature-level signaling and request-path enforcement; current readiness not feature-aware | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` |
| Differentiated readiness (critical vs optional dependencies) | Most accurate but higher complexity; needs explicit dependency classification and tests | `REQUIRES_SECURITY_AND_PRODUCT_APPROVAL` (proposed direction, pending evidence of all critical paths) |

### D2 — Authentication during Valkey outage
Deferred to Phase 3.7B comparison (cross-cutting). **No policy selected.**

### D3–D5
See Phase 3.7B decision register (D3, D4) and section 10 of Phase 3.7B (D5 logout kept separate/unchanged).

---

## 15. Limitations

- No real Valkey/Redis instance exercised; integration tests not run (`NOT_RUN_SAFETY_BOUNDARY`).
- No production/staging, multi-worker, network-fault, TLS, or pool-exhaustion runtime verification.
- Installed package versions and driver internals not validated beyond declared constraints and source inspection.
- Extensive concurrent worktree changes with `UNRESOLVED` provenance may affect runtime behavior outside inspected static state.
- No application/config/test/infra modifications performed.

**Explicit statement:** This report is investigation/planning only. No implementation was performed.
