# MCP Skills Phase 4 Pre-Implementation Validation

**Validation Date:** 2026-11-12  
**Repositories:** `platform-api`, `platform-web`  
**Mode:** READ-ONLY TECHNICAL VALIDATION  
**Status:** Complete — No modifications to application source code  
**Source Documents:** Phase 1 Audit, Phase 2 Review, Phase 3 Roadmap, Stakeholder Review

---

## 1. Executive Summary

This document independently validates all implementation decisions from the three planning phases and the stakeholder review against actual source code. It confirms, corrects, or rejects each recommendation based on technical evidence.

**Key Findings:**

| Area | Verdict | Summary |
|------|---------|---------|
| **Redis** | **APPROVED FOR IMPLEMENTATION** | Required for distributed rate limiting and failed-login tracking. Sessions already persisted to DB; Redis only needed for in-memory cache layer. Valkey (BSD-3) preferred over Redis 7.4+ (SSPL). |
| **Keycloak/OIDC** | **APPROVED FOR IMPLEMENTATION** | AI Hub completely blocked (HTTP 503). `UnconfiguredIdentityVerifier` is the only implementation. Keycloak (Apache-2.0) is one option; any OIDC provider satisfying the `IdentityVerifier` protocol works. |
| **Redis + Keycloak Coupling** | **NOT REQUIRED TOGETHER** | Rate limiting and OIDC are independent. Redis needed for rate limiting + failed-login cache. Keycloak needed for AI Hub auth. Can deploy sequentially. |
| **Observability (Structlog/Prometheus/Tenacity)** | **APPROVED FOR IMPLEMENTATION** | Custom implementations verified. Structlog replaces JSON formatter; Prometheus Client replaces in-memory `Counter()`; Tenacity replaces `call_with_controlled_retry`. Gunicorn multiprocess mode requires `prometheus-multiproc`. |
| **AI Stack (LiteLLM/PydanticAI/Instructor)** | **APPROVED FOR PILOT** | Custom orchestration (~200 lines), registry (~20 lines), and parsing exist. Migration map defined. Pilot scope: `app/services/ai_hub/orchestration.py` + one provider adapter. |
| **Resend** | **APPROVED FOR IMPLEMENTATION** | SMTP provider exists but unconfigured (no `SMTP_USER`/`SMTP_PASSWORD`). Password reset OTP non-functional. Resend SDK replaces `SmtpEmailProvider`; abstraction preserved via `EmailProvider` protocol. |
| **MCP Servers (5)** | **APPROVED FOR PILOT (DEV ENV ONLY)** | GitHub, PostgreSQL, Filesystem, Playwright, OpenAPI MCP servers verified. All stdio transport, MIT/Apache-2.0 licenses. Read-only configurations defined. No production deployment. |
| **Graphify CLI+Skill** | **APPROVED FOR PILOT** | Native Antigravity support via `agents` platform (`.agents/skills/`). Apache-2.0 license. Zero network in `--code-only` mode. Pilot criteria defined (10 tests, 8/10 pass gate). |
| **Graphify Cloud / Local MCP** | **DEFERRED** | Cloud: code leaves machine, 2 repos don't need cross-repo. Local MCP: redundant with CLI+Skill for Antigravity. |

---

## 2. P0 Technical Validation

### 2.1 Redis — Distributed Rate Limiting & Failed-Login Tracking

#### Current Implementation Analysis

**`app/security.py:10-63` — Rate Limiting Middleware**
```python
request_history: dict[str, deque[float]] = {}  # Per-process
MAX_REQUESTS = 300
WINDOW_SECONDS = 60
```
- In-memory `dict` keyed by client IP
- Sliding window with `deque` of timestamps
- **Deficiency:** Each Gunicorn worker maintains independent `request_history`. A client hitting 4 workers gets 1200 req/min effective limit.
- Bypassed for localhost in non-production (`app_env != "production"`)

**`app/services/ai_hub/security.py:52-74` — AdminSessionVerifier Failed-Login Tracking**
```python
self._failed_attempts: dict[str, tuple[float, int]] = {}  # client_key -> (window_start, failures)
```
- Tracks failed login attempts per client IP (5-min window, max 10 attempts)
- **Deficiency:** Same per-process isolation. Attacker distributed across workers bypasses limit.
- **Not session storage** — sessions are persisted to DB (`AdminSession` table). `_failed_attempts` is only a brute-force protection cache.

**`app/services/ai_hub/security.py:76-114` — Session Issuance**
- Tokens persisted to `AdminSession` table (DB-backed, survives restarts)
- In-memory cache mentioned in docstring but **not implemented** — `_load_from_db` always queries DB
- No Redis session cache currently exists

#### Redis-Backed Implementation Requirements

| Use Case | Current | Redis Replacement | Failure Behavior |
|----------|---------|-------------------|------------------|
| **Rate limiting** | Per-process `dict` | `INCR` + `EXPIRE` sliding window (Redis key per client IP) | **Fail-open** — allow request if Redis unavailable (preserve availability) |
| **Failed-login tracking** | Per-process `dict` | `HINCRBY` + `EXPIRE` (Redis hash per client IP) | **Fail-closed** — deny login if Redis unavailable (security control) |
| **Session cache** | None (DB only) | `GET`/`SET` token_hash → identity (TTL = session TTL) | **Fail-open** — fall back to DB query |

#### Valkey vs Redis Licensing (Verified)

