# PHASE 3.7 – ARCHITECTURE DECISION REVIEW

**Date:** 2026-11-12 (UTC)  
**Mode:** Read-only source investigation, architecture analysis, design comparison, risk analysis, documentation. **No implementation, no runtime/config/test/migration/infra changes, no dependency installation, no destructive tests, no Git mutations.**  
**Scope:** Backend primary (`C:\laragon\www\platform-api`), frontend inspected for readiness-consumer evidence only (`C:\laragon\www\platform-web`).  
**Overall status:** `ARCHITECTURE_NOT_READY`

---

## 1. Executive summary

Phase 3.7 addresses Valkey readiness, authentication degradation, distributed counters, and durable fallback under approved constraints D1–D5. This review reconstructs actual counter semantics from source, compares fallback data models and coordination architectures, and defines endpoint-level outage/readiness implications.

**Key conclusions (evidence-based):**

- **Counter semantics are domain-specific and must not be conflated.** HTTP rate limiting uses a Valkey sorted-set sliding window (`RATE_LIMIT_SCRIPT`, 60s/300). Failed-login tracking uses a rolling window anchored to first failure stored as a hash (`FAILED_LOGIN_SCRIPT`, 300s/10). These are different algorithms with different storage and boundary behaviors. (`CONFIRMED`)
- **Failed-login caller sequence produces double increment on credential failure.** `AdminSessionVerifier.check_login_allowed()` always increments (runs `FAILED_LOGIN_SCRIPT`), and route-level `record_failed_login()` increments again on invalid credentials. `issue()` performs `check_login_allowed()` (increment) then `reset_failed_login()` (DEL) before session persistence. Effective threshold behavior is therefore ~5 failed attempts permitted before block (not 10), which is the actual preserved semantics under D4. (`CONFIRMED` from source; `UNVERIFIED` as explicitly asserted by tests)
- **No fallback data model is proven semantically equivalent.** Per-event timestamp records can model the rate-limit sliding window but require careful transaction design; aggregate bucket rows can model the failed-login rolling window but cannot reproduce per-event sliding-window semantics or exact oldest-event Retry-After. **Conclusion: `NO_PROVEN_SEMANTICALLY_EQUIVALENT_FALLBACK`.** (`CONFIRMED` analysis; `UNVERIFIED` by prototype)
- **Distributed fencing/authority is not proven.** Two distinct coordination approaches are compared; neither can be demonstrated safe with currently available primitives without implementation and fault-injection proof. A fencing token checked only in application memory is insufficient. **Conclusion: `FENCING_NOT_PROVEN`.** (`UNVERIFIED`)
- **Outage policy is mixed and endpoint-specific today.** Middleware rate limiting fails open on Valkey eval/client errors when configured; failed-login check fails closed (503); record may fall back to local memory; reset logs warnings. Anima throttling is a separate per-process local mechanism. No unified, approved total-outage policy exists. (`CONFIRMED`)
- **Readiness contract is global/aggregate, not capability-differentiated.** `/api/ready` returns 503 in production when Valkey status != `ok` (including unconfigured). `/api/health` is liveness-only. No frontend consumers of `/api/ready` or `/api/health` were found in `C:\laragon\www\platform-web\src`. (`CONFIRMED` backend; `CONFIRMED` frontend search negative)

This review does not authorize implementation. Critical guarantees (semantic equivalence, split-brain prevention, multi-instance consistency, safe outage policy) remain unproven and require explicit approvals and isolated validation.

---

## 2. Review scope and safety boundaries

### 2.1 Repositories

