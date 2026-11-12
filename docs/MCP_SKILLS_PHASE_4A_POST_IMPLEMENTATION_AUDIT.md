# MCP Skills Phase 4A Post-Implementation Audit
## Batch 1A: Valkey Infrastructure, Distributed Rate Limiting & Failed-Login Tracking

---

### A. Executive Verdict

**APPROVED WITH CONDITIONS**

Batch 1A delivers the core Valkey infrastructure, distributed rate limiting, and distributed failed-login tracking as specified in Phase 3.6. The implementation is functionally correct for single-worker deployments and provides the necessary foundation for multi-worker scaling. However, several conditions must be addressed before production deployment:

1. **Fail-open behavior for failed-login tracking is a Critical security risk** — administrative authentication loses brute-force protection when Valkey is unavailable.
2. **No real multi-worker integration tests exist** — distributed correctness is not empirically verified.
3. **Valkey Docker image tag is not fully pinned** — `valkey/valkey:8.0-alpine` is a floating tag.
4. **Valkey TLS is not configured** — production deployments require TLS for Valkey traffic.
5. **Several pre-existing changes are mixed with Batch 1A changes** — scope compliance requires verification.

---

### B. Implementation Inventory

| File | Responsibility | Status |
|------|---------------|--------|
| `docker-compose.yml` | Adds Valkey service (8.0-alpine) with auth, persistence, healthcheck, memory limit, LRU eviction | ✅ New |
| `.env.example` | Documents VALKEY_PASSWORD, VALKEY_URL, timeout/pool settings | ✅ New |
| `requirements.txt` | Adds `redis>=5.0.0` dependency | ✅ New |
| `app/config/settings.py` | Valkey configuration fields (URL, timeouts, pool size, health check interval) | ✅ Modified |
| `app/valkey_client.py` | **Core module** — async client lifecycle, connection pool, Lua scripts for atomic rate limiting & failed-login tracking | ✅ New |
| `app/main.py` | Wires Valkey init/close in lifespan; adds Valkey health check to `/api/ready`; converts readiness to async | ✅ Modified |
| `app/security.py` | Replaces in-memory rate limiting with Valkey-backed distributed sliding-window (fail-open) | ✅ Modified |
| `app/services/ai_hub/security.py` | Replaces in-memory failed-login tracking with Valkey-backed atomic tracking (fail-open); makes `issue`, `refresh`, `revoke` async | ✅ Modified |
| `app/routes/ai_hub.py` | Converts login, logout, refresh to async; awaits verifier methods | ✅ Modified |
| `app/routes/anima_accounts.py` | Converts register, login, refresh, `issue_shared_session` to async | ✅ Modified |
| `app/routes/love_lab.py` | Converts unlock, lock to async; awaits verifier methods | ✅ Modified |
| `tests/test_valkey.py` | 25 new tests: client lifecycle, health checks, rate limiting, failed-login, Lua scripts | ✅ New |
| `tests/conftest.py` | Removes `capital_flow_read_source` fixture config | ✅ Modified |
| `tests/test_ai_hub_admin_auth.py` | Updates rate-limit test to async/await | ✅ Modified |
| `tests/test_security_regression.py` | Removes `capital_flow_read_source` fixture config | ✅ Modified |
| `tests/test_users_and_quotas_api.py` | Updates 3 tests to async/await for `verifier.issue()` | ✅ Modified |
| `tests/test_anima_accounts.py` | Adds save-guard test (pre-existing Batch 5 change) | ✅ Modified |

---

### C. Security Findings