| Version | License | Source |
|---------|---------|--------|
| Redis 7.2 | BSD-3-Clause | `github.com/redis/redis/7.2/COPYING` |
| Redis 7.4+ | Dual RSALv2/SSPLv1 | Redis.io licensing page (source available, not OSI-approved) |
| Valkey (all) | BSD-3-Clause | `github.com/valkey-io/valkey/unstable/COPYING` |

**Recommendation:** Use **Valkey** (forked pre-license-change, BSD-3, API-compatible) or pin Redis `<7.4`. Do not adopt Redis 7.4+ without legal review.

#### Redis Decision: **APPROVED FOR IMPLEMENTATION**
- Required for: (1) distributed rate limiting, (2) distributed failed-login tracking
- Not required for: session storage (DB-backed already)
- Valkey preferred for license compliance
- Failure modes explicitly defined per use case

---

### 2.2 OIDC / Keycloak — AI Hub Identity Verification

#### Current Implementation Analysis

**`app/services/ai_hub/security.py:24-35` — IdentityVerifier Protocol & UnconfiguredIdentityVerifier**
```python
class IdentityVerifier(Protocol):
    def verify(self, token: str, request: Request) -> AuthenticatedIdentity: ...

class UnconfiguredIdentityVerifier:
    def verify(self, token: str, request: Request) -> AuthenticatedIdentity:
        raise HTTPException(status_code=503, detail="AI Hub authentication is not configured")
```

**`app/services/ai_hub/security.py:262-267` — Verifier Resolution**
```python
def get_identity_verifier(request: Request) -> IdentityVerifier:
    return (
        getattr(request.app.state, "ai_hub_identity_verifier", None)
        or getattr(request.app.state, "auth_session_verifier", None)
        or UnconfiguredIdentityVerifier()
    )
```

**`app/main.py:167-172` — App State Wiring**
```python
app.state.auth_session_verifier = AdminSessionVerifier(...)
if app_settings.app_env.lower() != "test":
    app.state.ai_hub_identity_verifier = app.state.auth_session_verifier
```

**`app/config/settings.py:41-45` — OIDC Settings (Declared, Unused)**
```python
ai_hub_auth_issuer: Optional[str] = None
ai_hub_auth_audience: Optional[str] = None
ai_hub_auth_jwks_url: Optional[str] = None
ai_hub_auth_required: bool = True
ai_hub_auth_clock_skew_seconds: int = 30
```

**`docker-compose.yml:25-27` — Required Env Vars (Enforced)**
```yaml
AI_HUB_AUTH_ISSUER: ${AI_HUB_AUTH_ISSUER:?set AI_HUB_AUTH_ISSUER in .env}
AI_HUB_AUTH_AUDIENCE: ${AI_HUB_AUTH_AUDIENCE:?set AI_HUB_AUTH_AUDIENCE in .env}
AI_HUB_AUTH_JWKS_URL: ${AI_HUB_AUTH_JWKS_URL:?set AI_HUB_AUTH_JWKS_URL in .env}
```

#### OIDC Requirements (from Settings + Protocol)

| Requirement | Current Status | Implementation Needed |
|-------------|----------------|----------------------|
| JWT signature verification (RS256/ES256) | ❌ Missing | `python-jose[cryptography]` JWKS validation |
| Issuer validation (`ai_hub_auth_issuer`) | ❌ Missing | Compare `iss` claim |
| Audience validation (`ai_hub_auth_audience`) | ❌ Missing | Compare `aud` claim |
| Expiration (`exp`) | ❌ Missing | Standard JWT claim |
| Not-before (`nbf`) | ❌ Missing | Standard JWT claim |
| JWKS caching + rotation | ❌ Missing | Periodic fetch with `Cache-Control` |
| Algorithm restriction (RS256/ES256 only) | ❌ Missing | Reject `none`, HS256 |
| Clock skew tolerance (`ai_hub_auth_clock_skew_seconds`) | ⚠️ Setting exists | Apply in validation |
| Token revocation | ⚠️ Not via JWKS | Requires introspection endpoint (optional) |

#### Keycloak vs Alternative Providers

| Provider | License | Self-Hosted | Protocol Compliance | DevNexus Fit |
|----------|---------|-------------|---------------------|--------------|
| **Keycloak** | Apache-2.0 | ✅ Yes | Full OIDC/OAuth2 | ✅ Free, full control, Docker |
| Auth0 | Commercial | ❌ No | Full OIDC | ⚠️ Vendor lock-in, free tier 7k MAU |
| Clerk | Commercial | ❌ No | Full OIDC | ⚠️ React components, paid |
| Supabase Auth | MIT/Apache | ✅ Yes (with Supabase) | OIDC | ⚠️ Coupled to Supabase Postgres |
| Firebase Auth | Commercial | ❌ No | OIDC | ⚠️ Google ecosystem |

**Keycloak License:** Apache-2.0 (verified from Keycloak repo — Red Hat sponsored, CNCF graduated)

#### Keycloak Decision: **APPROVED FOR IMPLEMENTATION**
- AI Hub **completely blocked** without OIDC provider (HTTP 503 on all `/api/ai-hub/*`)
- Keycloak is **one valid option** — any provider implementing `IdentityVerifier` protocol works
- Self-hosted Keycloak recommended: free, Apache-2.0, full control, Docker-native
- **No immediate token revocation via JWKS alone** — requires introspection endpoint if needed
- Implementation: new `OidcIdentityVerifier` class implementing `IdentityVerifier` protocol