| Repo | Path | Branch | HEAD | Git status (recorded before investigation) |
|---|---|---|---|---|
| Backend | `C:\laragon\www\platform-api` | `master` | `9244140b02537765d649bcd919ddbc0592838b7b` | 76 entries: 38 modified, 28 deleted, 10 untracked paths including `?? docs/dead-code-audit/`, `?? app/valkey_client.py`, `?? tests/test_valkey.py`, `?? app/utils/` (UNRESOLVED provenance) |
| Frontend | `C:\laragon\www\platform-web` | `master` | `53b903242ef934490c34e25dcbee9888823fbdee` | 56 entries: 28 modified, 28 untracked (UNRESOLVED provenance) |
| Workspace parent | `C:\laragon\www\` | N/A | N/A | Not a Git repository |

### 2.2 Safety boundaries observed

- Read-only investigation only. No source, test, config, migration, Docker, CI, or infra files modified.
- No dependencies installed. No destructive/unsafe tests executed. No Valkey keys flushed/reset/deleted.
- No Git staging, commits, resets, restores, cleans, or stashes.
- Existing modified/untracked files preserved; provenance treated as `UNRESOLVED`.
- No secret values exposed.
- Only this document created: `docs/dead-code-audit/PHASE_3_7_ARCHITECTURE_DECISION_REVIEW.md`.

### 2.3 Inputs reviewed

- `PHASE_3_7_IMPLEMENTATION_PLAN.md` (corrected, in `docs/dead-code-audit/`)
- `PHASE_3_7A_VALKEY_READINESS_LIFECYCLE_AUDIT.md`
- `PHASE_3_7B_AUTH_DEGRADATION_RATE_LIMIT_AUDIT.md`
- `PHASE_3_6_1_FINAL_AUTH001_CLOSURE_AUDIT.md`
- Source: `app/valkey_client.py`, `app/security.py`, `app/services/ai_hub/security.py`, `app/routes/ai_hub.py`, `app/routes/love_lab.py`, `app/routes/anima_accounts.py`, `app/utils/network.py`, `app/main.py`, `app/database/session.py`, `app/config/settings.py`
- Tests: `tests/test_valkey.py`, `tests/test_ai_hub_admin_auth.py`, `tests/test_security_regression.py`, `tests/test_anima_accounts.py`, `tests/test_anima_logout_auth001.py`

---

## 3. Source evidence inventory

| File | Key symbols / lines | Observed behavior | Evidence classification |
|---|---|---|---|
| `app/valkey_client.py` | `get_valkey_client` L26, `is_valkey_configured` L38, `is_valkey_available` L45, `init_valkey` L56, `close_valkey` L105, `valkey_lifespan` L120, `valkey_health_check` L136, `RATE_LIMIT_SCRIPT` L144, `FAILED_LOGIN_SCRIPT` L178, `FAILED_LOGIN_RESET_SCRIPT` L214, `FAILED_LOGIN_GET_SCRIPT` L220 | Global async Redis client/pool; init pings and on `RedisError` logs warning and leaves client None (no raise); health returns unconfigured/unavailable/ok; sliding-window and failed-login Lua scripts defined | CONFIRMED |
| `app/security.py` | `MAX_REQUESTS=300` L17, `WINDOW_SECONDS=60` L18, `request_history` L43, `_rate_limit_valkey` L~48, `_rate_limit_local` L~75, `rate_limit_middleware` L~95 | Middleware skips OPTIONS and `/api/health`; bypasses localhost in non-prod; uses trusted-proxy IP; Valkey path fail-open on client None/eval error; local per-process fallback when unconfigured; 429 with Retry-After on deny | CONFIRMED |
| `app/services/ai_hub/security.py` | `FAILED_LOGIN_WINDOW_SECONDS=300` L25, `FAILED_LOGIN_MAX_ATTEMPTS=10` L27, `_failed_attempts_local` init, `_failed_login_valkey` L~69, `_failed_login_local` L~110, `check_login_allowed` L~136, `record_failed_login` L~170, `reset_failed_login` L~196, `issue` L~219, `verify` L~285, `refresh` L~320, `revoke` L~340 | Check fail-closed 503 when configured but unavailable/error; record falls back to local on client None/eval error; reset logs warning on error; `issue` = check (increment) + reset (DEL) + persist session; `revoke` verifies if request present then marks revoked/commits | CONFIRMED |
| `app/routes/ai_hub.py` | `admin_login` L~85, `logout` L~160, `refresh_session` L~180 | Login uses `client_key = request.client.host`; check → authenticate → record on failure → issue on success; logout awaits revoke | CONFIRMED |
| `app/routes/love_lab.py` | `unlock_love_lab` L~250, `lock_love_lab`, `check_session` | Same client-key/check/record/issue pattern as AI Hub login | CONFIRMED |
| `app/routes/anima_accounts.py` | `AUTH_ATTEMPTS` L43, `limit_auth_attempts` L46, `issue_shared_session` L236, `register_account` L318, `login_account` L352, `refresh_player_session` L375, `logout_session` L395 | Local per-process deque throttling (900s, 5 register/10 login) keyed by `action:ip` using `request.client.host`; no verifier `record_failed_login` on credential failure; `issue_shared_session` calls `verifier.issue` (check+reset); logout async awaits revoke, 204 (AUTH-001 closed) | CONFIRMED |
| `app/utils/network.py` | `TrustedProxyConfig` L~14, `extract_client_ip` L~52, `extract_client_ip_from_request` L~118 | Trusted-proxy-aware IP extraction; returns remote_addr if no trusted CIDRs or untrusted direct connection; trusts X-Real-IP / first non-trusted X-Forwarded-For when from trusted proxy | CONFIRMED |
| `app/main.py` | `lifespan` L~110, `health_check` L~330, `readiness_check` L~335 | Lifespan inits/closes Valkey; `/api/health` liveness-only; `/api/ready` checks DB, migrations (prod), Valkey; in production Valkey != ok → not ready 503 | CONFIRMED |
| `app/database/session.py` | `engine`, `SessionLocal`, `get_db`, `dispose_engine` | Shared SQLAlchemy engine/session factory; SQLite special-cased; PostgreSQL pooling configured | CONFIRMED |
| `app/config/settings.py` | `Settings` fields: `valkey_url`, timeouts, `valkey_max_connections`, `valkey_health_check_interval`, TLS, `trusted_proxy_cidrs`, pool settings, `alembic_expected_head` | Configuration surface for Valkey/DB/readiness/proxy behavior | CONFIRMED |
| `tests/test_valkey.py` | Unit/mock lifecycle, rate-limit fail-open, failed-login check fail-closed, script structure; integration tests marked but deselected in safe runs | Partial coverage; no live Valkey, no multi-instance, no outage/recovery injection in safe run | CONFIRMED (coverage scope); NOT_RUN_SAFETY_BOUNDARY (integration) |
| `tests/test_ai_hub_admin_auth.py` | Login/logout/session flows | Exercises verifier paths; limited Valkey-degradation matrix | CONFIRMED |
| `tests/test_security_regression.py` | Auth/rate-limit regression patterns | Uses in-memory test setup; `request_history` cleared | CONFIRMED |
| `tests/test_anima_accounts.py`, `tests/test_anima_logout_auth001.py` | Anima auth/register/login/logout, AUTH-001 regression | Logout contract preserved; Anima throttling local | CONFIRMED |
| Frontend `src/` | Search for `/api/ready`, `/api/health`, `readiness` | No matches found | CONFIRMED (absence) |

**Note:** `app/valkey_client.py` and `tests/test_valkey.py` are untracked in current working tree (`UNRESOLVED` provenance). They were inspected read-only as-is; this review does not attribute or modify them.

---

## 4. Actual counter semantic contracts

### 4.1 Domain 1 — HTTP middleware distributed rate limiting

**Source:** `app/valkey_client.py:RATE_LIMIT_SCRIPT` (L144), `app/security.py` (L17-18, `_rate_limit_valkey`, `_rate_limit_local`, `rate_limit_middleware`)

| Property | Actual behavior | Evidence |
|---|---|---|
| Algorithm | Sliding window (sorted set per-event). `ZREMRANGEBYSCORE key -inf window_start_sec` removes expired; `ZCARD` counts; if `count >= limit` deny else `ZADD key now_sec "now_sec-random"` and `EXPIRE`. | CONFIRMED |
| Key | `devnexus:ratelimit:{client_ip}` | CONFIRMED |
| Client identity | `extract_client_ip_from_request(request)` (trusted-proxy aware) | CONFIRMED |
| Window | 60 seconds (`WINDOW_SECONDS=60`) | CONFIRMED |
| Threshold | 300 requests (`MAX_REQUESTS=300`); deny when `count >= limit` | CONFIRMED |
| Score | `now_sec = now_ns / 1_000_000_000` (seconds). Sub-second ordering within window not preserved by score. | CONFIRMED |
| Member | `now_sec .. '-' .. math.random(1000000000)` (unique-ish per add) | CONFIRMED |
| Expiry | `EXPIRE key math.ceil(window_sec) + 1` on allow path (after ZADD) | CONFIRMED |
| Retry-After | `math.ceil(oldest_score + window_sec - now_sec)` from `ZRANGE key 0 0 WITHSCORES` when denied | CONFIRMED |
| Boundary | Entries with score <= `window_start_sec` removed; window moves forward continuously | CONFIRMED |
| Concurrent behavior | Single Lua `EVAL` → atomic check/prune/count/add within Valkey | CONFIRMED (intent); NOT_RUN_SAFETY_BOUNDARY (live concurrency) |
| Valkey unavailable/error (configured) | `_rate_limit_valkey` returns `(True, 0)` (fail-open) | CONFIRMED |
| Valkey unconfigured | `_rate_limit_local` per-process in-memory sliding list | CONFIRMED |
| Response contract | 429 `Too Many Requests`, `Retry-After` header | CONFIRMED |

**Intended vs actual vs test-covered:** Intended is a distributed sliding-window limiter. Actual matches script semantics but relies on second-granularity scores and random member suffix. Tests cover script structure and mock behavior; live boundary/Retry-After precision and same-second concurrency are `UNVERIFIED`.

### 4.2 Domain 2 — Admin/shared failed-login protection (AI Hub, Love Lab, Anima shared session issuance)

**Source:** `app/valkey_client.py:FAILED_LOGIN_SCRIPT` (L178), `FAILED_LOGIN_RESET_SCRIPT` (L214), `app/services/ai_hub/security.py` (L25-27, verifier methods), `app/routes/ai_hub.py:admin_login`, `app/routes/love_lab.py:unlock_love_lab`, `app/routes/anima_accounts.py:issue_shared_session`

| Property | Actual behavior | Evidence |
|---|---|---|
| Algorithm | Rolling window anchored to first failure (hash: `window_start`, `failures`). If nil → set window_start=now; if `now_sec - stored_window_start >= window_sec` → reset window_start=now, failures=0; then `failures += 1`; HMSET; EXPIRE. **Not** a sliding window. | CONFIRMED |
| Key | `devnexus:failed_login:{client_key}` | CONFIRMED |
| Client identity (login routes) | AI Hub/Love Lab pass `request.client.host if request.client else "unknown"` (not trusted-proxy aware). `refresh` uses `extract_client_ip_from_request`. Anima `issue_shared_session` passes `request.client.host`. | CONFIRMED |
| Window | 300 seconds (`FAILED_LOGIN_WINDOW_SECONDS=300`) | CONFIRMED |
| Threshold | 10 (`FAILED_LOGIN_MAX_ATTEMPTS=10`); deny when `failures >= max_failures` | CONFIRMED |
| TTL | `EXPIRE key math.ceil(window_sec) + 1` on every script invocation | CONFIRMED |
| Reset | `FAILED_LOGIN_RESET_SCRIPT` = `DEL key` | CONFIRMED |
| Check operation | `check_login_allowed` calls `_failed_login_valkey` (runs script, **increments**) or local; raises 429 if not allowed; raises 503 if configured but Valkey unavailable/eval error | CONFIRMED |
| Record operation | `record_failed_login` runs script (increments) when configured+client available; on client None/eval error falls back to local `_failed_login_local` (increments) silently | CONFIRMED |
| Reset operation | `reset_failed_login` runs DEL when configured+client available; on error logs warning only | CONFIRMED |
| Issue sequence | `issue()` = `await check_login_allowed(client_key)` → `await reset_failed_login(client_key)` → persist `AdminSession` → commit | CONFIRMED |
| Login failure sequence (AI Hub/Love Lab) | `check_login_allowed` (increment #1) → authenticate fails → `record_failed_login` (increment #2) → 401 | CONFIRMED |
| Login success sequence | `check_login_allowed` (increment #1, inside `issue`) → `reset_failed_login` → session persisted | CONFIRMED |
| Effective attempts before block | ~5 failed credential attempts (each = check+record = 2 increments) before 6th check blocks at `failures >= 10`. Actual preserved behavior under D4. | CONFIRMED (source reconstruction); UNVERIFIED (not asserted by tests) |
| Anima credential failure | `limit_auth_attempts` (local deque) gates; no `record_failed_login` on wrong password/unknown user; `issue_shared_session` still calls `verifier.issue` on success (check+reset) | CONFIRMED |

**Intended vs actual vs test-covered:** Intended semantics are not explicitly documented in code comments as "double increment." Actual implementation produces double increment per failed attempt in AI Hub/Love Lab flows. Tests exercise check/record separately but do not assert full login-cycle increment counts. This is a **potential defect / evidence gap**: changing it would alter lockout behavior and likely violate D4 without separate approval.

### 4.3 Domain 3 — Anima local throttle (separate)

**Source:** `app/routes/anima_accounts.py:AUTH_ATTEMPTS` (L43), `limit_auth_attempts` (L46)

| Property | Actual behavior | Evidence |
|---|---|---|
| Algorithm | Per-process in-memory deque; prunes entries older than 900s; deny if `len(history) >= maximum` | CONFIRMED |
| Key | `"{action}:{ip}"` using `request.client.host` | CONFIRMED |
| Windows/thresholds | 900s window; 5 for register, 10 for login | CONFIRMED |
| Bypasses | Skips in test env (`app_env=="test"` or `ip=="testclient"`) | CONFIRMED |
| Shared state | No (process-local) | CONFIRMED |
| Valkey/DB dependency | None | CONFIRMED |

---

## 5. Durable fallback architecture comparison (Decision Review A)

### 5.1 Semantic equivalence analysis by domain

| Domain | Required semantics | Aggregate row feasible? | Per-event records feasible? | Verdict |
|---|---|---|---|---|
| HTTP rate limit (sliding window) | Per-event timestamps/scores, prune by boundary, count in window, oldest-event Retry-After, atomic add-on-allow | **No** — cannot represent per-event scores or compute exact oldest-event Retry-After from a single count; fixed-bucket approximations change boundary behavior | **Potentially yes** — event rows with timestamps can preserve prune/count/oldest semantics if transactionally correct | Per-event only candidate; `UNVERIFIED` without prototype |
| Failed-login (rolling window, anchor-to-first-failure) | `window_start`, `failures`, reset on expiry, increment, threshold check, DEL reset, same double-increment caller semantics | **Potentially yes** — `(scope,key,window_start,failures,expires_at)` row with `SELECT ... FOR UPDATE` can match hash semantics | **Potentially yes** — but more complex than needed; must still preserve anchor-to-first-failure, not become sliding window | Aggregate viable for this domain only; `UNVERIFIED` without prototype |

### 5.2 Comparison matrix

| Criterion | A. Atomic DB event records | B. DB aggregate counters | C. Other durable shared model (e.g., separate DB-backed coordination+counter store) |
|---|---|---|---|
| Semantic equivalence (rate limit) | Plausible if exact boundary/oldest/retry-after preserved; requires proof | **Cannot reproduce per-event sliding-window semantics** | Depends on model; must still prove equivalence |
| Semantic equivalence (failed-login) | Plausible but must preserve anchor-to-first-failure and reset semantics, not per-event sliding | Plausible for hash-style rolling window; must preserve exact increment/reset/expiry | Depends on model |
| Atomicity | Requires single transaction (delete expired + count + insert + read oldest) with correct locking/isolation | Requires `SELECT ... FOR UPDATE` or atomic UPSERT in single transaction | Must be proven per store |
| Multi-instance consistency | Yes if shared DB + correct isolation | Yes if shared DB + correct locking | Yes if shared durable store |
| TTL/expiration | Row retention/cleanup must not delete active-window rows; exact expiry semantics must match | Expiry via window_start/retention; must match EXPIRE behavior | Must match |
| Retry-After | Can compute `MIN(event_ts)` equivalent if stored precisely | Cannot compute exact oldest-event for sliding window | Depends |
| Process restart | Durable | Durable | Durable |
| Failover | Requires authority/fencing (see Section 6) | Requires authority/fencing | Requires authority/fencing |
| Recovery | Requires safe handoff; no automatic state merge proven | Same | Same |
| Contention | High on hot keys (same client) due to per-event inserts/deletes | Lower row churn but row-lock contention on hot keys | Depends |
| Cleanup | Required; must be safe under concurrency | Required; simpler | Required |
| Failure behavior | DB timeout/error → 503 fail-closed (policy-dependent) | Same | Same |
| Operational cost | Higher storage/index/IO growth; cleanup jobs; transaction load | Lower storage; moderate locking | Unknown; depends on infra (not approved) |

### 5.3 Recommendation and proof status

- **Recommended direction (if semantics can be proven):** Per-event timestamp records for HTTP rate-limit sliding window; aggregate row for failed-login rolling window — or a unified per-event model only if it preserves both domains' exact semantics without approximation. `REQUIRES_APPROVAL`
- **Unproven:** Exact transaction isolation/locking recipe, boundary equivalence (seconds vs DB timestamp precision), Retry-After equivalence, concurrent behavior at threshold, cleanup safety, pool pressure, and failover/recovery correctness. `UNVERIFIED`
- **Conclusion:** `NO_PROVEN_SEMANTICALLY_EQUIVALENT_FALLBACK`. D2/D3 cannot be claimed satisfied until a prototype or isolated proof demonstrates equivalence under concurrency, restart, and failover.

### 5.4 Required tests before implementation approval

- Sliding-window boundary equivalence (including `count >= limit`, oldest-event Retry-After, same-second events).
- Failed-login rolling-window equivalence (anchor-to-first-failure, double-increment caller sequence, reset-on-success, threshold block at 10).
- Concurrent multi-instance check/increment/reset atomicity.
- Expiry/cleanup correctness (no deletion of active-window state).
- Process restart durability.
- Failover/recovery authority safety (see Section 6).
- DB contention/timeout behavior → fail-closed.

---

## 6. Distributed authority and fencing analysis (Decision Review B)

### 6.1 Primary question and conclusion

**Question:** Can only the currently authorized storage authority mutate counters during normal operation, failure, failover, recovery, partitions, and coordination outage?

**Conclusion:** **`FENCING_NOT_PROVEN`.** No coordination/fencing mechanism is implemented today. Proposed designs are plausible but unproven with currently available primitives.

### 6.2 Distinct architectures compared

| Aspect | Architecture X — DB-backed authority + fencing epochs (coordination in shared DB) | Architecture Y — Separate shared coordination/lease mechanism (e.g., dedicated lease store/service) |
|---|---|---|
| Authority source | Shared coordination row in relational DB (durable fallback store) | Separate lease/coordination service or distinct coordination keyspace with lease semantics |
| Ownership acquisition | Conditional update/CAS: acquire if generation matches and lease expired or holder matches; increment generation | Lease acquire with TTL and unique holder token; renewal heartbeat |
| Ownership renewal | Periodic conditional update extending lease_expires_at for same holder+generation | Periodic lease renewal; failure to renew → expiry |
| Lease expiration | Time-based expiry; re-acquirable after expiry | Time-based TTL; re-acquirable after expiry |
| Epoch/fencing token generation | Monotonic generation increment on acquisition; fencing token per generation | Monotonic epoch/token issued by coordination mechanism |
| Write validation | Every counter mutation must validate generation/fencing token atomically with mutation (DB: same transaction checks coordination row; Valkey: script must check authority metadata) | Same requirement: mutation rejected unless current epoch/token validated at storage/atomic boundary |
| Stale writer rejection | Requires storage-level or transaction-level enforcement; app-memory check alone insufficient | Requires lease-aware storage validation or atomic compare-and-mutate |
| In-flight requests | Request captures generation; write rejected if generation changed → retry/fail per policy | Same |
| New owner selection | First successful CAS acquirer after expiry/failover | First successful lease acquirer |
| Valkey recovery | Explicit handoff: increment generation, switch active_backend, drain/quiesce, reject stale fallback writes | Same explicit handoff required |
| Authority change atomicity | Single-row conditional update in DB | Atomic lease operation in coordination store |
| Coordination mechanism unavailable | Cannot acquire/validate authority → writes must fail closed (503) | Cannot acquire/validate → writes must fail closed |
| Key limitation | DB is both coordination and fallback store; coordination outage implies fallback unavailable in this model | Introduces new dependency (not currently approved/inventoried); still requires proof that Valkey writes are fenced |

### 6.3 Authority state machine (proposed, UNVERIFIED)

```mermaid
stateDiagram-v2
    [*] --> PRIMARY_HEALTHY
    PRIMARY_HEALTHY --> PRIMARY_DEGRADED: Valkey errors/latency
    PRIMARY_DEGRADED --> PRIMARY_HEALTHY: Valkey stable
    PRIMARY_DEGRADED --> PRIMARY_UNAVAILABLE: Valkey unreachable
    PRIMARY_HEALTHY --> PRIMARY_UNAVAILABLE: Valkey unreachable
    PRIMARY_UNAVAILABLE --> FALLBACK_ACTIVE: Authority acquired (new generation)
    FALLBACK_ACTIVE --> RECOVERING: Valkey reachable + handoff initiated
    RECOVERING --> PRIMARY_RESTORED: Handoff complete, generation advanced
    PRIMARY_RESTORED --> PRIMARY_HEALTHY: Stable
    FALLBACK_ACTIVE --> FALLBACK_ACTIVE: Lease renewed
    PRIMARY_UNAVAILABLE --> PRIMARY_UNAVAILABLE: Coordination unavailable (writes blocked)