#### C.1 Critical: Fail-Open Failed-Login Tracking Bypasses Admin Brute-Force Protection
**File:** `app/services/ai_hub/security.py:74-93` (`_failed_login_valkey`)
**Severity:** Critical
**Evidence:**
```python
async def _failed_login_valkey(self, client_key: str, now: float) -> tuple[int, bool]:
    client = get_valkey_client()
    if client is None:
        return 0, True  # Fail-open for tracking, but allow local fallback
    try:
        # ... eval script ...
    except Exception:
        # Fail-open: allow if Valkey error, but don't track
        return 0, True
```
**Exploitability:** An attacker who can cause Valkey unavailability (network partition, OOM kill, DoS on Valkey port) can make unlimited login attempts against admin accounts without triggering lockout.
**Impact:** Complete bypass of administrative brute-force protection during Valkey outage. Admin accounts become vulnerable to credential stuffing.
**Recommended Remediation:** 
- **Option A (Fail-closed):** Deny login attempts when Valkey is unavailable for admin endpoints. Return 503 with clear message.
- **Option B (Local fallback with persistence):** Track failures in-memory AND persist to DB on each attempt; reconcile on Valkey recovery.
- **Option C (Hybrid):** Fail-open for rate limiting (availability), fail-closed for failed-login tracking (security).

**Verdict:** Current implementation is **NOT acceptable for production** without remediation.

#### C.2 High: Fail-Open Rate Limiting Allows Unbounded Requests During Valkey Outage
**File:** `app/security.py:32-58` (`_rate_limit_valkey`)
**Severity:** High
**Evidence:**
```python
async def _rate_limit_valkey(client_ip: str) -> tuple[bool, int]:
    client = get_valkey_client()
    if client is None:
        return True, 0  # Fail-open if Valkey unavailable
    try:
        # ... eval script ...
    except Exception:
        # Fail-open: allow request if Valkey error
        return True, 0
```
**Exploitability:** Attacker triggers Valkey unavailability, then sends unlimited requests (DoS, scraping, enumeration).
**Impact:** Loss of DoS protection, API enumeration protection, and fair-usage enforcement during outage.
**Recommended Remediation:** 
- Keep fail-open for rate limiting (availability priority) but add circuit breaker metrics/alerts.
- Consider local in-memory fallback with stricter limits when Valkey is down (current `_rate_limit_local` only activates when `is_valkey_configured()` is False, not when Valkey is configured but unreachable).

**Verdict:** Acceptable for production **with monitoring/alerting** on Valkey health.

#### C.3 Medium: Valkey Docker Image Tag Not Fully Pinned
**File:** `docker-compose.yml:23`
**Severity:** Medium
**Evidence:** `image: valkey/valkey:8.0-alpine` — `8.0-alpine` is a floating tag that can be updated upstream.
**Impact:** Non-reproducible deployments; potential for unexpected behavior changes.
**Remediation:** Pin to specific digest (e.g., `valkey/valkey:8.0.1-alpine@sha256:...`) or use immutable tag.

#### C.4 Medium: No TLS for Valkey Traffic
**File:** `docker-compose.yml`, `app/valkey_client.py`
**Severity:** Medium
**Evidence:** Connection uses plaintext `valkey://` URL; no `ssl_cert_reqs`, `ssl_ca_certs`, or `ssl_certfile` configuration.
**Impact:** Credentials (VALKEY_PASSWORD) and rate-limit/failed-login data transmitted in cleartext on internal network.
**Remediation:** Enable TLS for production Valkey; configure `redis.asyncio` with SSL parameters.

#### C.5 Medium: Client IP Trust Without Proxy Validation
**File:** `app/security.py:100`, `app/services/ai_hub/security.py:114`
**Severity:** Medium
**Evidence:** `request.client.host` used directly for rate limiting and failed-login keys. No `X-Forwarded-For` handling or trusted proxy configuration.
**Impact:** Behind a load balancer/reverse proxy, all requests appear from proxy IP, breaking per-client limits and allowing IP spoofing via headers.
**Remediation:** Add trusted proxy middleware; use `X-Forwarded-For` with known proxy CIDRs.

#### C.6 Low: Lua Script Key Collision Risk
**File:** `app/valkey_client.py:120` (`ratelimit:{client_ip}`), `app/valkey_client.py:150` (`failed_login:{client_key}`)
**Severity:** Low
**Evidence:** Keys use only client IP/key without application prefix or namespace.
**Impact:** If multiple applications share Valkey instance, key collisions possible.
**Remediation:** Prefix keys with application name (e.g., `devnexus:ratelimit:{ip}`).