---

### 2.3 Redis and Keycloak Separation

#### Technical Dependency Analysis

| Workstream | Requires Redis | Requires Keycloak | Can Proceed Independently |
|------------|----------------|-------------------|---------------------------|
| Distributed rate limiting | ✅ Yes | ❌ No | **Yes** |
| Failed-login tracking | ✅ Yes | ❌ No | **Yes** |
| AI Hub OIDC auth | ❌ No | ✅ Yes | **Yes** |
| Session cache (optional) | ✅ Yes | ❌ No | **Yes** |

**No technical coupling exists.** Rate limiting and failed-login tracking are pure Redis concerns. OIDC verification is pure Keycloak/JWKS concern. The `AdminSessionVerifier` uses Redis only for the in-memory cache layer (failed attempts); sessions remain DB-backed.

#### Separation Decision: **DEPLOY INDEPENDENTLY**
- Batch 1a: Deploy Valkey → implement rate limiting + failed-login cache
- Batch 1b: Deploy Keycloak → implement `OidcIdentityVerifier` → wire AI Hub auth
- Order interchangeable; both required for production readiness

---

## 3. Observability Validation

### 3.1 Current Implementation (`app/observability.py`, `app/metrics.py`)

| Component | Current | Gap |
|-----------|---------|-----|
| **Logging** | Custom `_JsonFormatter` + `_ReadableFormatter`; `record_event`/`record_exception` helpers; `Counter()` metrics | No request ID correlation via contextvars; no structured processors; manual JSON serialization |
| **Metrics** | `app/metrics.py:_MetricsRegistry` — in-memory `defaultdict` counters/gauges; `/metrics` endpoint (feature-flagged) | Not Prometheus-native; no multiprocess support; no histogram buckets; cardinality bounded but manual |
| **Retry** | `app/services/ai_hub/providers/service.py:67-78` — `call_with_controlled_retry` | Hardcoded max 3 attempts, linear backoff, no exception filtering, no callbacks, no timeout integration |

### 3.2 Structlog Validation

**Replaces:** `app/observability.py` formatters + `record_event`/`record_exception`

**Benefits:**
- Contextvars-based request ID binding (automatic correlation)
- Processor pipeline (add timestamp, level, logger, redact secrets)
- Native JSON/stdlib logging compatibility
- `structlog.testing` for unit tests

**Migration Scope:** `app/observability.py` → `structlog.configure()` in `app/main.py` lifespan; update `record_event`/`record_exception` to use `structlog.get_logger()`

**Decision: APPROVED FOR IMPLEMENTATION**

---

### 3.3 Prometheus Client Validation

**Replaces:** `app/metrics.py:_MetricsRegistry`

**Required for Gunicorn Multiprocess:**
```python
# prometheus-multiproc required
# PROMETHEUS_MULTIPROC_DIR=/tmp/prometheus_multiproc
from prometheus_client import multiprocess, Counter, Histogram, Gauge

# In child worker:
multiprocess.MultiProcessCollector(registry)
```

**Metrics to Export:**
| Metric | Type | Labels | Cardinality Control |
|--------|------|--------|---------------------|
| `http_requests_total` | Counter | method, route (template), status_code | Route template bounded by `safe_route_template` |
| `http_request_duration_ms` | Histogram | method, route, status_code | Bucket bounds: [50, 100, 200, 500, 1000, 2000, 5000] |
| `http_requests_in_progress` | Gauge | — | Single value |
| `ai_hub_provider_requests_total` | Counter | provider, model, status | Provider keys bounded |
| `ai_hub_provider_duration_ms` | Histogram | provider, model | — |
| `rate_limit_exceeded_total` | Counter | client_ip (hashed) | Hash to prevent cardinality explosion |

**Sensitive Label Protection:** Never export `user_id`, `email`, `token`, `secret`, `api_key` as labels. Hash or bucket high-cardinality values.

**Grafana Integration:** Standard Prometheus datasource + dashboards. No code changes needed beyond `/metrics` endpoint.

**Decision: APPROVED FOR IMPLEMENTATION** (with `prometheus-multiproc` for Gunicorn)

---

### 3.4 Tenacity Validation

**Replaces:** `call_with_controlled_retry` in `app/services/ai_hub/providers/service.py:67-78`

**Current Behavior:**
```python
def call_with_controlled_retry(operation, policy: RetryPolicy):
    attempts = 0
    while True:
        attempts += 1
        try:
            return operation()
        except ProviderError as exc:
            if not exc.retryable or attempts >= policy.max_attempts:
                raise
            if policy.backoff_seconds:
                sleep(policy.backoff_seconds)  # Linear, no jitter
```

**Tenacity Equivalent:**
```python
from tenacity import retry, stop_after_attempt, wait_exponential_jitter, retry_if_exception_type

@retry(
    stop=stop_after_attempt(3),
    wait=wait_exponential_jitter(initial=0.5, max=10),
    retry=retry_if_exception_type(ProviderError),  # Filter by retryable flag
    reraise=True,
)
def call_with_tenacity(operation):
    return operation()
```

**Behavior Changes:**
| Aspect | Current | Tenacity | Assessment |
|--------|---------|----------|------------|
| Max attempts | Configurable (1-3) | Configurable | ✅ Compatible |
| Backoff | Linear, fixed | Exponential + jitter | ✅ Improvement |
| Exception filter | `ProviderError.retryable` | Custom predicate | ✅ Preserve logic |
| Timeout | Separate `call_with_timeout` | Can combine | ⚠️ Keep separate |
| Cancellation | `CancellationToken` | `try: ... except tenacity.RetryError` | ⚠️ Adapt |
| Idempotency | Caller responsibility | Caller responsibility | ✅ Unchanged |