```

### 6.4 Failure transition table

| Scenario | Expected safe behavior | Enforcement required | Status |
|---|---|---|---|
| Valkey partition (A cannot reach Valkey, B can) | Only current authority may mutate; if B holds authority, A must not mutate Valkey or fallback without acquisition | Generation/fencing validated on every write path | UNVERIFIED |
| Stale fallback writer (A paused, lease expired, B owns new epoch, A resumes) | A's delayed write rejected as stale generation | Atomic validation at mutation point (DB transaction or fenced Valkey script) | FENCING_NOT_PROVEN |
| Valkey recovery (fallback authoritative, staggered detection) | No automatic switch; explicit handoff with generation increment; in-flight old-generation writes complete or rejected safely | Coordination record + draining/quiescence policy | UNVERIFIED |
| Coordination outage | No writes without authority validation; fail closed | All write paths must gate on coordination availability | UNVERIFIED |
| Network partition | Minority/partitioned instances cannot become authority without lease; split-brain prevented only if fencing enforced | Storage-level fencing, not heartbeat alone | FENCING_NOT_PROVEN |

### 6.5 Mandatory stale-writer scenario walkthroughs

#### Scenario 1 — Valkey partition
- Instance A loses connectivity to Valkey; Instance B still accesses Valkey.
- Both receive auth requests. If A activates fallback without global authority, A writes DB fallback while B writes Valkey → split-brain, counter divergence.
- **Safe outcome requires:** shared authority record declaring active backend+generation; A cannot write fallback until it acquires authority and generation advances; B must stop writing Valkey if authority moves to fallback. **Not proven.**

#### Scenario 2 — Stale fallback writer
- A owns fallback authority (gen N). A pauses/network partitions; lease expires. B acquires gen N+1.
- A resumes and attempts delayed DB write. **Safe outcome requires:** DB mutation transaction validates `generation == N+1` (or rejects N). **Not proven** (no implementation).

#### Scenario 3 — Valkey recovery
- DB fallback authoritative (gen N). Valkey recovers. Instances detect at different times.
- **Safe outcome requires:** no instance switches to Valkey until handoff completes; generation incremented to N+1 for Valkey authority; in-flight fallback writes under N either complete before handoff boundary or are rejected/retried per protocol. **Not proven.**

#### Scenario 4 — Coordination outage
- Valkey unavailable, DB fallback reachable, coordination mechanism unavailable.
- **Safe outcome requires:** if coordination cannot be read/validated, all counter-dependent writes fail closed (503). DB reachability alone does not prove authority safety. **Policy required; mechanism unproven.**

### 6.6 Sequence diagrams (proposed)

```mermaid
sequenceDiagram
    participant I1 as Instance A
    participant I2 as Instance B
    participant C as Coordination (DB)
    participant V as Valkey
    participant F as Fallback DB

    Note over I1,F: Normal (Valkey primary, gen=1)
    I1->>C: read authority (gen=1, valkey)
    I1->>V: EVAL counter script (gen=1)
    V-->>I1: ok

    Note over I1,F: Valkey outage + failover
    I1->>V: EVAL
    V--xI1: timeout/error
    I1->>C: CAS acquire fallback (expect gen=1)
    C-->>I1: granted gen=2, fencing=T2
    I2->>C: read authority
    C-->>I2: gen=2, fallback
    I1->>F: tx validate(gen=2,T2)+mutate
    F-->>I1: committed
    I2->>F: tx validate(gen=2,T2)+mutate
    F-->>I2: committed