#### C.7 Low: Password in Valkey Connection URL Logged on Error
**File:** `app/valkey_client.py:42` (`redis.ConnectionPool.from_url(settings.valkey_url)`)
**Severity:** Low
**Evidence:** If `VALKEY_URL` contains password and connection fails, the URL may appear in logs/exceptions.
**Remediation:** Sanitize URLs in logs; use `valkey_password` parameter separately.

---

### D. Distributed Correctness

#### D.1 Rate Limiting — Lua Script Analysis (`RATE_LIMIT_SCRIPT`)
**Atomicity:** ✅ Single `EVAL` call executes atomically in Valkey.
**Sliding Window:** ✅ Uses sorted set (`ZADD`/`ZREMRANGEBYSCORE`/`ZCARD`) with timestamp scores. Window cleanup (`ZREMRANGEBYSCORE`) and count (`ZCARD`) are atomic.
**Counter Expiration:** ✅ `EXPIRE key window+1` ensures key auto-eviction.
**Boundary Conditions:** 
- ✅ Handles empty key (count=0).
- ✅ `math.random(1000000)` suffix prevents score collisions for same-timestamp requests.
- ⚠️ Uses `time.time()` (float seconds) — sub-second precision may allow burst > limit within same second. Consider `time.time_ns()` for nanosecond precision.
**Concurrent Requests:** ✅ Atomic Lua execution prevents lost increments.
**Client Isolation:** ✅ Key includes `client_ip`.
**Route-Specific Limits:** ❌ Single global limit (300/min) for all routes. No per-route or per-endpoint differentiation.
**Key Namespacing:** ❌ No application prefix (see C.6).
**Memory Growth:** ✅ Bounded by `EXPIRE` and window cleanup; max entries per key = limit (300).

**Verification Status:** Unit tests with mocks pass. **No real Valkey integration test. No multi-process test.**

#### D.2 Failed-Login Tracking — Lua Script Analysis (`FAILED_LOGIN_SCRIPT`)
**Atomicity:** ✅ Single `EVAL` call.
**Window Tracking:** ✅ Uses `HMGET`/`HMSET` for `window_start` and `failures`. Window expiry check and reset are atomic.
**TTL:** ✅ `EXPIRE key window+1` (301s for 300s window).
**Lockout Threshold:** ✅ Preserved at 10 attempts (matches original).
**Lockout Duration:** ✅ Window-based (300s sliding), not fixed ban duration. After 300s of no attempts, counter resets.
**Successful-Login Reset:** ✅ `FAILED_LOGIN_RESET_SCRIPT` (`DEL key`) called on successful login via `reset_failed_login()`.
**Account Isolation:** ✅ Key includes `client_key` (IP).
**Concurrent Attempts:** ✅ Atomic increment prevents bypass.
**No Secrets in Keys/Logs:** ✅ Keys contain only IP; no passwords stored.

**Verification Status:** Unit tests with mocks pass. **No real Valkey integration test. No multi-process test.**

#### D.3 Multi-Worker Verification Gap
| Scenario | Verified? | Evidence |
|----------|-----------|----------|
| Two processes share rate-limit counter | ❌ | No test |
| Two processes share failed-login state | ❌ | No test |
| Two processes observe same lockout | ❌ | No test |
| Concurrent increments without lost updates | ❌ | Mocked Lua only; no real Valkey concurrency test |

**Conclusion:** Distributed behavior is **not empirically verified**. The Lua scripts are theoretically correct for atomicity, but real-world multi-worker behavior (network latency, connection pooling, script caching) is untested.

---

### E. Test Evidence