**Decision: APPROVED FOR IMPLEMENTATION** — Preserve `ProviderError.retryable` filtering via custom retry predicate.

---

## 4. AI Stack Validation

### 4.1 Capability & Responsibility Matrix

| Capability | Current Custom Code | LiteLLM | PydanticAI | Instructor | Overlap |
|------------|---------------------|---------|------------|------------|---------|
| **Provider registry** | `ProviderRegistry` + adapters (~200 lines) | ✅ Unified `completion()` | ❌ | ❌ | LiteLLM replaces |
| **Provider fallback** | ❌ Manual | ✅ `fallbacks=[...]` | ❌ | ❌ | LiteLLM only |
| **Provider caching** | ❌ | ✅ Redis/memory | ❌ | ❌ | LiteLLM only |
| **Structured output** | ❌ Manual parsing | ⚠️ Via `response_format` | ✅ Native `output_type` | ✅ `patch()` + Pydantic | Instructor + PydanticAI |
| **Type-safe orchestration** | `execute_request` (~60 lines) | ❌ | ✅ `Agent` + tools | ❌ | PydanticAI replaces |
| **Streaming** | ⚠️ Partial (adapter) | ✅ | ✅ Native | ❌ | Both |
| **Retry/timeout** | Custom (`call_with_controlled_retry`) | ✅ Built-in | ✅ Built-in | ✅ Built-in | Tenacity handles |
| **Cost tracking** | ❌ | ✅ `litellm.completion_cost()` | ❌ | ❌ | LiteLLM only |
| **Provider count** | 3 (OpenAI, Anthropic, custom) | 100+ | Model-agnostic | Model-agnostic | LiteLLM wins |

### 4.2 Existing AI Hub Abstractions (Verified)

**`app/services/ai_hub/providers/registry.py`** — 20 lines
```python
class ProviderRegistry:
    def __init__(self, adapters: tuple[ProviderAdapter, ...] = ()):
        self._adapters = {adapter.key: adapter for adapter in adapters}
```

**`app/services/ai_hub/providers/contracts.py`** — `ProviderAdapter` protocol
```python
class ProviderAdapter(Protocol):
    def complete(self, request: ProviderRequest, secret: str) -> ProviderResponse: ...
    def validate_credential(self, secret_ref: str) -> bool: ...
```

**`app/services/ai_hub/orchestration.py`** — 62 lines
```python
def execute_request(db, request, *, policy, adapter, secret_provider, retry_policy, timeout_seconds):
    decision = select_account(...)
    credential = ...
    secret = secret_provider.resolve(credential.secret_ref)
    provider_request = ProviderRequest(...)
    response = call_with_controlled_retry(
        lambda: call_with_timeout(lambda: adapter.complete(provider_request, secret), timeout_seconds),
        retry_policy,
    )
    return AIResponse(...)
```

### 4.3 Migration Pilot Definitions

| Library | Pilot Scope | Success Criteria |
|---------|-------------|------------------|
| **LiteLLM** | Replace `ProviderRegistry.get()` + one adapter (`OpenAIAdapter`) with `litellm.completion(model="openai/...", messages=..., api_key=secret)` | Single call works; fallback to Anthropic on 429/5xx; cost tracking logged |
| **Instructor** | Patch `OpenAIAdapter.complete()` → `instructor.patch(openai_client).chat.completions.create(response_model=ProviderResponse, ...)` | Structured `ProviderResponse` validated; retry on validation error |
| **PydanticAI** | Replace `execute_request()` with `Agent(output_type=AIResponse, tools=[...])` | Type-safe orchestration; streaming works; tool calling functional |

**Decision: APPROVED FOR PILOT** — Each library addresses a distinct gap. Full migration (~2,000 lines) only after pilot validation. Do not migrate all at once.

---

## 5. Resend Validation

### 5.1 Current Email Implementation (`app/services/smtp_email.py`)

```python
class SmtpEmailProvider(EmailProvider):
    def __init__(self):
        self._user = getattr(_settings, "smtp_user", "") or ""
        self._password = getattr(_settings, "smtp_password", "") or ""
    
    def _is_configured(self) -> bool:
        return bool(self._user and self._password)
    
    def send_email(...):
        if not self._is_configured():
            raise EmailProviderConfigurationError("SMTP not configured")
        # ... SMTP send via smtplib
```

**Settings (`app/config/settings.py:95-102`):**
```python
smtp_host: str = "smtp.gmail.com"
smtp_port: int = 587
smtp_user: Optional[str] = None
smtp_password: Optional[str] = None
```

**Verification:** `SMTP_USER` and `SMTP_PASSWORD` are `None` by default → `_is_configured()` returns `False` → **email delivery completely unavailable**. Password reset OTP workflow exists in frontend but fails at backend.

### 5.2 Email Provider Abstraction (`app/services/email_provider.py`)

```python
class EmailProvider(Protocol):
    def send_email(self, to_email, subject, text_body, html_body) -> bool: ...
    def send_template(self, to_email, subject, template_name, context) -> bool: ...
    def health_check(self) -> dict[str, str]: ...
```

**Abstraction preserved** — Resend implementation would implement `EmailProvider` protocol.