```

```mermaid
sequenceDiagram
    participant S as Stale Instance A
    participant B as Instance B
    participant C as Coordination
    participant F as Fallback DB

    Note over S: A held gen=2, paused
    B->>C: acquire after lease expiry (gen=2->3)
    C-->>B: gen=3
    S->>F: delayed tx with gen=2
    F->>C: validate generation
    C-->>F: current gen=3
    F-->>S: reject/rollback (stale)
```

### 6.7 Required concurrency/fault-injection tests

- Concurrent authority acquisition (only one winner per generation).
- Lease expiry and stale-writer rejection.
- Split-brain simulation (partition between instances/Valkey/coordination).
- In-flight request during generation change.
- Recovery handoff with staggered detection.
- Coordination outage fail-closed behavior.
- Valkey-script-level fencing validation (if authority embedded in Valkey metadata).

---

## 7. Total storage and coordination outage policy (Decision Review C)

### 7.1 Endpoint-level outage matrix

| Endpoint/function | Security purpose | Counter dependency | Current behavior (Valkey unavailable/error, configured) | Proposed if fallback unavailable | Proposed if coordination unavailable | DB/session dependency | Availability impact | Security impact | HTTP response (proposed) | Readiness impact | Approval status |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `POST /api/ai-hub/auth/login` (`app.routes.ai_hub.admin_login`) | Brute-force protection for admin credentials | Failed-login (verifier, Valkey or fallback) | Check fail-closed 503 if Valkey client/eval error; record may fallback local on error | Fail closed (no shared counter) | Fail closed (no authority) | DB auth + session issuance | Login unavailable during outage | High if allowed without counter | 503 `Authentication service temporarily unavailable` | `admin_auth` not ready | PROPOSED, REQUIRES_APPROVAL |
| `POST /api/love-lab/unlock` (`app.routes.love_lab.unlock_love_lab`) | Admin unlock brute-force protection | Failed-login (verifier) | Same as AI Hub login | Fail closed | Fail closed | DB auth + session | Unlock unavailable | High | 503 | `admin_auth` not ready | PROPOSED, REQUIRES_APPROVAL |
| `POST /api/auth/login` (Anima, `app.routes.anima_accounts.login_account`) | Credential brute-force throttling (separate local limiter) + session issuance | Local `limit_auth_attempts` (900s, 10); on success `issue_shared_session` → verifier check+reset | Local limiter unaffected by Valkey; `verifier.issue` check is fail-closed 503 if Valkey configured unavailable | Policy-dependent (local limiter exists but not D2/D3 shared) | Fail closed for shared-counter issuance path if required | DB player + session | Login may 503 on issuance check or 429 on local limiter | Medium-high (local-only, per-instance) | 429 local throttle; 503 if shared counter required and unavailable | `anima_auth` / `shared_counters` policy-dependent | PROPOSED, REQUIRES_APPROVAL (A-4) |
| `POST /api/auth/register` (Anima) | Registration abuse throttling | Local `limit_auth_attempts` (900s, 5); issuance via verifier | Same local behavior | Policy-dependent | Policy-dependent | DB + session | May 429/503 | Medium | 429/503 | Policy-dependent | PROPOSED, REQUIRES_APPROVAL |
| Session verification (protected routes using `require_identity`) | Access control | None (DB-backed session/token) | Unaffected by Valkey counter outage | N/A | N/A | DB `AdminSession` / token verification | Available if DB up | N/A for counters | 401/503 per DB/session state | `session_verification` depends on DB | CONFIRMED (current), PROPOSED for readiness |
| `POST /api/ai-hub/auth/refresh`, `POST /api/auth/refresh` (Anima) | Session continuity | `verifier.refresh` calls `issue` (check+reset) with trusted-proxy IP key | Fail-closed 503 on verifier check if Valkey configured unavailable | Fail closed if shared counter required | Fail closed | DB session | Refresh unavailable | Medium (availability) | 503 | `session_refresh` / `admin_auth` policy-dependent | PROPOSED, REQUIRES_APPROVAL |
| `POST /api/ai-hub/auth/logout`, `POST /api/auth/logout` (Anima), Love Lab lock | Session revocation | None (DB revoke) | Unaffected by Valkey counter outage | N/A | N/A | DB | Available if DB up (D5 preserved) | N/A | 204 / existing contract | `session_revocation` depends on DB | CONFIRMED (D5) |
| General HTTP endpoints behind `rate_limit_middleware` | Abuse/DoS throttling | HTTP rate limit (Valkey or local) | **Fail-open allow** on Valkey client/eval error when configured | Policy-dependent (fail-closed 503 vs degraded) | Fail closed if coordination required | None for counter itself | Requests allowed today on Valkey error; policy may change | High abuse risk if open | 429 when limited; 503 if fail-closed policy approved | `http_rate_limit` capability | PROPOSED, REQUIRES_APPROVAL (A-3) |
| `/api/health` | Liveness | None | Always 200 ok (process alive) | 200 | 200 | None | Always available | N/A | 200 | Liveness-only (D1) | CONFIRMED |
| `/api/ready` | Traffic admission signaling | DB, migrations (prod), Valkey health | 503 in prod if Valkey != ok (including unconfigured) | Capability-differentiated per D1 (proposed) | Reflect coordination capability | DB | May mark not ready | N/A | 200/503 with capability matrix (proposed) | Aggregate/capability per A-5 | PROPOSED, REQUIRES_APPROVAL |

### 7.2 Policy options analysis

| Option | Description | Brute-force/abuse risk | Availability | Consistency | Operational complexity | Assessment |
|---|---|---|---|---|---|---|
| A. Fail-closed for all counter-dependent endpoints | Deny/503 when counters cannot be enforced | Lowest | Lowest | High | Low-medium | Strong security, high outage coupling |
| B. Endpoint-specific behavior | Fail-closed for auth/login; policy-defined for general rate limiting; preserve DB-backed session ops | Low for auth, configurable for API abuse | Medium | High if explicit | Medium | Balanced but requires careful classification |
| C. Narrowly scoped emergency policy | Temporary degraded mode with explicit constraints/time bounds | Medium-high | Higher | Medium | High (controls/runbooks) | Only with explicit approval and monitoring |

**Recommendation:** Option B as default direction (fail-closed for admin/credential-protection paths requiring shared counters; endpoint-specific, explicitly approved behavior for general rate limiting and Anima local throttle). **Not approved.**

### 7.3 Anima local throttle assessment (A-4)

| Aspect | Finding | Evidence |
|---|---|---|
| Exact scope | `POST /api/auth/register` (max 5/900s), `POST /api/auth/login` (max 10/900s) in `app.routes.anima_accounts` | CONFIRMED |
| Process-local? | Yes (`AUTH_ATTEMPTS` module-level dict of deques) | CONFIRMED |
| Survives restart? | No | CONFIRMED |
| Duplicates/supplements shared counters? | Separate from verifier failed-login tracking; on successful login/register, `issue_shared_session` calls `verifier.issue` which performs check+reset (shared-counter path) but credential failures are not recorded via verifier | CONFIRMED |
| Multi-instance bypass? | Yes, throttling is per-instance only | CONFIRMED (code); NOT_VERIFIED (deployment) |
| Removal/change impact | Changing thresholds/window/keying/storage would alter existing protection and user behavior | CONFIRMED risk |

**Recommendation:** Treat Anima local throttle as a separate capability. Do not silently fold into D2/D3. If unified, require explicit approval, semantic equivalence analysis, and counter-continuity plan.

---

## 8. Readiness contract review (Decision Review D)

D1 is approved (differentiated readiness). Current implementation and proposed contract details:

| Question | Current state | Evidence | Proposed direction (REQUIRES_APPROVAL A-5) |
|---|---|---|---|
| Dependency health signal | `valkey_health_check()` returns unconfigured/unavailable/ok (PING-based); DB `SELECT 1`; migration version check in prod | CONFIRMED | Separate dependency health from capability availability |
| Capability availability signal | Not modeled; consumers have mixed behaviors | CONFIRMED | Model capabilities: `db`, `session_verification`, `session_revocation`, `admin_auth_counters`, `http_rate_limit`, `durable_fallback`, `coordination` |
| Aggregate readiness calculation | Boolean `overall_ready`; prod forces not-ready if Valkey != ok | CONFIRMED | Derived from required capabilities per deployment/policy; optional capabilities do not force global not-ready |
| Capabilities requiring Valkey | HTTP rate limit (primary), failed-login (primary) when configured | CONFIRMED | Only when Valkey is authoritative; fallback may satisfy capability |
| Capabilities requiring durable fallback | None today | CONFIRMED | Required when Valkey unavailable and D2/D3 approved |
| Capabilities requiring coordination | None today | CONFIRMED | Required for safe authority/failover if adopted |
| Optional capability unavailable | Not distinguished | CONFIRMED | Report degraded, keep required capabilities ready |
| Auth counters unavailable | Admin login check fails closed 503; middleware may fail open | CONFIRMED | Capability `admin_auth_counters` unavailable → auth endpoints 503 per policy; readiness reflects |
| During authority transitions | No transitions implemented | CONFIRMED | In-flight requests bound to generation; readiness may report `recovering`/`degraded` |
| PING ok but Lua/EVAL unusable | Not detected; health is PING-only | CONFIRMED | Consider representative health or capability probes (bounded, safe) |

### 8.1 `/api/health`
- **Current:** `GET /api/health` → `{"status":"ok","service":...}`. No dependency checks. (`CONFIRMED`, `app/main.py` L330)
- **D1:** Must remain liveness-only. No change.

### 8.2 `/api/ready`
- **Current:** `GET /api/ready` → 200 `{"status":"ready","service":...,"checks":{...}}` or 503 `{"status":"not_ready",...}`. Checks: database, migrations (prod), valkey. In prod, valkey != ok → not ready. (`CONFIRMED`, `app/main.py` L335)
- **Proposed:** Capability matrix response (schema TBD) preserving backward-compatible interpretation where possible; do not expose internal infra details. `REQUIRES_APPROVAL A-5`

### 8.3 Consumers

- Frontend search (`C:\laragon\www\platform-web\src`) for `/api/ready`, `/api/health`, `readiness`: **no matches**. (`CONFIRMED`)
- Deployment/orchestrator probe consumers: **UNVERIFIED** (not inspected outside repos).

---

## 9. Failure scenario walkthroughs

| Scenario | Expected safe outcome | Current behavior (evidence) | Gap |
|---|---|---|---|
| Valkey available, single instance | Shared counters enforced | Valkey scripts used; local fallback only when unconfigured | Live behavior NOT_RUN_SAFETY_BOUNDARY |
| Valkey configured, unavailable at startup | Policy-dependent (degraded vs not ready) | Init fails open (client None), app starts; prod readiness 503 | No re-init; mixed consumer behavior |
| Valkey fails after startup | Counters degrade per policy | Middleware fail-open; login check 503; record/reset may fallback local | Inconsistent, no authority model |
| Valkey timeout/eval error | Bounded failure, no bypass | Middleware fail-open; check 503; record local fallback possible | Counter drift risk |
| Both Valkey and durable fallback unavailable | Fail closed for counter-dependent protections (D2) | No durable fallback exists | UNVERIFIED (not implemented) |
| Coordination unavailable | Fail closed for writes | No coordination exists | UNVERIFIED |
| Valkey recovery with staggered detection | Safe handoff, no split-brain | No recovery orchestration | UNVERIFIED |
| Multi-instance, healthy Valkey | Consistent shared counters | Intended via shared keys/scripts | NOT_RUN_SAFETY_BOUNDARY |
| Multi-instance, Valkey outage | No bypass of intended thresholds | Local fallbacks/mixed behaviors can diverge | POTENTIAL_RISK |
| Process restart | Durable counter state survives (D2) | Valkey state survives if Valkey up; local fallbacks lost | Durable fallback not implemented |
| Client key normalization change | Counter continuity preserved | Keys differ across paths today (`request.client.host` vs trusted-proxy helper) | Continuity risk, REQUIRES_APPROVAL A-6 |

---

## 10. Future validation matrix (no unsafe tests executed)

| Test | Preconditions | Failure injection | Expected result | Invariant validated | Infrastructure |
|---|---|---|---|---|---|
| Single-instance counter semantics (rate limit) | App + Valkey configured | Send >=300 requests in 60s | 429 after threshold, correct Retry-After, window expiry | Sliding-window equivalence | Isolated disposable Valkey |
| Single-instance counter semantics (failed-login) | App + Valkey configured | Reproduce actual check+record sequence for AI Hub/Love Lab login failures | Block at actual threshold (~5 failed attempts) per preserved semantics; reset on success | Rolling-window + caller-sequence equivalence (D4) | Isolated disposable Valkey |
| Multi-instance atomicity | 2+ app instances, shared Valkey | Concurrent requests across instances | Global threshold enforced consistently | Shared atomic counters (D3) | Isolated multi-instance env |
| Concurrent failed-login requests | Shared counter backend | Parallel failed logins same key | Monotonic failures, no lost increments, correct block | Atomicity | Isolated |
| Concurrent HTTP rate-limit requests | Shared counter backend | Parallel requests same IP | Correct count, no double-count errors beyond semantics | Atomicity | Isolated |
| Exact threshold boundary | Controlled clock/time | Requests at boundary | Deny/allow matches script semantics | Boundary correctness | Isolated |
| TTL and expiration | Controlled time | Wait past window/TTL | Counter resets/evicts correctly | Expiration equivalence | Isolated |
| Retry-After calculation | Oldest event known | Exceed limit | `Retry-After` matches `ceil(oldest+window-now)` | Contract preservation | Isolated |
| Process restart | Durable fallback active | Restart app instances | Counter state preserved | Durability (D2) | Isolated DB |
| Valkey unavailable | Configured Valkey down | Stop Valkey | Behavior matches approved outage policy (no silent local fallback) | D2, A-3 | Isolated |
| Valkey recovery | Fallback authoritative | Start Valkey, trigger handoff | Safe authority transfer, no split-brain, no lost/double counts | Fencing/handoff | Isolated |
| DB fallback unavailable | Fallback primary | Stop DB | Fail closed for counter-dependent endpoints | D2 | Isolated |
| Coordination unavailable | Coordination store down | Block coordination | Writes rejected 503 | Fencing safety | Isolated |
| Stale writer after lease expiry | Paused instance | Expire lease, acquire new epoch, resume stale write | Stale write rejected | FENCING_NOT_PROVEN until demonstrated | Isolated fault injection |
| In-flight requests during authority transition | Concurrent traffic | Trigger failover/handoff mid-request | Request uses captured generation; stale mutation rejected | Consistency | Isolated |
| Split-brain simulation | Network partition | Partition instances/stores | No dual-authority mutations | Split-brain prevention | Isolated fault injection |
| Client IP/key normalization continuity | Trusted proxy config change | Same client, different derived key | Continuity or explicit reset per approved policy | A-6 | Isolated |
| Readiness during partial outage | Toggle dependencies | Disable Valkey/fallback/DB | Capability matrix reflects state; liveness unchanged | D1, A-5 | Isolated |
| Session verification independent from counter storage | Valkey down, DB up | Call protected endpoint with valid session | Session verification works (DB-backed) | Separation of concerns | Isolated |
| AUTH-001 regression protection | Logout flows | Valid/missing/invalid/revoked/DB-failure logout | Existing contract preserved (204, await revoke, cookie deletion, 401/503 per verifier) | D5 | Existing test env |

---

## 11. Approval register

| ID | Decision | Existing approval | New approval required | Options | Evidence | Recommendation | Risks | Reversibility | Required validation | Blocks implementation |
|---|---|---|---|---|---|---|---|---|---|---|
| D1 | Differentiated readiness | Approved (C) | No (contract details via A-5) | N/A | `/api/health` liveness, `/api/ready` aggregate today | Implement capability matrix | Contract breakage if consumers assumed | Medium | Consumer/probe review | No |
| D2 | Durable shared fallback | Approved in principle (D) | Technology + failure behavior | DB per-event, DB aggregate, other durable shared | No proven equivalent fallback; per-event only plausible for sliding window | Per-event for rate limit + aggregate for failed-login **only if proven** | Semantic drift, contention, split-brain | Low-medium (schema/ops) | Prototype equivalence tests | Yes |
| D3 | Strict shared atomic counters | Approved (A) | Concrete implementation design | Valkey Lua, DB tx+locking | Lua atomic today; DB design unproven | Single authoritative store per capability with proven atomicity | Deadlocks, latency, inconsistency | Medium | Concurrency/fault tests | Yes |
| D4 | Preserve existing semantics | Approved (A) | Only if separately evidenced defect requires change | Preserve as-is; fix double-increment as separate approved change | Double increment confirmed in source; not asserted by tests | **Preserve actual semantics** (including double-increment effect) unless separate approval | Behavior change breaks lockout expectations | Low if preserved | Caller-sequence tests | Yes (for semantic changes) |
| D5 | Preserve logout contract | Approved | No | N/A | AUTH-001 closed, logout awaits revoke | No change | Regression if touched | N/A | Existing AUTH-001 tests | No |
| A-1 | Fallback data model | Not approved | Yes | A: event records, B: aggregate, C: other | See Section 5; NO_PROVEN_SEMANTICALLY_EQUIVALENT_FALLBACK | Per-event for sliding window; aggregate only for rolling window; reject unproven hybrids | Wrong model breaks D4 | Low once deployed | Equivalence prototype | Yes |
| A-2 | Authority/fencing protocol | Not approved | Yes | X: DB-backed epochs, Y: separate lease mechanism | FENCING_NOT_PROVEN; two distinct designs compared | DB-backed epochs if DB fallback approved, **but only with proven storage-level fencing** | Split-brain, stale writes | Low | Fault-injection proof | Yes |
| A-3 | Total outage policy | Not approved | Yes | Fail-closed all, endpoint-specific, narrow emergency | Mixed current behavior; Section 7 matrix | Endpoint-specific fail-closed for auth counters | Availability loss vs abuse risk | High (configurable) | Outage/failover tests | Yes |
| A-4 | Anima local throttle disposition | Not approved | Yes, if behavior changes | Keep separate, unify into shared counters, hybrid | Local per-process 900s deque, not shared | Keep separate; treat as distinct capability until approved | Multi-instance bypass remains if unchanged | Medium | Dedicated tests | Yes (if unified) |
| A-5 | Readiness response contract | Partially defined | Yes, for external contract changes | Keep aggregate, add capability matrix, hybrid | No frontend consumers found; deployment probes UNVERIFIED | Capability matrix with backward-safe fields | Probe/client breakage | Medium | Consumer verification | Yes (for contract change) |
| A-6 | Client identity normalization/transition | Not approved | Yes, if counter continuity changes | Trusted-proxy helper everywhere, keep route-local, hybrid with migration | Inconsistent key derivation confirmed; continuity risk on change | Normalize to trusted-proxy helper with explicit continuity/reset plan | Lockout bypass or mass reset | Low-medium | Key-continuity tests | Yes (if changed) |

---

## 12. Final architecture decision

**Status: `ARCHITECTURE_NOT_READY`**

**Rationale:**
- `NO_PROVEN_SEMANTICALLY_EQUIVALENT_FALLBACK`: no DB fallback model has demonstrated exact equivalence to both sliding-window (rate limit) and rolling-window anchor-to-first-failure (failed-login) semantics under concurrency, expiry, restart, and failover.
- `FENCING_NOT_PROVEN`: no distributed authority/fencing protocol is implemented or proven to reject stale writes across Valkey and fallback paths, including coordination outage and partitions.
- Critical approvals unresolved: A-1 (fallback model), A-2 (authority/fencing), A-3 (total outage policy), A-4 (Anima throttle if unified), A-5 (readiness contract changes), A-6 (client-key normalization continuity).
- Multi-instance, outage, recovery, and fault-injection behaviors are `NOT_RUN_SAFETY_BOUNDARY` / `UNVERIFIED`.
- Actual failed-login double-increment semantics are confirmed but not test-asserted; preserving D4 requires explicit semantic contract tests before implementation.

**Not confused:** This is not "technically plausible," "documented," "proven," or "implementation authorized." It is a decision review identifying blockers.

**Smallest additional investigation/prototype needed (do not implement now):**
1. Isolated, disposable prototype proving DB fallback semantic equivalence for (a) rate-limit sliding window with per-event records and (b) failed-login rolling window with preserved double-increment caller sequence, including boundary/Retry-After/concurrency tests.
2. Isolated fault-injection proof of fencing/authority protocol rejecting stale writers across both stores during partition, lease expiry, recovery handoff, and coordination outage.

---

## 13. Remaining blockers and next recommended action

| Blocker | Type | Next action |
|---|---|---|
| No proven semantically equivalent fallback | Technical proof gap | Design and run isolated prototype tests (separately approved) for A-1 |
| No proven fencing/split-brain prevention | Technical proof gap | Define and fault-inject authority protocol (separately approved) for A-2 |
| Unapproved outage policy | Security/product decision | Decide A-3 endpoint matrix |
| Anima throttle scope unclear for D2/D3 | Security/product decision | Decide A-4 |
| Readiness contract external impact unverified | Ops/product/contract | Verify probes/consumers; decide A-5 |
| Client-key normalization continuity undefined | Security/engineering decision | Decide A-6 and continuity plan |
| Double-increment semantics not test-asserted | Evidence gap | Add semantic contract tests preserving D4 (separate approved task) |
| Real Valkey/multi-instance/outage behavior unverified | Validation gap | Safe isolated integration/fault-injection environment |

**Next recommended action:** Obtain explicit decisions on A-1 through A-6 and D4 semantic-preservation scope, then authorize isolated proof work (not production implementation) to close `NO_PROVEN_SEMANTICALLY_EQUIVALENT_FALLBACK` and `FENCING_NOT_PROVEN`.