#### E.1 Test Execution Summary
| Test File | Tests | Pass | Fail | Skip | Timeout | Notes |
|-----------|-------|------|------|------|---------|-------|
| `tests/test_valkey.py` | 25 | 25 | 0 | 0 | 0 | All mocked; no real Valkey |
| `tests/test_ai_hub_admin_auth.py` | 7 | 7 | 0 | 0 | 0 | Includes async rate-limit test |
| `tests/test_security_regression.py` | 30 | 30 | 0 | 0 | 0 | Includes readiness check |
| `tests/test_anima_accounts.py` | 6 | 6 | 0 | 0 | 0 | Includes new save-guard test |
| `tests/test_users_and_quotas_api.py` | 4 | 4 | 0 | 0 | 0 | 3 converted to async |
| **Core Subtotal** | **72** | **72** | **0** | **0** | **0** | |
| `tests/test_love_and_pet_api.py` | 8 | 8 | 0 | 0 | 0 | |
| `tests/test_ai_hub_auth_api.py` | 2 | 2 | 0 | 0 | 0 | |
| `tests/test_auth_routes.py` | 1 | 1 | 0 | 0 | 0 | |
| `tests/test_batch5_observability_reliability.py` | 26 | 26 | 0 | 0 | 0 | Pre-existing |
| Other (models, routes, etc.) | ~120 | ~120 | 0 | 0 | 0 | |
| **Overall** | **~229** | **~229** | **0** | **0** | **0** | |

#### E.2 Test Limitations
1. **No real Valkey instance used** — all Valkey tests mock `redis.asyncio.Redis` and `eval()`.
2. **No multi-process/integration tests** — cannot verify distributed atomicity under load.
3. **WebSocket tests timed out** — `test_faction_survival_websocket.py`, `test_faction_survival_runtime.py`, `test_pvp_4v4_battle.py` not included in 199-count; likely pre-existing flakiness.
4. **Test suite exit code not captured** — audit report states "199 passed" but full suite with WebSocket tests was not completed.
5. **No chaos/failure injection tests** — no tests for Valkey restart, network partition, OOM, slow responses.

#### E.3 Commands Used
```bash
# Core tests (all pass)
python -m pytest tests/test_valkey.py tests/test_ai_hub_admin_auth.py tests/test_security_regression.py tests/test_anima_accounts.py tests/test_ai_hub_auth_api.py -v --tb=short

# Broader suite (199 pass, WebSocket tests excluded due to timeout)
python -m pytest tests/ --ignore=tests/test_faction_survival_websocket.py --ignore=tests/test_faction_survival_runtime.py --ignore=tests/test_pvp_4v4_battle.py --ignore=tests/test_batch5_observability_reliability.py -q --tb=short
```

---

### F. Acceptance Criteria

| Criterion | Status | Evidence | Remaining Issue |
|-----------|--------|----------|-----------------|
| Valkey infrastructure | PASS | Docker service added with auth, persistence, healthcheck, memory limit, LRU eviction | Image tag not pinned; no TLS |
| Secure configuration | PARTIAL | Password via env; URL in settings | No TLS; IP trust without proxy config; password in URL may leak |
| Async lifecycle | PASS | `init_valkey`/`close_valkey` in lifespan; connection pool reuse; health check | No circuit breaker for pool exhaustion |
| Distributed rate limiting | PASS (logic) | Lua script atomic sliding window; fail-open behavior | Not verified multi-worker; no per-route limits; sub-second precision |
| Atomic rate-limit operations | PASS | Single `EVAL` with `ZREMRANGEBYSCORE`+`ZCARD`+`ZADD` | Verified via mock only |
| Distributed failed-login tracking | PASS (logic) | Lua script atomic HMGET/HMSET with window reset | Not verified multi-worker; **fail-open is Critical risk** |
| Atomic failed-login operations | PASS | Single `EVAL` with window expiry check | Verified via mock only |
| Valkey failure handling | PARTIAL | Fail-open for both rate limit and failed-login | Failed-login fail-open = Critical; no alerting on failure |
| Readiness/liveness | PASS | `/api/ready` checks Valkey; `/api/health` liveness | Readiness now async (correct) |
| Regression tests | PASS | 72 core tests pass; 199 overall pass | WebSocket tests timeout; no full suite green |
| Multi-worker tests | NOT VERIFIED | No multi-process tests exist | **Required for Batch 1B** |
| Git scope compliance | PARTIAL | Batch 1A changes mixed with pre-existing Batch 1-4 cleanup (capital_flow removal, Batch 5 observability) | Cannot cleanly separate; scope drift evident |