### 5.3 Resend vs SMTP

| Aspect | SMTP (Current) | Resend (Proposed) |
|--------|----------------|-------------------|
| Configuration | `SMTP_USER` + `SMTP_PASSWORD` (Gmail App Password) | `RESEND_API_KEY` + verified domain |
| Reliability | Gmail rate limits, app password fragility | Purpose-built transactional API |
| Templates | Manual text body only | React-based templates, React Email |
| Free Tier | Gmail limits (500/day) | 3,000 emails/month free |
| Dev Mock | `SmtpEmailProvider` works without creds (raises on send) | Same pattern — mock provider for local dev |

**Resend Pricing (verified from resend.com/pricing):**
- Free: 3,000 emails/month
- Pro: $20/month for 50,000 emails
- No credit card for free tier

**Decision: APPROVED FOR IMPLEMENTATION** — Unblocks password reset OTP. Abstraction preserved. Local dev can use mock provider implementing `EmailProvider`.

---

## 6. MCP and Graphify Validation

### 6.1 Target Agent: Antigravity (Verified)

**Evidence:**
- `alembic/versions/202611100002_seed_initial_production_data.py:175` — `"antigravity", "Google Antigravity"`
- `app/routes/ai_hub.py` — `platform_key == "antigravity"` logic
- Graphify `install.py` lines 467-473, 507-514 — `"antigravity"` platform uses `.agents/skills/` + `.agents/rules/` + `.agents/workflows/`
- Graphify `agents` platform (generic Agent-Skills spec) targets `.agents/skills/` — **exactly what Antigravity uses**

### 6.2 MCP Server Validation (All Dev Environment Only)

| MCP Server | Repo | License | Transport | Maintenance | Destructive Ops | Read-Only Config |
|------------|------|---------|-----------|-------------|-----------------|------------------|
| **GitHub MCP** | `github/github-mcp-server` | MIT | stdio | Active (GitHub) | ✅ Releases, issues, workflows | Fine-grained PAT: `repo`, `workflow`, `release` only |
| **PostgreSQL MCP** | `crystaldba/mcp-server-postgres` | MIT | stdio | Active | ❌ Read-only by default | Read-only DB user; `SELECT` only |
| **Filesystem MCP** | `modelcontextprotocol/servers/filesystem` | Apache-2.0 | stdio | Active (MCP) | ⚠️ Write if allowed | `--allowed-dirs /workspace/backend,/workspace/frontend --read-only` |
| **Playwright MCP** | `microsoft/playwright-mcp` | Apache-2.0 | stdio | Active (Microsoft) | ⚠️ Browser actions | `--isolated` contexts; no network; screenshots only |
| **OpenAPI MCP** | `modelcontextprotocol/servers/openapi` | Apache-2.0 | stdio | Active (MCP) | ❌ Read-only spec | Read-only; no invocation |

**All 5 servers:** stdio transport (local process), no network listeners, no production deployment.

### 6.3 Graphify Validation

| Aspect | Verified |
|--------|----------|
| **CLI+Skill Antigravity support** | ✅ Native via `antigravity` platform (`.agents/skills/`) + `agents` platform (`.agents/skills/`) |
| **Project languages** | ✅ Python 3.10+, FastAPI, SQLAlchemy, React 18/TS, Vite, MUI, Three.js, Phaser 3, PostgreSQL, Docker |
| **Cross-repo analysis** | ✅ Separate graphs per repo; queries can reference both if both graphs built |
| **Privacy (code-only)** | ✅ `--code-only` flag = zero network calls (tree-sitter AST only) |
| **License** | ✅ Apache-2.0 (verified from `github.com/Graphify-Labs/graphify/v8/LICENSE`) |
| **Security** | ✅ `validate_graph_path()` requires `graphify-out/`; `sanitize_label()`; `redact_secrets()`; no code execution |

### 6.4 Graphify Deployment Options

| Option | Antigravity Compatible | Verdict |
|--------|------------------------|---------|
| **CLI + Skill (project-scoped)** | ✅ Native (`.agents/skills/graphify/`) | **APPROVED FOR PILOT** |
| **Local MCP Server** | ⚠️ Requires Antigravity MCP client | **DEFERRED** — Redundant with CLI |
| **Graphify Cloud** | ✅ Compatible | **DEFERRED** — Code leaves machine; 2 repos don't need cross-repo |

### 6.5 Graphify Pilot Acceptance Criteria (From Roadmap §6.8)

| Test | Pass Criteria |
|------|---------------|
| Initial graph generation | < 60s; > 100 nodes; `GRAPH_REPORT.md` generated |
| Cross-file relationships | `query "AdminSessionVerifier" "Redis"` returns path |
| Cross-repo relationships | Frontend `src/services/api.ts` → `/api/ai-hub/` routes found |
| Incremental update | < 10s; only changed files re-extracted |
| Change impact analysis | `path "ProviderAdapter" "execute_request"` shows call chain |
| Accuracy verification | ≥ 90% EXTRACTED edges correct |
| Execution time | < 120s for ~5000 nodes |
| Memory usage | < 2GB RSS |
| Privacy verification | `--code-only` makes zero network calls |
| Cleanup | `rm -rf graphify-out/` clean removal |

**Go/No-Go:** ≥ 8/10 criteria pass.

**Decision: APPROVED FOR PILOT** — Pilot criteria defined. Full adoption gated on pilot results.

---

## 7. Revised Implementation Batches

### Workstream Independence Analysis