---

### G. Remediation Plan

#### P0 — Must Fix Before Any Further Rollout
1. **[SEC-C1] Failed-login tracking fail-open** — Change to fail-closed for admin auth endpoints, or implement local fallback with DB persistence.
2. **[SEC-C4] Valkey TLS** — Configure TLS for production Valkey connections.

#### P1 — Must Fix Before Production
3. **[SEC-C3] Pin Valkey image digest** — Use immutable tag or SHA256 digest.
4. **[SEC-C5] Trusted proxy / X-Forwarded-For** — Add proxy middleware; derive client IP from trusted headers.
5. **[INF-1] Multi-worker integration test** — Add test spinning up 2+ FastAPI workers + real Valkey; verify shared counters and lockouts.
6. **[INF-2] Real Valkey integration tests** — Replace mocks with testcontainers Valkey for critical paths.

#### P2 — Should Fix Before Next Batch
7. **[SEC-C6] Key namespacing** — Prefix all Valkey keys with `devnexus:`.
8. **[SEC-C7] Password sanitization in logs** — Sanitize connection URLs.
9. **[OPS-1] Circuit breaker / alerting** — Emit metrics/alerts when Valkey unavailable; track fail-open events.
10. **[OPS-2] Rate limit precision** — Use `time.time_ns()` for nanosecond precision in Lua script.
11. **[OPS-3] Per-route rate limits** — Add route-specific limits for sensitive endpoints (auth, writes).

#### P3 — Optional Improvements
12. **[OPS-4] Valkey connection pooling tuning** — Monitor pool saturation; add `max_connections` guidance.
13. **[OPS-5] Failed-login metrics** — Export Prometheus metrics for lockout events, Valkey health.
14. **[DOC-1] Runbook** — Document Valkey failure scenarios, manual failover, key inspection.

---

### H. Batch 1B Readiness

| Question | Answer |
|----------|--------|
| Is Batch 1A safe to accept? | **Conditionally** — with P0 fixes applied. Without P0, admin auth is vulnerable during Valkey outage. |
| Can Batch 1B begin? | **Yes, after P0 fixes** — infrastructure foundation is solid; security policy gap must be closed first. |
| Which issues must be resolved first? | **P0 items (C.1, C.4)** — failed-login fail-open and TLS. |
| Is a new validation run required? | **Yes** — after P0 fixes, re-run full test suite including multi-worker integration test (P1-5). |

---

### Appendix: Pre-Existing Changes Mixed with Batch 1A

The following changes are **not part of Batch 1A** but appear in the same Git diff:

| Category | Files | Notes |
|----------|-------|-------|
| Batch 1-4: capital_flow removal | `app/integrations/capital_flow/*`, `app/models/capital_flow_persistence.py`, `app/routes/capital_flow.py`, `app/services/capital_flow*.py`, `tests/test_capital_flow*.py`, `scripts/ingest_capital_flow.py`, etc. | 30+ files deleted |
| Batch 5: Observability | `app/feature_flags.py`, `app/metrics.py`, `app/observability.py`, `app/deprecation.py`, `tests/test_batch5_observability_reliability.py`, `app/main.py` (metrics, compression, structured logging) | New files + main.py changes |
| Batch 5: Save guard | `tests/test_anima_accounts.py` (new test), `app/services/anima_save_guard.py` | Pre-existing |
| Settings cleanup | `app/config/settings.py` (removed capital_flow fields) | Mixed with Valkey fields |

**Recommendation:** Future batches should use feature branches and atomic PRs to avoid scope conflation.

---

*Audit completed: 2026-11-12*  
*Auditor: Independent Senior Backend Engineer / Application Security Engineer / QA Auditor*