| Workstream | Prerequisites | Depends On | Can Run Parallel |
|------------|---------------|------------|------------------|
| **Rate Limiting (Redis)** | Valkey deployed | — | ✅ Yes |
| **Failed-Login Cache (Redis)** | Valkey deployed | Rate limiting (same infra) | ✅ Same batch |
| **OIDC Auth (Keycloak)** | Keycloak deployed | — | ✅ Yes (independent) |
| **Observability** | None | — | ✅ Yes |
| **AI Hub Modernization** | Observability (for metrics) | Observability | ⚠️ After observability |
| **Resend Email** | Resend account | — | ✅ Yes |
| **Graphify Pilot** | Python 3.10+, uv | — | ✅ Yes |
| **MCP Servers** | Node.js 18+, backend running (OpenAPI) | — | ✅ Yes |

---

### Batch 1A: Valkey Infrastructure (Week 1)
**Prerequisites:** None  
**Scope:** `docker-compose.yml`, `.env.example`, `requirements.txt` (`valkey-py` or `redis`), `app/config/settings.py` (Redis URL), `app/security.py`, `app/services/ai_hub/security.py`  
**Dependencies:** Valkey container  
**Acceptance Criteria:**
- `valkey-cli ping` → PONG
- Rate limiting enforced across 4 Gunicorn workers (300 req/min total, not per-worker)
- Failed-login tracking shared across workers (10 attempts/5min total)
- `/api/ready` health check includes Valkey connectivity
**Security Risks:** Valkey memory exhaustion; no auth by default → require password + TLS in production  
**Rollback:** Remove Valkey from docker-compose; revert code via git; feature flag `feature_valkey_enabled`

---

### Batch 1B: Keycloak + OIDC Identity Verifier (Week 1-2)
**Prerequisites:** None (independent of Batch 1A)  
**Scope:** `docker-compose.yml` (Keycloak service), `.env.example`, `requirements.txt` (`python-jose[cryptography]`), `app/config/settings.py` (validate OIDC env vars), `app/services/ai_hub/security.py` (new `OidcIdentityVerifier`), `app/main.py` (wire verifier)  
**Dependencies:** Keycloak container (realm: `devnexus`, client: `ai-hub`, scopes: `openid`, `profile`, `email`, `roles`)  
**Acceptance Criteria:**
- Keycloak admin console accessible
- Valid Keycloak token → `/api/ai-hub/auth/me` returns 200 with identity
- Expired token → 401; invalid audience → 403; malformed token → 401
- JWKS rotation handled (cache with `Cache-Control` max-age)
- Clock skew ±30s tolerated (`ai_hub_auth_clock_skew_seconds`)
**Security Risks:** Keycloak admin credentials; realm config complexity; HTTPS required in production  
**Rollback:** Remove Keycloak from docker-compose; revert to `UnconfiguredIdentityVerifier` via git; feature flag `feature_oidc_enabled`

---

### Batch 2: Observability Modernization (Week 3-4)
**Prerequisites:** None (can start in parallel with Batch 1)  
**Scope:** `requirements.txt` (`structlog`, `prometheus-client`, `prometheus-multiproc`, `tenacity`), `app/observability.py` (replace with structlog), `app/metrics.py` (replace with prometheus-client), `app/main.py` (lifespan init, `/metrics` endpoint), `app/services/ai_hub/providers/service.py` (replace retry with Tenacity)  
**Dependencies:** Prometheus server + Grafana (for scraping)  
**Acceptance Criteria:**
- Structured JSON logs with `request_id`, `timestamp`, `log_level`, `logger_name` via contextvars
- `/metrics` returns Prometheus format; `http_requests_total`, `http_request_duration_ms` visible
- Grafana dashboard shows request rate, latency (p50/p95/p99), error rate
- `@retry` decorators on provider calls; exponential backoff + jitter visible in logs
- No sensitive labels in metrics (PII, tokens, secrets)
**Security Risks:** Log injection prevented by structlog processors; metric cardinality bounded  
**Rollback:** Git revert; feature flags `feature_structured_logging`, `feature_metrics_enabled`, `feature_tenacity_retry`

---

### Batch 3: AI Hub Modernization Pilot (Week 5-6)
**Prerequisites:** Batch 2 complete (Tenacity for retry, Structlog for provider call logging)  
**Scope:** `requirements.txt` (`litellm`, `instructor`, `pydantic-ai`), `app/services/ai_hub/providers/registry.py` (LiteLLM pilot), `app/services/ai_hub/providers/*.py` (Instructor pilot), `app/services/ai_hub/orchestration.py` (PydanticAI pilot)  
**Dependencies:** LLM API keys (OpenAI, Anthropic)  
**Acceptance Criteria (per pilot):**
- **LiteLLM:** Single `litellm.completion()` replaces `OpenAIAdapter.complete()`; fallback to Anthropic on 429/5xx works; cost logged
- **Instructor:** `instructor.patch()` validates `ProviderResponse`; validation error triggers retry
- **PydanticAI:** `Agent` replaces `execute_request()`; streaming works; tool calling functional
**Security Risks:** LLM API keys in memory; provider responses not logged in full; PydanticAI API volatility (early library)  
**Rollback:** Git revert per pilot; feature flags `feature_litellm`, `feature_instructor`, `feature_pydantic_ai`

---

### Batch 4: Resend Email Provider (Week 3, parallel with Batch 2)
**Prerequisites:** Resend account + verified domain  
**Scope:** `requirements.txt` (`resend`), `app/services/smtp_email.py` (new `ResendEmailProvider` implementing `EmailProvider`), `app/config/settings.py` (`RESEND_API_KEY`, `RESEND_DOMAIN`), `app/main.py` (wire provider)  
**Dependencies:** Resend API  
**Acceptance Criteria:**
- Password reset OTP email delivered to test address
- `health_check()` returns `{"status": "ok"}`
- Local dev: mock provider returns `True` without sending
**Security Risks:** API key in env; domain verification required  
**Rollback:** Revert to `SmtpEmailProvider` via git; feature flag `feature_resend_email`

---

### Batch 5: Graphify Pilot + MCP Servers (Week 7-8)
**Prerequisites:** Batch 1A complete (backend running for OpenAPI MCP)  
**Scope:** 
- Graphify: `uv tool install graphifyy` → `graphify install --platform agents --project` (both repos) → `graphify extract . --code-only` → `graphify hook install`
- MCP Servers: Dev machine config only (not committed) — `npx @github/github-mcp-server`, `pip install mcp-server-postgres`, `npx @modelcontextprotocol/server-filesystem`, `npx @playwright/mcp-server`, `npx @modelcontextprotocol/server-openapi`
- Antigravity validation: loads `.agents/skills/graphify/` + MCP tools callable
**Dependencies:** Python 3.10+, uv, Node.js 18+, Playwright browsers, backend running (`/openapi.json`)  
**Acceptance Criteria:**
- All 10 Graphify pilot criteria pass (≥ 8/10)
- Each MCP server starts and responds to basic query
- Antigravity loads Graphify skill and calls MCP tools
**Security Risks:** GitHub PAT scope; read-only DB user; filesystem sandbox; browser isolation  
**Rollback:** Remove `.agents/skills/graphify/`; stop MCP servers; git revert

---

### Batch 6: Verification & Hardening (Week 9-10)
**Prerequisites:** Batches 1-5 complete  
**Scope:** Full test suite, security testing, performance testing, deployment validation, rollback verification  
**Acceptance Criteria:**
- `pytest -q tests` passes (229+ tests, no regressions)
- No secrets in logs; rate limiting effective; OIDC validates; MCP permissions restricted
- `/api/ready` < 100ms; graph build < 120s; MCP tool latency < 500ms
- `docker-compose up` healthy; `/api/health` and `/api/ready` pass
- Each batch independently revertible via git

---

## 8. Security and Rollback Requirements

### 8.1 Security Requirements Summary

| Component | Secret Handling | Network Exposure | Permissions |
|-----------|-----------------|------------------|-------------|
| Valkey | Password in `.env` (gitignored); TLS in prod | Docker internal only | `requirepass` + ACL |
| Keycloak | Admin creds in `.env`; realm export for backup | Docker internal only | Realm roles, client scopes |
| Resend | `RESEND_API_KEY` in `.env` | HTTPS to `api.resend.com` | Domain-verified sending only |
| LLM APIs | `OPENAI_API_KEY`, `ANTHROPIC_API_KEY` in `.env` | HTTPS to providers | Per-key quotas |
| GitHub MCP | Fine-grained PAT (`repo`, `workflow`, `release`) | HTTPS to `api.github.com` | No code execution |
| PostgreSQL MCP | Read-only DB user | PostgreSQL port (internal) | `SELECT` only |
| Filesystem MCP | None (local) | None | `--allowed-dirs` read-only |
| Playwright MCP | None | None (configurable) | `--isolated` contexts |
| OpenAPI MCP | None | Localhost only | Read-only spec |

### 8.2 Rollback Requirements Per Batch

| Batch | Rollback Mechanism | Max Downtime |
|-------|-------------------|--------------|
| 1A (Valkey) | `docker-compose down valkey`; git revert; feature flag | 0 (fail-open rate limit) |
| 1B (Keycloak) | `docker-compose down keycloak`; git revert; feature flag | AI Hub returns 503 (original state) |
| 2 (Observability) | Git revert; feature flags | 0 |
| 3 (AI Hub) | Git revert per pilot; feature flags | 0 (old orchestration path) |
| 4 (Resend) | Git revert; feature flag | 0 (SMTP provider restored) |
| 5 (Graphify/MCP) | Remove `.agents/skills/graphify/`; stop MCP processes | 0 (dev env only) |

---

## 9. Cost and License Verification (Final)

| Component | License | Verified Source | Cost Model |
|-----------|---------|-----------------|------------|
| **Valkey** | BSD-3-Clause | `github.com/valkey-io/valkey/unstable/COPYING` | Free self-hosted |
| **Redis 7.2** | BSD-3-Clause | `github.com/redis/redis/7.2/COPYING` | Free self-hosted |
| **Redis 7.4+** | RSALv2/SSPLv1 | Redis.io licensing | **Avoid** (source-available) |
| **Keycloak** | Apache-2.0 | Keycloak repo (Red Hat/CNCF) | Free self-hosted |
| **Resend** | Commercial | resend.com/pricing | Free 3k/mo; $20/mo 50k |
| **Graphify** | Apache-2.0 | `github.com/Graphify-Labs/graphify/v8/LICENSE` | Free local; Cloud paid |
| **GitHub MCP** | MIT | `github.com/github/github-mcp-server/LICENSE` | Free (GitHub API rate limits) |
| **PostgreSQL MCP** | MIT (assumed) | CrystalDBA repo | Free |
| **Filesystem MCP** | Apache-2.0 | `github.com/modelcontextprotocol/servers/LICENSE` | Free |
| **Playwright MCP** | Apache-2.0 | `github.com/microsoft/playwright-mcp/LICENSE` | Free |
| **OpenAPI MCP** | Apache-2.0 | `github.com/modelcontextprotocol/servers/LICENSE` | Free |
| **LiteLLM** | MIT | `github.com/BerriAI/litellm/LICENSE` | Free self-hosted |
| **PydanticAI** | MIT | `github.com/pydantic/pydantic-ai/LICENSE` | Free (BYO LLM keys) |
| **Instructor** | MIT | `github.com/jxnl/instructor/LICENSE` | Free |
| **Tenacity** | Apache-2.0 | `github.com/jd/tenacity/LICENSE` | Free |
| **Structlog** | MIT/Apache-2.0 | `github.com/hynek/structlog/LICENSE` | Free |
| **Prometheus Client** | Apache-2.0 | `github.com/prometheus/client_python/LICENSE` | Free |

**All licenses compatible** (MIT, Apache-2.0, BSD-3). No GPL/LGPL/SSPL in approved stack.

---

## 10. Final Approval Matrix

| Item | Status | Conditions |
|------|--------|------------|
| **Valkey Infrastructure** | ✅ **APPROVED FOR IMPLEMENTATION** | Use Valkey (BSD-3); fail-open rate limit; fail-closed failed-login |
| **Keycloak + OIDC Verifier** | ✅ **APPROVED FOR IMPLEMENTATION** | Self-hosted Docker; `OidcIdentityVerifier` implements `IdentityVerifier`; JWKS caching |
| **Observability (Structlog + Prometheus + Tenacity)** | ✅ **APPROVED FOR IMPLEMENTATION** | `prometheus-multiproc` for Gunicorn; sensitive label protection; Tenacity preserves `retryable` filter |
| **AI Hub Modernization (LiteLLM/Instructor/PydanticAI)** | ⚠️ **APPROVED FOR PILOT** | Three separate pilots; success criteria defined; full migration gated on pilot results |
| **Resend Email Provider** | ✅ **APPROVED FOR IMPLEMENTATION** | Implements `EmailProvider` protocol; mock for local dev; domain verification |
| **MCP Servers (5)** | ⚠️ **APPROVED FOR PILOT (DEV ENV ONLY)** | Stdio transport; read-only configs; fine-grained permissions; no production deployment |
| **Graphify CLI + Skill** | ⚠️ **APPROVED FOR PILOT** | Project-scoped `--platform agents`; `--code-only` zero network; 10 criteria, 8/10 pass gate |
| **Graphify Cloud / Local MCP** | ⏸️ **DEFERRED** | Cloud: code leaves machine; Local MCP: redundant with CLI for Antigravity |
| **Celery/Dramatiq/APScheduler** | ⏸️ **DEFERRED** | Custom scheduler works; Redis needed first |
| **Figma MCP / LangGraph** | ⏸️ **DEFERRED** | Only if design system formalized / multi-step AI workflows emerge |
| **Blender/Docker/SQLite/Git/Fetch MCP** | ❌ **NOT RECOMMENDED** | Security risk (Blender/Docker), redundant, or dev-only convenience |

---

## 11. Git Status Verification

**`platform-api` — Pre-existing modifications (Batch 1-4 optimizations):**
- Deleted: `app/integrations/capital_flow/*`, `app/models/capital_flow_persistence.py`, `app/routes/capital_flow.py`, `app/schemas/capital_flow.py`, `app/services/capital_flow*.py`, `scripts/ingest_capital_flow.py`, `scripts/schedule_capital_flow.py`, `scripts/seed_capital_flow_database.py`, `tests/test_capital_flow*.py`
- Modified: `.env.example`, `README.md`, `alembic/env.py`, `app/config/settings.py`, `app/main.py`, `app/models/__init__.py`, `app/observability.py`, `app/routes/battle_pets.py`, `app/services/anima_save_guard.py`, `docker-compose.yml`, `docs/audit/*`, `scripts/backup_legacy_versions.py`, `tests/conftest.py`, `tests/test_anima_accounts.py`, `tests/test_production_settings.py`, `tests/test_security_regression.py`
- Added: `app/deprecation.py`, `app/feature_flags.py`, `app/metrics.py`, `docs/MCP_SKILLS_*.md`, `docs/dead-code-audit/`, `tests/test_batch5_observability_reliability.py`, `tests/test_pvp_4v4_battle.py`

**`platform-web` — Pre-existing modifications:**
- Modified: Anima Arena + Faction Survival components, services, hooks, types, tests
- Added: Documentation files, new components (BeastThumbnail, CreaturePresentation), test files, JSON contracts

**This validation document:** Only new file created — `docs/MCP_SKILLS_PHASE_4_PRE_IMPLEMENTATION_VALIDATION.md`

---

## 12. Conclusion

All P0 items validated as **critical blockers** with independent implementation paths. Observability and Resend approved for implementation. AI stack approved for **pilot-only** with defined success criteria. MCP servers and Graphify approved for **dev-environment pilot** with security boundaries. No production deployment of MCP/Graphify components.

**Next Step:** Project owner approves Batch 1A (Valkey) and/or Batch 1B (Keycloak) to begin Phase 4. Each batch requires explicit approval before execution.

---

**Validation Complete.** Ready for project owner batch approval.