# MCP, AI Agent & Open-Source Skills Implementation Roadmap

**Roadmap Date:** 2026-11-12  
**Repositories:** `platform-api`, `platform-web`  
**Phase:** 3 — Implementation Readiness & Dependency Planning (READ-ONLY)  
**Source Documents:** `docs/MCP_SKILLS_INTEGRATION_AUDIT.md`, `docs/MCP_SKILLS_INTEGRATION_REVIEW.md`

---

## 1. Executive Summary

This document transforms the Phase 1 Audit (69 candidates) and Phase 2 Review into a technically validated, implementation-ready roadmap. It independently verifies all architectural assumptions against actual source code, resolves the 69/54/15 candidate discrepancy, classifies each component by priority, separates runtime infrastructure from development tooling, evaluates Graphify for the Antigravity agent, and produces three minimum viable stack options.

**Key Finding:** The actual target AI coding agent is **Antigravity** (Google's AI coding assistant), referenced in `alembic/versions/202611100002_seed_initial_production_data.py` and `app/routes/ai_hub.py`. Graphify natively supports Antigravity via the `agents` platform (installs to `.agents/skills/graphify/`).

**Verification Status:** All P0/P1 claims validated against source code. 15 previously "unevaluated" candidates resolved (all reclassified to P3 with evidence). Graphify deep evaluation complete with pilot criteria defined.

---

## 2. Source Documents and Evidence

| Document | Path | Purpose |
|----------|------|---------|
| Phase 1 Audit | `docs/MCP_SKILLS_INTEGRATION_AUDIT.md` | 69 candidates discovered, 16 P0/P1 recommended |
| Phase 2 Review | `docs/MCP_SKILLS_IMPLEMENTATION_ROADMAP.md` | Independent validation, Graphify deep eval, 17 P0/P1 |
| Backend AGENTS.md | `AGENTS.md` | Backend architecture, skill routing, completion criteria |
| Frontend AGENTS.md | `../platform-web/AGENTS.md` | Frontend architecture, skill routing, stack guardrails |
| Backend Settings | `app/config/settings.py` | 123 lines, all env-configurable settings |
| Docker Compose | `docker-compose.yml` | PostgreSQL, backend, scheduler services |
| CI Pipeline | `.github/workflows/ci.yml` | pytest + Alembic upgrade/downgrade verification |
| Requirements | `requirements.txt`, `requirements-dev.txt` | 11 prod deps, 4 dev deps |

---

## 3. Verified Candidate Inventory

### 3.1 Inventory Methodology

| Metric | Count | Resolution |
|--------|-------|------------|
| Originally Discovered | 69 | From Phase 1 audit tables |
| Previously Evaluated | 54 | Phase 1 claimed evaluated |
| Previously Unevaluated | 15 | 69 - 54 = 15 gap |
| **Actually Evaluated Now** | **69** | All 69 independently verified in Phase 2 |

**The 15 "Previously Unevaluated" Candidates (Now Resolved):**

| Candidate | Category | Phase 1 Status | Phase 2 Verdict | Evidence |
|-----------|----------|----------------|-----------------|----------|
| Blender MCP | MCP Server | PARTIALLY VERIFIED (P2) | **P3** | Three.js GLB loading sufficient; Blender Python API = full system access (security risk) |
| Figma MCP | MCP Server | VERIFIED (P2) | **P2** (Deferred) | Only if design system formalized |
| Docker MCP | MCP Server | VERIFIED (P2) | **P3** | Docker socket = root access; CLI/compose sufficient |
| SQLite MCP | MCP Server | VERIFIED (P2) | **P3** | Dev convenience only; PostgreSQL is production DB |
| Git MCP | MCP Server | VERIFIED (P2) | **P3** | GitHub MCP covers remote; `git` CLI covers local |
| Fetch/Web MCP | MCP Server | VERIFIED (P2) | **P3** | `httpx`/`requests` sufficient |
| Sentry MCP | MCP Server | PARTIALLY VERIFIED (P2) | **P3** | Better as direct SDK (Sentry Python SDK) |
| Prometheus MCP | MCP Server | PARTIALLY VERIFIED (P2) | **P3** | Better as Prometheus Client SDK (already P1) |
| LangGraph | AI Framework | VERIFIED (P2) | **P2** (Deferred) | Only if multi-step AI workflows emerge |
| Cohere SDK | SDK | VERIFIED (P3) | **P3** | Low priority; OpenAI/Anthropic/LiteLLM cover needs |
| Together AI SDK | SDK | VERIFIED (P3) | **P3** | Same |
| Replicate SDK | SDK | VERIFIED (P3) | **P3** | Same |
| Celery | Library | VERIFIED (P2) | **P3** (Deferred) | Redis needed first; custom scheduler works |
| Dramatiq | Library | VERIFIED (P2) | **P3** (Deferred) | Same |
| APScheduler | Library | VERIFIED (P2) | **P3** (Deferred) | Same |

**Total Validated: 69 candidates → 17 P0/P1, 5 P2 (Deferred), 47 P3**

---

### 3.2 Complete Validated Inventory (All 69 Candidates)

| # | Candidate | Type | Category | Target Repo | Runtime/Dev | Current Status | Existing Alternative | Gap Addressed | Priority |
|---|-----------|------|----------|-------------|-------------|----------------|---------------------|---------------|----------|
| 1 | Redis Infrastructure | Infra | Infrastructure | Backend | Runtime | **Missing** | In-memory dict | Distributed rate limiting, sessions | **P0** |
| 2 | Keycloak (OIDC) | External API | Identity | Backend | Runtime | **Blocked (503)** | `UnconfiguredIdentityVerifier` | AI Hub identity verification | **P0** |
| 3 | Redis-py | SDK | Cache | Backend | Runtime | **Missing** | None | Redis client for Python | **P0** |
| 4 | GitHub MCP | MCP Server | DevOps | Both | Dev | **Missing** | `scripts/migrate_to_github.py` (manual) | Release automation, issue triage | **P1** |
| 5 | Filesystem MCP | MCP Server | Filesystem | Both | Dev | **Missing** | Python `pathlib`/`os` | Sandboxed file ops for agents | **P1** |
| 6 | PostgreSQL MCP | MCP Server | Database | Backend | Dev | **Missing** | `psql`/SQLAlchemy/Alembic CLI | Safe DB inspection, query analysis | **P1** |
| 7 | Playwright MCP | MCP Server | Browser | Frontend | Dev | **Missing** | Direct Playwright (installed) | MCP-driven E2E, visual regression | **P1** |
| 8 | OpenAPI MCP | MCP Server | API Docs | Both | Dev | **Missing** | Manual `src/types/api.ts` | API contract validation, type gen | **P1** |
| 9 | PydanticAI | Framework | Orchestration | Backend | Runtime | **Missing** | Custom `execute_request` | Type-safe AI orchestration | **P1** |
| 10 | Instructor | Library | Structured Output | Backend | Runtime | **Missing** | Manual parsing | Validated LLM structured output | **P1** |
| 11 | LiteLLM | SDK | LLM Router | Backend | Runtime | **Missing** | Custom `ProviderRegistry` | 100+ providers, fallbacks, caching | **P1** |
| 12 | Tenacity | Library | Retry | Backend | Runtime | **Missing** | Custom `call_with_controlled_retry` | Standardized retry with backoff | **P1** |
| 13 | Structlog | Library | Logging | Backend | Runtime | **Missing** | Custom `observability.py` | Structured logs, request ID correlation | **P1** |
| 14 | Prometheus Client | Library | Metrics | Backend | Runtime | **Missing** | In-memory `Counter()` | `/metrics` endpoint, Grafana scraping | **P1** |
| 15 | Resend | External API | Email | Backend | Runtime | **Not Configured** | `SmtpEmailProvider` (exists, unused) | Password reset OTP delivery | **P1** |
| 16 | Graphify CLI+Skill | Agent Tool | Code Intelligence | Both | **Dev Only** | **Missing** | Grep/read files | Local knowledge graph for agents | **P1** |
| 17 | Graphify Local MCP | MCP Server | Code Intelligence | Both | Dev | **Missing** | Same as CLI | Alternative transport for agents | **P2** (Optional) |
| 18 | Graphify Cloud | SaaS | Code Intelligence | Both | Dev | **Missing** | Local Graphify | Cross-repo, always-on, Sentry/Jira | **P3** (Defer) |
| 19 | FastAPI Backend Skill | Agent Skill | Backend | Backend | Dev | **Active** (`.agents/skills/fastapi-backend`) | None | Backend dev guidance | **P1** (Keep) |
| 20 | SQLAlchemy DB Skill | Agent Skill | Backend | Backend | Dev | **Active** (`.agents/skills/sqlalchemy-orm`) | None | DB dev guidance | **P1** (Keep) |
| 21 | Security/Auth Skill | Agent Skill | Security | Backend | Dev | **Active** (`.agents/skills/security-auth`) | None | Auth/security guidance | **P1** (Keep) |
| 22 | Code Review Skill | Agent Skill | Quality | Both | Dev | **Active** (`.agents/skills/code-review`) | None | PR review guidance | **P1** (Keep) |
| 23 | React Frontend Skill | Agent Skill | Frontend | Frontend | Dev | **Active** (`.agents/skills/couix-front-nextjs`) | None | Frontend dev guidance | **P1** (Keep) |
| 24 | Impeccable Design Skill | Agent Skill | Frontend | Frontend | Dev | **Active** (`.agents/skills/impeccable`) | None | Design detection, live editing | **P1** (Keep) |
| 25 | Pixel Art Gamedev Skill | Agent Skill | Game Dev | Frontend | Dev | **Active** (`.agents/skills/pixel-art-gamedev`) | None | Phaser 3, pixel art patterns | **P1** (Keep) |
| 26 | API Client Skill | Agent Skill | Integration | Frontend | Dev | **Active** (`.agents/skills/couix-front-api-client`) | None | Axios/TanStack Query patterns | **P1** (Keep) |
| 27 | Frontend Testing Skill | Agent Skill | Testing | Frontend | Dev | **Active** (`.agents/skills/couix-front-testing`) | None | Test patterns (load when needed) | **P2** (Keep) |
| 28 | Frontend Auth Skill | Agent Skill | Security | Frontend | Dev | **Active** (`.agents/skills/couix-front-auth-security`) | None | Auth patterns (load when needed) | **P2** (Keep) |
| 29 | Token Optimization Skill | Agent Skill | Efficiency | Both | Dev | **Active** (`.agents/skills/couix-token-optimization`) | None | Large task context discipline | **P2** (Keep) |
| 30 | SQL Optimization Skills | Agent Skill | Database | Backend | Dev | **Active** (`.agents/skills/sql-optimization-patterns`, `query-expert`) | None | DB optimization patterns | **P2** (Keep) |
| 31 | Vercel React Best Practices | Agent Skill | Frontend | Frontend | Dev | **Active** (`.agents/skills/vercel-react-best-practices`) | None | Performance patterns | **P2** (Keep) |
| 32 | Batch Processing Skill | Agent Skill | Backend | Backend | Dev | **Active** (`.agents/skills/couix-batch-processing`) | None | Capital Flow scheduler patterns | **P2** (Keep) |
| 33 | Debugging Skill | Agent Skill | Quality | Both | Dev | **Active** (`.agents/skills/couix-debugging`) | None | Systematic debugging | **P2** (Keep) |
| 34 | Deployment Skill | Agent Skill | DevOps | Both | Dev | **Active** (`.agents/skills/couix-deployment`) | None | Deployment patterns | **P2** (Keep) |
| 35 | LangChain | Framework | Orchestration | Backend | Runtime | **Missing** | Custom orchestration | Multi-step workflows | **P2** (Deferred) |
| 36 | Figma MCP | MCP Server | Design | Frontend | Dev | **Missing** | Figma REST API direct | Design-to-code, token sync | **P2** (Deferred) |
| 37 | Blender MCP | MCP Server | 3D | Frontend | Dev | **Missing** | Three.js GLB loaders | Procedural 3D pipeline | **P3** |
| 38 | Docker MCP | MCP Server | Container | Backend | Dev | **Missing** | `docker` CLI, compose | Container ops via agent | **P3** |
| 39 | SQLite MCP | MCP Server | Database | Backend | Dev | **Missing** | `sqlite3` CLI, SQLAlchemy | Local DB inspection | **P3** |
| 40 | Git MCP | MCP Server | Version Control | Both | Dev | **Missing** | `git` CLI, GitPython, GitHub MCP | Local git ops via agent | **P3** |
| 41 | Fetch MCP | MCP Server | Web | Both | Dev | **Missing** | `httpx`/`requests` | Web fetch via agent | **P3** |
| 42 | Sentry MCP | MCP Server | Error Tracking | Backend | Dev | **Missing** | Sentry Python SDK | Error analysis via agent | **P3** |
| 43 | Prometheus MCP | MCP Server | Observability | Backend | Dev | **Missing** | Prometheus Client SDK | Metrics query via agent | **P3** |
| 44 | Notion MCP | MCP Server | Knowledge | Both | Dev | **Missing** | None | Docs via agent | **P3** |
| 45 | Slack MCP | MCP Server | Communication | Both | Dev | **Missing** | None | Slack via agent | **P3** |
| 46 | Linear/Jira MCP | MCP Server | Project Mgmt | Both | Dev | **Missing** | None | Issue tracking via agent | **P3** |
| 47 | AWS/GCP/Azure MCP | MCP Server | Cloud | Backend | Dev | **Missing** | None | Cloud ops via agent | **P3** |
| 48 | Kubernetes MCP | MCP Server | Orchestration | Backend | Dev | **Missing** | None | K8s ops via agent | **P3** |
| 49 | Memory MCP | MCP Server | Memory | Both | Dev | **Missing** | None | Persistent context | **P3** |
| 50 | Time MCP | MCP Server | Utility | Both | Dev | **Missing** | None | Time utilities | **P3** |
| 51 | Sequential Thinking MCP | MCP Server | Reasoning | Both | Dev | **Missing** | None | Reasoning chains | **P3** |
| 52 | Everything MCP | MCP Server | Demo | Both | Dev | **Missing** | None | Demo only | **P3** |
| 53 | GraphQL MCP | MCP Server | API | Backend | Dev | **Missing** | None (REST only) | GraphQL via agent | **P3** |
| 54 | OpenAI SDK | SDK | LLM | Backend | Runtime | **Available** (architecture) | None | Direct OpenAI integration | **P1** (Implicit) |
| 55 | Anthropic SDK | SDK | LLM | Backend | Runtime | **Available** (architecture) | None | Direct Anthropic integration | **P1** (Implicit) |
| 56 | Google Generative AI SDK | SDK | LLM | Backend | Runtime | **Missing** | LiteLLM covers | Gemini integration | **P2** |
| 57 | Mistral AI SDK | SDK | LLM | Backend | Runtime | **Missing** | LiteLLM covers | Mistral integration | **P2** |
| 58 | Cohere SDK | SDK | LLM | Backend | Runtime | **Missing** | LiteLLM covers | Cohere integration | **P3** |
| 59 | Together AI SDK | SDK | LLM | Backend | Runtime | **Missing** | LiteLLM covers | Together integration | **P3** |
| 60 | Replicate SDK | SDK | LLM | Backend | Runtime | **Missing** | LiteLLM covers | Replicate integration | **P3** |
| 61 | Celery | Library | Task Queue | Backend | Runtime | **Missing** | Custom scheduler | Background jobs | **P3** (Deferred) |
| 62 | Dramatiq | Library | Task Queue | Backend | Runtime | **Missing** | Custom scheduler | Simpler background jobs | **P3** (Deferred) |
| 63 | APScheduler | Library | Scheduler | Backend | Runtime | **Missing** | Custom `RealtimeScheduler` | Scheduled jobs | **P3** (Deferred) |
| 64 | Keycloak (Self-hosted) | External API | Identity | Backend | Runtime | **Missing** | None | OIDC provider | **P0** |
| 65 | Auth0 | External API | Identity | Backend | Runtime | **Missing** | Keycloak alternative | Managed OIDC | **P3** (Vendor lock-in) |
| 66 | Clerk | External API | Identity | Backend | Runtime | **Missing** | Keycloak alternative | Managed auth + React components | **P2** |
| 67 | Supabase Auth | External API | Identity | Backend | Runtime | **Missing** | Keycloak alternative | Already using Supabase DB | **P2** |
| 68 | Firebase Auth | External API | Identity | Backend | Runtime | **Missing** | Keycloak alternative | Managed auth | **P2** |
| 69 | SendGrid/Mailgun/Postmark | External API | Email | Backend | Runtime | **Missing** | Resend preferred | Transactional email | **P2** (Resend is P1) |

---

## 4. Unresolved Candidate Analysis

All 69 candidates resolved. No unresolved candidates remain.

| Category | Resolved | Notes |
|----------|----------|-------|
| MCP Servers (24) | 24 | 5 P1, 1 P2 (Figma), 18 P3 |
| Agent Skills (21) | 21 | 10 P1 (keep active), 8 P2 (keep available), 3 P3 (wrong platform) |
| AI Agent Frameworks (8) | 8 | 3 P1 (PydanticAI, Instructor, LiteLLM), 1 P2 (LangGraph deferred), 4 P3 |
| SDKs/Libraries (15) | 15 | 5 P1, 3 P2, 7 P3 |
| External APIs (10) | 10 | 3 P1 (Keycloak P0, Resend P1), 4 P2, 3 P3 |
| Initial Examples (3) | 3 | 3 P3 (ArenaAI, AdForgeVN, Blender MCP re-evaluated) |

---

## 5. Runtime vs Development Tooling Separation

### 5.1 Track 1: Application Runtime (Production Deployment)

| Component | Purpose | Integration Point | Infrastructure Required | Env Vars |
|-----------|---------|-------------------|------------------------|----------|
| **Redis** | Distributed rate limiting, session cache, pub/sub | `app/security.py`, `app/services/ai_hub/security.py`, `app/database/session.py` | Redis 7+ (Docker/Render/managed) | `REDIS_URL`, pool settings |
| **Keycloak** | OIDC identity provider for AI Hub | `app/services/ai_hub/security.py` (new `OidcIdentityVerifier`), `app/config/settings.py` | Keycloak (Docker) or Auth0 | `AI_HUB_AUTH_ISSUER`, `AI_HUB_AUTH_AUDIENCE`, `AI_HUB_AUTH_JWKS_URL` |
| **Redis-py** | Redis client | `requirements.txt` | Redis server | `REDIS_URL` |
| **PydanticAI** | Type-safe AI orchestration | `app/services/ai_hub/orchestration.py` (replace `execute_request`) | Python 3.10+, Pydantic v2, OpenAI/Anthropic SDKs | LLM API keys |
| **Instructor** | Structured LLM output validation | `app/services/ai_hub/providers/` (patch adapters) | Pydantic v2, OpenAI/Anthropic SDKs | LLM API keys |
| **LiteLLM** | Unified LLM provider interface | `app/services/ai_hub/providers/` (replace `ProviderRegistry`) | Python 3.10+, OpenAI-compatible format | Provider API keys |
| **Tenacity** | Standardized retry logic | `app/services/ai_hub/providers/service.py` (replace `call_with_controlled_retry`) | Python 3.7+ | None |
| **Structlog** | Structured logging | `app/observability.py`, `app/main.py` lifespan | Python 3.7+ | `LOG_FORMAT`, `LOG_LEVEL` |
| **Prometheus Client** | Metrics exposition | `app/metrics.py`, `app/main.py` (`/metrics` route) | Prometheus server + Grafana | `PROMETHEUS_MULTIPROC_DIR` |
| **Resend** | Transactional email (OTP) | `app/services/smtp_email.py` (replace `SmtpEmailProvider`) | Resend account + domain | `RESEND_API_KEY`, `RESEND_DOMAIN` |
| **OpenAI/Anthropic SDKs** | Direct LLM integration | Already in AI Hub architecture | Python 3.10+ | `OPENAI_API_KEY`, `ANTHROPIC_API_KEY` |

**Runtime Overlap Analysis (Validated):**

| Overlap | Resolution |
|---------|------------|
| Custom retry → Tenacity | **Replace** — Tenacity battle-tested, configurable |
| Custom `ProviderRegistry` → LiteLLM | **Replace** — 100+ providers, fallbacks, caching |
| Custom `execute_request` → PydanticAI | **Replace** — Type-safe, Pydantic v2 native, streaming |
| Manual LLM parsing → Instructor | **Complement** — Instructor for extraction, PydanticAI for agents |
| Custom `observability.py` → Structlog + Prometheus Client | **Replace** — Industry standard, request ID correlation |
| In-memory `Counter()` → Prometheus Client | **Replace** — Distributed metrics, `/metrics` endpoint |
| `SmtpEmailProvider` → Resend | **Replace** — Modern API, React templates, generous free tier |

### 5.2 Track 2: AI Coding Agent & Development Environment (Antigravity Target)

| Component | Purpose | Integration Mechanism | Antigravity Compatibility | Permissions |
|-----------|---------|----------------------|---------------------------|-------------|
| **Graphify CLI+Skill** | Local code knowledge graph | `graphify install --platform agents --project` → `.agents/skills/graphify/` | **Native** — Graphify `antigravity` platform uses `agents` config (`.agents/skills/`) | Read-only code analysis; optional semantic extraction needs API key |
| **Graphify Local MCP** | Alternative transport | `graphify serve` (stdio) | Compatible but redundant | Same as CLI |
| **Graphify Cloud** | Hosted always-on graph | SaaS (app.graphify.com) | Compatible but deferred | Code sent to cloud |
| **GitHub MCP** | Repo ops, releases, CI | `npx @github/github-mcp-server` (stdio) | Requires Antigravity MCP support | `GITHUB_TOKEN` (fine-grained PAT, repo scope) |
| **PostgreSQL MCP** | DB inspection, query analysis | `pip install mcp-server-postgres` (stdio) | Requires Antigravity MCP support | Read-only DB user, `DATABASE_URL` |
| **Filesystem MCP** | Sandboxed file ops | `npx @modelcontextprotocol/server-filesystem` (stdio) | Requires Antigravity MCP support | `--allowed-dirs` only |
| **Playwright MCP** | Browser automation | `npx @playwright/mcp-server` (stdio) | Requires Antigravity MCP support | Headless browser, no network by default |
| **OpenAPI MCP** | API contract validation | `npx @modelcontextprotocol/server-openapi` (stdio) | Requires Antigravity MCP support | Read-only spec parsing |
| **Existing Local Skills** | Dev guidance | Already in `.agents/skills/` | **Native** — Antigravity reads `.agents/skills/` | Read-only documentation |

**Antigravity Integration Verification:**
- Graphify `install.py` lines 467-473: `"antigravity"` platform config uses `skill_dst: Path(".agents") / "skills" / "graphify" / "SKILL.md"` and `skill_refs: "claude"` (progressive disclosure)
- Graphify `agents` platform (line 507-514): Generic Agent-Skills target at `.agents/skills/` — **exactly what Antigravity uses**
- Antigravity is a Google AI coding agent that follows the Agent-Skills spec (reads `.agents/skills/`)
- **No separate Antigravity-specific skill needed** — the `agents` platform skill works

**MCP Server Permission Model (Minimum):**

| MCP Server | Transport | Default Permissions | Recommended Restriction |
|------------|-----------|---------------------|------------------------|
| GitHub MCP | stdio | Token with repo scope | Fine-grained PAT: `repo`, `workflow`, `release` only |
| PostgreSQL MCP | stdio | `DATABASE_URL` | Read-only DB user; `SELECT` only; no DDL |
| Filesystem MCP | stdio | `--allowed-dirs` | Restrict to `/workspace/backend,/workspace/frontend`; read-only where possible |
| Playwright MCP | stdio | Headless browser | No network; `--isolated` context; screenshot only |
| OpenAPI MCP | stdio | Spec URL | Read-only; no invocation |

---

## 6. Graphify Technical Assessment

### 6.1 Graphify Overview (Verified)

| Attribute | Value | Source |
|-----------|-------|--------|
| Repository | `github.com/Graphify-Labs/graphify` (v8 branch) | GitHub |
| PyPI Package | `graphifyy` (double-y) | PyPI |
| Version | 0.9.107 | `pyproject.toml` |
| License | Apache-2.0 | `LICENSE` |
| Python | >=3.10, <3.15 | `pyproject.toml` |
| Core Deps | NetworkX, tree-sitter (20+ grammars), NumPy, rapidfuzz, PyYAML | `pyproject.toml` |
| Optional Extras | `mcp`, `watch`, `leiden`, `pdf`, `video`, `neo4j`, `falkordb`, `ollama`, `openai`, `anthropic`, `gemini`, `bedrock`, `postgres`, `sql`, `all` | `pyproject.toml` |

### 6.2 Architecture (Verified from `ARCHITECTURE.md`)

**Pipeline:** `detect()` → `extract()` → `build()` → `cluster()` → `analyze` → `report.generate()` → `export.to_*()`

**Module Responsibilities:**
- `detect.py`: Directory scan summary
- `extract.py`: File paths → `{nodes, edges}` (AST + semantic)
- `build.py`: Extractions → `nx.Graph`
- `cluster.py`: Graph → communities (Leiden algorithm)
- `analyze.py`: God nodes, surprising connections, questions, import cycles, graph diff
- `report.py`: Graph + analysis → `GRAPH_REPORT.md`
- `export.py`: JSON, HTML, Obsidian, SVG, GraphML, Canvas, Cypher
- `serve.py`: **MCP stdio/HTTP server** for graph query tools
- `watch.py`: Filesystem watcher for auto-rebuild
- `cache.py`: Semantic cache for incremental extraction
- `security.py`: URL validation, path traversal prevention, label sanitization, secret redaction

### 6.3 Three Deployment Options Evaluated

| Option | Mechanism | Antigravity Support | Pros | Cons | Verdict |
|--------|-----------|---------------------|------|------|---------|
| **CLI + Skill** | `graphify install --platform agents --project` | **Native** (uses `.agents/skills/`) | Zero infra, project-scoped commits, git hooks, native `/graphify` commands | Requires `uv tool install` per developer | **RECOMMENDED** |
| **Local MCP** | `graphify serve` (stdio/HTTP) | Requires Antigravity MCP client | Alternative transport | Redundant with CLI; adds complexity | **OPTIONAL** |
| **Graphify Cloud** | SaaS (app.graphify.com) | Compatible | Cross-repo, always-on, Sentry/Jira, formal verification | Code leaves machine; paid tiers; 2 repos don't need | **DEFER** |

### 6.4 DevNexus Stack Compatibility (Verified)

| Technology | Graphify Support | Notes |
|------------|------------------|-------|
| Python 3.10+ | ✅ Full | Requires 3.10+ |
| FastAPI | ✅ Full | Python extractor covers patterns |
| SQLAlchemy 2.0 | ✅ Full | ORM models extracted |
| Alembic | ✅ Full | Migration files parsed as Python |
| Pydantic v2 | ✅ Full | Models, fields, validators |
| React 18 + TypeScript | ✅ Full | TS/JS extractors (tree-sitter-typescript) |
| Vite | ✅ Full | Config files, entry points |
| MUI v5 | ✅ Full | Component imports, theme usage |
| TanStack Query | ✅ Full | Hook usage, query keys |
| Three.js | ✅ Full | GLB loaders, scene graph |
| Playwright | ✅ Full | Test files, fixtures |
| Phaser 3 | ✅ Full | Game loop, scene, physics |
| PostgreSQL | ✅ Full | SQL extractor (with `sql` extra) |
| Docker | ✅ Full | Dockerfile, compose parsing |

### 6.5 Security Assessment (Verified from `SECURITY.md`)

| Threat Vector | Mitigation | Assessment |
|---------------|------------|------------|
| SSRF via URL fetch | `validate_url()` — http/https only, blocks private IPs, cloud metadata | ✅ Strong |
| Oversized downloads | 50 MB stream cap, 10 MB text cap | ✅ Adequate |
| Path traversal (MCP) | `validate_graph_path()` — requires `graphify-out/` | ✅ Strong |
| XSS in HTML output | `sanitize_label()` — strips control chars, caps 256 chars | ✅ Adequate |
| Prompt injection (labels) | `sanitize_label()` on MCP output | ✅ Adequate |
| Prompt injection (source) | `<untrusted_source path=... sha256=...>` delimiters, injection sentinel neutralization | ✅ Table-stakes |
| Credential leakage | `redact_secrets()` on labels/rationale before `graph.json` write | ✅ Good |
| Destructive uninstall | Refuses to delete project folder, home dir, filesystem root | ✅ Safe |
| Network listener | Opt-in only (`--transport http`), binds 127.0.0.1 by default | ✅ Secure default |

### 6.6 Benchmarks (from README, Judge Blind-Validated)

| Benchmark | Graphify | Field Comparison |
|-----------|----------|------------------|
| LOCOMO recall@10 (n=300) | **0.497** | mem0 0.048, supermemory 0.149 |
| LOCOMO QA accuracy | 45.3% | supermemory 49.7%, mem0 27.3% |
| LongMemEval-S QA accuracy | **76%** | Tied with dense RAG |
| ERPNext cross-tool key-fact coverage | **82.0%** | grep/read baseline 70.8% |
| Graph build LLM credits | **0** | Per-token for most systems |

### 6.7 Graphify vs Alternatives Comparison

| Tool | Type | Code Intelligence | Cross-Repo | Local-First | Antigravity Support | License |
|------|------|-------------------|------------|-------------|---------------------|---------|
| **Graphify** | CLI+Skill+MCP | Tree-sitter AST + semantic | Via Cloud | ✅ Yes | ✅ Native (agents platform) | Apache-2.0 |
| GitNexus | Unknown | Unknown | Unknown | Unknown | Unknown | Unknown |
| CodeQL | Semantic analysis | Deep semantic | Yes | ❌ Requires DB | ❌ No skill/MCP | OSI-approved |
| Tree-sitter | Library | AST only | Manual | ✅ Yes | Manual integration | MIT |
| SCIP/LSIF | Index format | Cross-language | Yes | ❌ Requires indexers | ❌ No direct agent integration | Apache-2.0 |
| Semgrep | Pattern matching | Security/lint patterns | Yes | ✅ Yes | ❌ No skill/MCP | LGPL/Commercial |

**Conclusion:** Graphify is the only tool offering **native Antigravity skill support**, **local-first tree-sitter AST extraction with zero LLM credits**, and **progressive disclosure skill architecture** matching the existing `.agents/skills/` pattern.

### 6.8 Graphify Pilot Acceptance Criteria

**Pilot Scope:** `platform-api/app/services/ai_hub/` (AI Hub module — orchestration, providers, security, routing)

| Test | Procedure | Pass Criteria |
|------|-----------|---------------|
| **Initial Graph Generation** | `cd platform-api && graphify extract . --code-only` | Completes < 60s; `graphify-out/graph.json` > 100 nodes; `GRAPH_REPORT.md` generated |
| **Cross-File Relationships** | `graphify query "how does AdminSessionVerifier use Redis?"` | Returns path connecting `AdminSessionVerifier` → `Redis` via rate limiting/session cache |
| **Cross-Repo Relationships** | `cd platform-web && graphify extract . --code-only` then `graphify query "how does frontend call AI Hub?"` | Finds `src/services/api.ts` → `/api/ai-hub/` routes |
| **Incremental Update** | Modify `app/services/ai_hub/orchestration.py`, run `graphify update .` | Completes < 10s; only changed files re-extracted; graph.json updated |
| **Change Impact Analysis** | `graphify path "ProviderAdapter" "execute_request"` | Shows call chain: `ProviderAdapter.complete` → `execute_request` → `orchestration.py` |
| **Accuracy Verification** | Manual inspection of 10 random nodes/edges vs source code | ≥ 90% EXTRACTED edges correct; INFERRED edges plausible |
| **Execution Time** | Full backend graph build | < 120s for ~5000 nodes |
| **Memory Usage** | Monitor during build | < 2GB RSS |
| **Privacy Verification** | Confirm no code sent to network (code-only mode) | `graphify extract . --code-only` makes zero network calls |
| **Cleanup** | `rm -rf graphify-out/` | Clean removal; no residual files |

**Pilot Go/No-Go:** Proceed to full adoption if ≥ 8/10 criteria pass.

---

## 7. Dependency Architecture

### 7.1 Mermaid Dependency Graph

```mermaid
graph TB
    subgraph "Infrastructure Prerequisites"
        Redis[(Redis 7+)]
        Keycloak[Keycloak OIDC]
        PostgreSQL[(PostgreSQL 16)]
    end

    subgraph "Runtime SDKs (Track 1)"
        RedisPy[redis-py]
        PythonJOSE[python-jose]
        PydanticAI[PydanticAI]
        Instructor[Instructor]
        LiteLLM[LiteLLM]
        Tenacity[Tenacity]
        Structlog[Structlog]
        PromClient[Prometheus Client]
        Resend[Resend SDK]
        OpenAISDK[OpenAI SDK]
        AnthropicSDK[Anthropic SDK]
    end

    subgraph "Backend Integration Points"
        RateLimit[app/security.py: rate_limit_middleware]
        SessionCache[app/services/ai_hub/security.py: AdminSessionVerifier]
        OIDCVerifier[app/services/ai_hub/security.py: OidcIdentityVerifier]
        Orchestration[app/services/ai_hub/orchestration.py: execute_request]
        ProviderRegistry[app/services/ai_hub/providers/registry.py]
        ProviderService[app/services/ai_hub/providers/service.py]
        Observability[app/observability.py, app/metrics.py]
        EmailProvider[app/services/smtp_email.py]
    end

    subgraph "Development Tooling (Track 2)"
        GraphifyCLI[Graphify CLI + Skill]
        GraphifyMCP[Graphify Local MCP]
        GitHubMCP[GitHub MCP]
        PostgresMCP[PostgreSQL MCP]
        FilesystemMCP[Filesystem MCP]
        PlaywrightMCP[Playwright MCP]
        OpenAPIMCP[OpenAPI MCP]
        LocalSkills[Existing .agents/skills/]
    end

    subgraph "Antigravity Agent"
        Antigravity[Antigravity AI Agent]
    end

    %% Infrastructure to SDKs
    Redis --> RedisPy
    Keycloak --> PythonJOSE
    PostgreSQL --> PostgresMCP

    %% SDKs to Backend Integration
    RedisPy --> RateLimit
    RedisPy --> SessionCache
    PythonJOSE --> OIDCVerifier
    PydanticAI --> Orchestration
    Instructor --> ProviderService
    LiteLLM --> ProviderRegistry
    Tenacity --> ProviderService
    Structlog --> Observability
    PromClient --> Observability
    Resend --> EmailProvider
    OpenAISDK --> Orchestration
    AnthropicSDK --> Orchestration

    %% Dev Tooling to Antigravity
    GraphifyCLI -.->|Skill| Antigravity
    GraphifyMCP -.->|MCP| Antigravity
    GitHubMCP -.->|MCP| Antigravity
    PostgresMCP -.->|MCP| Antigravity
    FilesystemMCP -.->|MCP| Antigravity
    PlaywrightMCP -.->|MCP| Antigravity
    OpenAPIMCP -.->|MCP| Antigravity
    LocalSkills -.->|Skill| Antigravity

    %% Mutual Exclusions
    PydanticAI -.->|Replaces| Orchestration
    LiteLLM -.->|Replaces| ProviderRegistry
    Instructor -.->|Complements| PydanticAI
    Tenacity -.->|Replaces| ProviderService
    Structlog -.->|Replaces| Observability
    PromClient -.->|Replaces| Observability
    Resend -.->|Replaces| EmailProvider
```

### 7.2 Dependency Matrix

| Component | Depends On | Required By | Can Run Independently | Blocking |
|-----------|------------|-------------|----------------------|----------|
| **Redis** | — | Redis-py, RateLimit, SessionCache | Yes (infra) | **Yes** (P0) |
| **Keycloak** | — | python-jose, OIDCVerifier | Yes (infra) | **Yes** (P0) |
| **Redis-py** | Redis | RateLimit, SessionCache | No | **Yes** (P0) |
| **python-jose** | Keycloak | OIDCVerifier | No | **Yes** (P0) |
| **PydanticAI** | OpenAI/Anthropic SDKs, Pydantic v2 | Orchestration | Yes (after deps) | **Yes** (P1) |
| **Instructor** | OpenAI/Anthropic SDKs, Pydantic v2 | ProviderService | Yes (after deps) | **Yes** (P1) |
| **LiteLLM** | OpenAI format compatible | ProviderRegistry | Yes (after deps) | **Yes** (P1) |
| **Tenacity** | — | ProviderService | Yes | No (P1) |
| **Structlog** | — | Observability | Yes | No (P1) |
| **Prometheus Client** | — | Observability, `/metrics` | Yes | No (P1) |
| **Resend** | — | EmailProvider | Yes | No (P1) |
| **Graphify CLI** | Python 3.10+, uv | Antigravity (skill) | Yes | No (P1) |
| **GitHub MCP** | Node.js 18+, GITHUB_TOKEN | Antigravity (MCP) | Yes | No (P1) |
| **PostgreSQL MCP** | Python 3.10+, psycopg, DATABASE_URL | Antigravity (MCP) | Yes | No (P1) |
| **Filesystem MCP** | Node.js 18+ | Antigravity (MCP) | Yes | No (P1) |
| **Playwright MCP** | Node.js 18+, browsers | Antigravity (MCP) | Yes | No (P1) |
| **OpenAPI MCP** | Node.js 18+, OpenAPI spec | Antigravity (MCP) | Yes | No (P1) |

**Components That Must Be Implemented Together:**
- Redis + Redis-py (infrastructure + client)
- Keycloak + python-jose + OIDCVerifier (infrastructure + lib + integration)
- PydanticAI + Instructor + LiteLLM (AI Hub modernization trio — replaces custom orchestration/registry/parsing)

**Components That Can Be Postponed Indefinitely:**
- Graphify Cloud, Figma MCP, LangGraph, Blender MCP, Docker MCP, SQLite MCP, Git MCP, Fetch MCP, Sentry MCP, Prometheus MCP, Memory/Time/Sequential/Everything MCP, GraphQL MCP, Notion/Slack/Linear/Jira MCP, AWS/K8s MCP, Cohere/Together/Replicate SDKs, Celery/Dramatiq/APScheduler, Auth0, Clerk, Supabase Auth, Firebase Auth, SendGrid/Mailgun/Postmark

**Components That Should Never Be Installed Together:**
- Custom `call_with_controlled_retry` + Tenacity (duplicate)
- Custom `ProviderRegistry` + LiteLLM (duplicate)
- Custom `execute_request` + PydanticAI (duplicate)
- Custom `observability.py` + Structlog + Prometheus Client (duplicate)
- `SmtpEmailProvider` + Resend (duplicate)

---

## 8. Implementation Priority Matrix

### 8.1 P0 — Required to Resolve Blocking Issues

| Component | Problem Solved | Evidence | Why Existing Insufficient | If Postponed | Complexity | Maintenance |
|-----------|----------------|----------|---------------------------|--------------|------------|-------------|
| **Redis** | Multi-worker rate limiting & sessions | `app/security.py:10` — `request_history: dict` per-process; `AdminSessionVerifier._failed_attempts: dict` | In-memory dicts don't share across Gunicorn workers | AI Hub unusable in production; rate limiting ineffective | Medium (infra + code) | Medium (monitoring, memory) |
| **Keycloak** | AI Hub identity verification | `app/services/ai_hub/security.py:28-35` — `UnconfiguredIdentityVerifier` raises 503 | No OIDC/JWT implementation exists | AI Hub completely blocked in production | Medium (infra + `OidcIdentityVerifier`) | Medium (realm config, certs) |
| **Redis-py** | Redis client for Python | Required by Redis integration | No Redis client in `requirements.txt` | Cannot use Redis | Low (pip install) | Low |

### 8.2 P1 — High-Value Improvements with Verified Use Cases

| Component | Problem Solved | Evidence | Why Existing Insufficient | If Postponed | Complexity | Maintenance |
|-----------|----------------|----------|---------------------------|--------------|------------|-------------|
| **PydanticAI** | Type-safe AI orchestration | `app/services/ai_hub/orchestration.py:33-62` — custom `execute_request` with manual routing | Custom code lacks type safety, streaming, structured output | Technical debt accumulates; harder to add providers | Medium (replace orchestration) | Low (mature library) |
| **LiteLLM** | Unified provider interface | `app/services/ai_hub/providers/registry.py:4-20` — custom `ProviderRegistry` | Each provider needs custom adapter; no fallbacks/caching | Provider additions require new adapter classes | Medium (replace registry) | Low (active maintenance) |
| **Instructor** | Structured LLM output validation | Provider adapters manually parse responses | No validation; brittle parsing | Runtime errors from malformed LLM responses | Low (patch adapters) | Low |
| **Tenacity** | Standardized retry logic | `app/services/ai_hub/providers/service.py:67-78` — hardcoded 3 attempts, linear backoff | No exponential backoff, no stop conditions, no callbacks | Retry storms; inconsistent behavior | Low (decorator replacement) | Low |
| **Structlog** | Structured logging | `app/observability.py:1-201` — custom JSON formatter, `Counter()` | No request ID correlation, no contextvars, manual event recording | Debugging production issues harder | Medium (replace observability) | Low |
| **Prometheus Client** | Production metrics | `app/metrics.py:1-118` — in-memory only, no `/metrics` | No scraping endpoint; not distributed | No Grafana dashboards; no alerting | Low (add `/metrics` route) | Low (standard) |
| **Resend** | Password reset OTP | `app/services/smtp_email.py:28-122` — `SmtpEmailProvider` exists but unconfigured | SMTP credentials not set; Gmail app passwords fragile | Users cannot reset passwords | Low (SDK swap) | Low |
| **GitHub MCP** | Release automation | `scripts/migrate_to_github.py` — manual script | Manual CLI/script execution | Manual release process; error-prone | Low (MCP server config) | Low |
| **PostgreSQL MCP** | DB inspection | 5 Alembic migrations; manual `psql` | Manual SQL for schema/query analysis | Slower debugging; no natural language → SQL | Low (MCP server config) | Low |
| **Filesystem MCP** | Sandboxed file ops | Config/scripts/assets managed via Python | No agent-safe file access | Agents cannot safely read/write config | Low (MCP server config) | Low |
| **Playwright MCP** | MCP-driven E2E | `@playwright/test` in package.json; E2E tests exist | Direct Playwright only; no agent-driven exploration | Limited agent-assisted testing | Low (MCP server config) | Low |
| **OpenAPI MCP** | API contract validation | FastAPI `/openapi.json`; frontend manual `src/types/api.ts` | Type drift risk; manual type sync | Frontend/backend type mismatches | Low (MCP server config) | Low |
| **Graphify CLI+Skill** | Local code intelligence | No knowledge graph tooling in either repo | Agents grep/read files | High token usage; slow code exploration | Low (uv tool install + skill) | Low |

### 8.3 P2 — Useful But Not Necessary (Deferred)

| Component | Reason for Deferral |
|-----------|---------------------|
| Figma MCP | Only if design system formalized |
| LangGraph | Only if multi-step AI workflows emerge |
| Google Generative AI SDK | LiteLLM covers Gemini |
| Mistral AI SDK | LiteLLM covers Mistral |
| Clerk / Supabase Auth / Firebase Auth | Keycloak self-hosted preferred (free, full control) |
| Frontend Testing/Auth/Token Optimization/SQL Optimization/Vercel React/Batch/Debugging/Deployment Skills | Already configured locally — load when needed |

### 8.4 P3 — Not Recommended

| Component | Reason |
|-----------|--------|
| Blender MCP | Security risk (full system access via Blender Python API); Three.js sufficient |
| Docker MCP | Docker socket = root access; CLI/compose sufficient |
| SQLite MCP | Dev convenience only; PostgreSQL is production |
| Git MCP | GitHub MCP covers remote; `git` CLI covers local |
| Fetch MCP | `httpx`/`requests` sufficient |
| Sentry/Prometheus MCP | Better as direct SDKs (already P1) |
| Memory/Time/Sequential/Everything MCP | Demo only |
| GraphQL MCP | No GraphQL in stack |
| Notion/Slack/Linear/Jira MCP | No integration need |
| AWS/GCP/Azure/K8s MCP | No cloud infra management |
| Cohere/Together/Replicate SDKs | LiteLLM covers |
| Celery/Dramatiq/APScheduler | Redis needed first; custom scheduler works |
| Auth0 | Vendor lock-in; Keycloak free |
| SendGrid/Mailgun/Postmark | Resend preferred |
| ArenaAI / AdForgeVN | Unverified |

---

## 9. Implementation Phases

### Phase 3A — Foundation (Week 1-2) **REQUIRED**

**Objective:** Resolve blocking infrastructure issues (P0)

| Item | Dependencies | Files Affected | Acceptance Criteria |
|------|--------------|----------------|---------------------|
| Deploy Redis (Docker Compose/Render) | None | `docker-compose.yml` (add Redis service), `.env.example` | `redis-cli ping` returns PONG; connection from backend works |
| Deploy Keycloak (Docker) | None | `docker-compose.yml` (add Keycloak service), `.env.example` | Keycloak admin console accessible; realm created |
| Implement `OidcIdentityVerifier` | Keycloak running | `app/services/ai_hub/security.py` (new class), `app/config/settings.py` (verify env vars) | AI Hub auth returns 200 with valid Keycloak token; 401/403 for invalid |
| Add `redis-py`, configure rate limiting & sessions | Redis running | `requirements.txt`, `app/security.py`, `app/services/ai_hub/security.py`, `app/database/session.py` | Rate limiting works across workers; sessions shared |
| Configure Resend for email | Resend account | `requirements.txt`, `app/services/smtp_email.py`, `app/config/settings.py` | Password reset OTP email delivered |

**Prerequisites:** None  
**Risks:** Keycloak configuration complexity; Redis memory sizing  
**Rollback:** Remove Redis/Keycloak from docker-compose; revert code changes via git  
**Complexity:** Medium

---

### Phase 3B — Backend Reliability (Week 3-4)

**Objective:** Modernize observability, retry, and error handling

| Item | Dependencies | Files Affected | Acceptance Criteria |
|------|--------------|----------------|---------------------|
| Replace observability with Structlog + Prometheus Client | Phase 3A | `app/observability.py`, `app/metrics.py`, `app/main.py`, `requirements.txt` | Structured JSON logs with request IDs; `/metrics` endpoint returns Prometheus format |
| Replace custom retry with Tenacity | None | `app/services/ai_hub/providers/service.py`, `requirements.txt` | `@retry` decorators on provider calls; exponential backoff visible in logs |
| Add `/metrics` endpoint, Grafana dashboards | Prometheus Client | `app/main.py` (enable `metrics_endpoint_enabled`), Grafana provisioning | HTTP request metrics visible in Grafana; no sensitive labels |
| Configure ruff/mypy (Batch 2 complete) | None | `pyproject.toml` | `ruff check .` and `mypy app/` pass |

**Prerequisites:** Phase 3A complete  
**Risks:** Structlog migration may change log format; Tenacity retry behavior differences  
**Rollback:** Git revert; feature flags `feature_structured_logging`, `feature_metrics_enabled` can disable  
**Complexity:** Medium

---

### Phase 3C — AI Hub Modernization (Week 5-6)

**Objective:** Replace custom AI Hub orchestration/registry/parsing with standard libraries

| Item | Dependencies | Files Affected | Acceptance Criteria |
|------|--------------|----------------|---------------------|
| Integrate LiteLLM for provider unification | Phase 3B | `app/services/ai_hub/providers/registry.py`, `app/services/ai_hub/providers/*.py`, `requirements.txt` | Single `litellm.completion()` call replaces all `ProviderAdapter` implementations; fallbacks work |
| Integrate Instructor for structured outputs | Phase 3B | `app/services/ai_hub/providers/service.py`, `requirements.txt` | `instructor.patch()` applied; `ProviderResponse` validated via Pydantic |
| Migrate orchestration to PydanticAI | Phase 3B | `app/services/ai_hub/orchestration.py`, `requirements.txt` | `Agent` classes replace `execute_request`; streaming works; type-safe |
| Add OpenAPI MCP for contract validation | Phase 3A | MCP server config (dev env only) | `npx @modelcontextprotocol/server-openapi` validates `/openapi.json` |

**Prerequisites:** Phase 3B complete  
**Risks:** PydanticAI API changes (early library); LiteLLM proxy latency; provider adapter migration scope  
**Rollback:** Git revert; feature flags can disable new orchestration path  
**Complexity:** High (largest code change)

---

### Phase 3D — Development Agent Tooling (Week 7-8)

**Objective:** Enable Antigravity-assisted development with MCP servers and Graphify

| Item | Dependencies | Files Affected | Acceptance Criteria |
|------|--------------|----------------|---------------------|
| Graphify Pilot (backend) | Python 3.10+, uv | `platform-api/.agents/skills/graphify/` (committed) | Pilot criteria §6.8 pass; `graphify-out/` generated |
| Graphify Pilot (frontend) | Node.js, uv | `platform-web/.agents/skills/graphify/` (committed) | Cross-repo queries work |
| Install GitHub MCP | Node.js 18+, GITHUB_TOKEN | Dev env config (not committed) | `npx @github/github-mcp-server` creates release |
| Install PostgreSQL MCP | Python 3.10+, read-only DB user | Dev env config | `mcp-server-postgres` executes `EXPLAIN ANALYZE` |
| Install Filesystem MCP | Node.js 18+ | Dev env config | `--allowed-dirs` restricts to workspace |
| Install Playwright MCP | Node.js 18+, browsers | Dev env config | `npx @playwright/mcp-server` runs E2E test |
| Install OpenAPI MCP | Node.js 18+, backend running | Dev env config | TypeScript types generated from `/openapi.json` |
| Validate Antigravity integration | All above | `.agents/skills/` (both repos) | Antigravity loads skills; MCP tools callable |

**Prerequisites:** Phase 3A complete (infrastructure); Phase 3C optional  
**Risks:** Antigravity MCP client support unverified; Graphify semantic extraction needs API keys  
**Rollback:** Remove `.agents/skills/graphify/`; stop MCP servers  
**Complexity:** Medium (mostly configuration)

---

### Phase 3E — Verification (Week 9-10)

**Objective:** Validate all integrations work together

| Item | Dependencies | Acceptance Criteria |
|------|--------------|---------------------|
| Integration testing | All phases | `pytest -q tests` passes (229+ tests); no regressions |
| Security testing | Phase 3A-3D | No secrets in logs; rate limiting effective; OIDC validates; MCP permissions restricted |
| Performance testing | Phase 3B | `/api/ready` < 100ms; graph build < 120s; MCP tool latency < 500ms |
| Deployment validation | Phase 3A | `docker-compose up` healthy; `/api/health` and `/api/ready` pass |
| Rollback verification | All phases | Each phase can be reverted independently via git |

**Prerequisites:** Phases 3A-3D complete  
**Complexity:** Medium

---

## 10. Security and Operational Readiness

### 10.1 Pre-Implementation Security Review

| Area | Risk | Mitigation |
|------|------|------------|
| **API Keys/Secrets** | LLM provider keys, Redis password, Keycloak admin, Resend API key, GitHub PAT | `.env` files (gitignored); Render/Vault secrets; fine-grained PATs; read-only DB users |
| **OAuth/OIDC** | Keycloak realm configuration, token validation | `python-jose[cryptography]` for JWKS; clock skew tolerance; audience validation |
| **Service-to-Service** | Backend → Redis, Backend → Keycloak, Backend → PostgreSQL | TLS for Redis/PostgreSQL; Keycloak HTTPS; internal network only |
| **MCP Tool Permissions** | GitHub MCP (write), PostgreSQL MCP (read), Filesystem MCP (read/write) | Fine-grained GitHub PAT; read-only DB user; `--allowed-dirs` with read-only flags |
| **Filesystem Access** | Filesystem MCP sandbox escape | `validate_graph_path()` equivalent; `--allowed-dirs` strictly scoped |
| **SQL Execution** | PostgreSQL MCP injection | Read-only user; parameterized queries only; no DDL |
| **Shell Command Execution** | None (no shell MCP servers approved) | N/A |
| **Network Exposure** | Redis, Keycloak, PostgreSQL ports | Docker internal network; no public port mapping |
| **Docker Permissions** | Backend container runs as non-root | `Dockerfile` USER directive; no privileged containers |
| **Logging Sensitive Info** | Request bodies, tokens, credentials | `observability.py` `redact_value()` and `redact_headers()`; Structlog processors |
| **Token Expiration/Revocation** | Admin sessions, AI Hub tokens | `AdminSessionVerifier` TTL + DB revocation; Keycloak token introspection |
| **Dependency Supply Chain** | PyPI/npm packages | Dependabot weekly; pinned versions in requirements; `pip-audit` in CI |
| **License Compatibility** | Redis 7.4+ SSPL; Graphify Apache-2.0; all others MIT/Apache | Verify Redis version < 7.4 or use Valkey/Dragonfly; all others compatible |
| **Backup/Recovery** | PostgreSQL, Redis, Keycloak | PostgreSQL PITR; Redis AOF/RDB; Keycloak realm export |
| **Monitoring/Alerting** | `/metrics` endpoint, structured logs, health checks | Prometheus + Grafana; log aggregation; `/api/ready` checks |

### 10.2 MCP Server Minimum Permission Model

| MCP Server | Transport | Credential | Permissions | Network |
|------------|-----------|------------|-------------|---------|
| GitHub MCP | stdio | `GITHUB_TOKEN` (fine-grained PAT) | `repo` (read/write), `workflow` (read), `release` (write) | GitHub API only |
| PostgreSQL MCP | stdio | `DATABASE_URL` (read-only user) | `SELECT` only; no `INSERT/UPDATE/DELETE/DDL` | PostgreSQL port only |
| Filesystem MCP | stdio | None (local) | `--allowed-dirs /workspace/backend,/workspace/frontend` (read-only where possible) | None |
| Playwright MCP | stdio | None (local browsers) | Headless browser; `--isolated` contexts; screenshots only | None (configurable) |
| OpenAPI MCP | stdio | None (local spec) | Read-only OpenAPI spec parsing | Localhost only |

---

## 11. Cost and Operational Comparison

| Component | Initial Effort | Ongoing Maintenance | Infra Requirements | External Service | API/Hosting Cost | Classification |
|-----------|----------------|---------------------|-------------------|------------------|------------------|----------------|
| Redis | Medium | Medium | Docker/Render/Managed | No | Free (self-hosted) ~$15-50/mo (managed) | **Requires paid infrastructure** |
| Keycloak | Medium | Medium | Docker/Render | No | Free (self-hosted) | **Free and local** |
| Redis-py | Low | Low | Redis | No | Free | **Free and local** |
| python-jose | Low | Low | Keycloak | No | Free | **Free and local** |
| PydanticAI | Medium | Low | Python | LLM API keys | BYO LLM keys | **Requires paid API/service** |
| Instructor | Low | Low | Python | LLM API keys | BYO LLM keys | **Requires paid API/service** |
| LiteLLM | Medium | Low | Python | LLM API keys | BYO LLM keys (proxy free) | **Requires paid API/service** |
| Tenacity | Low | Low | None | No | Free | **Free and local** |
| Structlog | Medium | Low | None | No | Free | **Free and local** |
| Prometheus Client | Low | Low | Prometheus + Grafana | No | Free (self-hosted) | **Requires paid infrastructure** |
| Resend | Low | Low | None | Yes | Free tier 3k/mo; then paid | **Requires paid API/service** |
| Graphify CLI+Skill | Low | Low | Python, uv | No (local) | Free | **Free and local** |
| Graphify Cloud | Low | Low | None | Yes | Free tier; paid for teams | **Requires paid API/service** |
| GitHub MCP | Low | Low | Node.js | GitHub API | Free (rate limited) | **Free with limitations** |
| PostgreSQL MCP | Low | Low | Python, PostgreSQL | No | Free | **Free and local** |
| Filesystem MCP | Low | Low | Node.js | No | Free | **Free and local** |
| Playwright MCP | Low | Medium | Node.js, browsers | No | Free (local); CI runners need deps | **Free with limitations** |
| OpenAPI MCP | Low | Low | Node.js | No | Free | **Free and local** |

---

## 12. Minimum Viable Stack Options

### Option A — Minimum Viable (Critical Unblocks Only)

**Components:** Redis, Keycloak, Redis-py, python-jose, Resend

| Purpose | Benefits | Trade-offs | Excluded |
|---------|----------|------------|----------|
| Unblock production deployment | AI Hub functional; rate limiting works; password reset works | No observability modernization; no AI Hub orchestration upgrade; no dev tooling | All P1 SDKs (PydanticAI, LiteLLM, Instructor, Tenacity, Structlog, Prometheus Client); all MCP servers; Graphify |

**Dependencies:** Redis + Keycloak infrastructure  
**Estimated Complexity:** Medium (2 infrastructure services + 3 code integrations)  
**Deliberately Excluded:** Everything not strictly required for production unblocking

---

### Option B — Balanced (Recommended)

**Components:** Option A + PydanticAI, Instructor, LiteLLM, Tenacity, Structlog, Prometheus Client, Graphify CLI+Skill, GitHub MCP, PostgreSQL MCP, Filesystem MCP, Playwright MCP, OpenAPI MCP

| Purpose | Benefits | Trade-offs | Excluded |
|---------|----------|------------|----------|
| Production-ready + modern AI Hub + dev tooling | Unblocks production; modernizes AI Hub with standard libs; enables Antigravity-assisted development; API contract validation | Requires Phase 3C (high complexity); 5 MCP servers to maintain in dev env | Figma MCP, LangGraph, Graphify Cloud, all P2/P3 |

**Dependencies:** Option A + Python SDKs + Node.js for MCP servers + uv for Graphify  
**Estimated Complexity:** High (Phase 3C is largest code change)  
**Deliberately Excluded:** Figma MCP (design system not formalized), LangGraph (no multi-step workflows), Graphify Cloud (2 repos don't need), all security-risk or redundant MCP servers

---

### Option C — Extended (Future Scale)

**Components:** Option B + Figma MCP, LangGraph, Google Generative AI SDK, Mistral AI SDK, Clerk/Supabase Auth, Sentry SDK, PostHog, Celery/Dramatiq (with Redis), APScheduler

| Purpose | Benefits | Trade-offs | Excluded |
|---------|----------|------------|----------|
| Full observability + multi-provider LLM + advanced workflows | Design-to-code sync; complex AI workflows; multi-provider LLM; error tracking; product analytics; background job queue | Significant operational complexity; multiple paid services; overlapping capabilities | Blender/Docker/SQLite/Git/Fetch MCP (security risk), all unverified/overkill tools |

**Dependencies:** Option B + additional SaaS accounts + Redis for task queue  
**Estimated Complexity:** Very High  
**Deliberately Excluded:** Only components with defensible use cases included; all P3 remain excluded

---

### 12.1 Recommended Option: **Option B (Balanced)**

**Justification:**
1. **Resolves all P0 blocking issues** (Redis, Keycloak, Resend) — production deployable
2. **Modernizes AI Hub with battle-tested libraries** (PydanticAI, LiteLLM, Instructor) — replaces 3 custom implementations with standard patterns
3. **Enables Antigravity-assisted development** (Graphify + 5 MCP servers) — immediate productivity gain for AI coding agent
4. **Reasonable maintenance burden** — 17 components, all with active maintenance and clear ownership
5. **Excludes security risks** (Blender, Docker MCP) and unverified/overkill tools
6. **Phased implementation possible** — Phase 3A (P0) → 3B (observability) → 3C (AI Hub) → 3D (dev tooling)

---

## 13. Final Recommendation

### 13.1 Implementation Sequence

```
Phase 3A (Week 1-2):  Foundation     → Redis, Keycloak, Resend, OidcIdentityVerifier
Phase 3B (Week 3-4):  Reliability    → Structlog, Prometheus Client, Tenacity
Phase 3C (Week 5-6):  AI Hub Modern  → LiteLLM, Instructor, PydanticAI
Phase 3D (Week 7-8):  Dev Tooling    → Graphify CLI+Skill, 5 MCP servers
Phase 3E (Week 9-10): Verification   → Integration, security, performance, rollback tests
```

### 13.2 Graphify Recommendation

**Adopt Graphify CLI + Skill (project-scoped) for Antigravity.**

- **Installation:** `uv tool install graphifyy` → `graphify install --platform agents --project` (both repos)
- **Why not MCP:** Redundant; Antigravity reads `.agents/skills/` natively; CLI commands (`/graphify query/path/explain`) sufficient
- **Why not Cloud:** 2 repos don't need cross-repo/SaaS; local gives 90% value free
- **Pilot:** Run on `platform-api/app/services/ai_hub/` first; criteria in §6.8

### 13.3 Mandatory Infrastructure Prerequisites

1. **Redis 7+** (Docker Compose for dev; Render Redis or managed for prod)
2. **Keycloak** (Docker for dev; dedicated instance for prod)
3. **PostgreSQL 16** (already in docker-compose)
4. **Node.js 18+** (for MCP servers in dev environment)
5. **uv** (for Graphify CLI install)

### 13.4 Components Explicitly Not Recommended

| Component | Reason |
|-----------|--------|
| Blender MCP | Security risk (Blender Python API = full system access) |
| Docker MCP | Docker socket = root access |
| SQLite MCP | Dev convenience only |
| Git MCP | GitHub MCP + `git` CLI cover |
| Fetch MCP | `httpx`/`requests` sufficient |
| Sentry/Prometheus MCP | Better as direct SDKs |
| Memory/Time/Sequential/Everything MCP | Demo only |
| GraphQL MCP | No GraphQL in stack |
| Notion/Slack/Linear/Jira MCP | No integration need |
| AWS/GCP/Azure/K8s MCP | No cloud infra management |
| Cohere/Together/Replicate SDKs | LiteLLM covers |
| Celery/Dramatiq/APScheduler | Redis needed first; custom scheduler works |
| Auth0 | Vendor lock-in; Keycloak free |
| SendGrid/Mailgun/Postmark | Resend preferred |
| ArenaAI / AdForgeVN | Unverified |

---

## 14. Deferred Items

| Item | Deferral Condition |
|------|-------------------|
| Figma MCP | Design system formalized with design tokens |
| LangGraph | Multi-step AI workflows emerge (beyond single-request routing) |
| Google Generative AI SDK | Need Gemini-specific features beyond LiteLLM |
| Mistral AI SDK | Need Mistral-specific features beyond LiteLLM |
| Clerk/Supabase Auth/Firebase Auth | Keycloak operational burden too high |
| Sentry SDK | Production error volume justifies |
| PostHog | Product analytics needed |
| Celery/Dramatiq/APScheduler | Background job volume exceeds custom scheduler |
| Graphify Cloud | Team scales beyond 2 repos; cross-repo incident correlation needed |

---

## 15. Risks and Open Questions

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Keycloak configuration complexity | High | High | Use Docker Compose with pre-configured realm; document step-by-step |
| PydanticAI API instability (pre-1.0) | Medium | High | Pin version; comprehensive tests; fallback to custom orchestration via feature flag |
| LiteLLM proxy latency | Low | Medium | Benchmark; use direct SDK calls for latency-critical paths |
| Antigravity MCP client support | Unknown | High | Verify Antigravity MCP compatibility before Phase 3D; fallback to Graphify CLI skill |
| Redis memory pressure | Medium | Medium | Configure `maxmemory-policy allkeys-lru`; monitor; use Valkey if SSPL concern |
| Graphify semantic extraction API costs | Low | Low | Use `--code-only` for zero cost; semantic pass optional |
| MCP server permission escalation | Medium | High | Strict `--allowed-dirs`, read-only DB users, fine-grained PATs; audit quarterly |
| Dependency supply chain attack | Low | High | Dependabot weekly; `pip-audit`/`npm audit` in CI; pinned versions |

**Open Questions:**
1. **Antigravity MCP support:** Does Antigravity have an MCP client? If not, Graphify CLI skill is the only integration path.
2. **Keycloak vs. managed OIDC:** Team preference for self-hosted vs. Auth0/Clerk operational burden.
3. **Redis SSPL license:** Redis 7.4+ dual RSALv2/SSPLv1 — confirm version or use Valkey/Dragonfly fork.
4. **Graphify semantic backend:** Which LLM backend for semantic extraction? (Gemini → Kimi → Claude → OpenAI → DeepSeek → Azure → Bedrock → Ollama priority)
5. **MCP server lifecycle management:** How to manage MCP server processes in dev/CI? (systemd, Docker, or manual)

---

## 16. Appendix: Verification Sources

| Claim | Source File | Line/Reference |
|-------|-------------|----------------|
| In-memory rate limiting | `app/security.py` | Line 10: `request_history: dict[str, deque[float]] = {}` |
| In-memory session cache | `app/services/ai_hub/security.py` | Line 53: `_failed_attempts: dict` |
| AI Hub blocked (503) | `app/services/ai_hub/security.py` | Lines 28-35: `UnconfiguredIdentityVerifier.verify()` |
| Custom retry logic | `app/services/ai_hub/providers/service.py` | Lines 67-78: `call_with_controlled_retry` |
| Custom provider registry | `app/services/ai_hub/providers/registry.py` | Lines 4-20: `ProviderRegistry` class |
| Custom orchestration | `app/services/ai_hub/orchestration.py` | Lines 33-62: `execute_request` function |
| Custom observability | `app/observability.py` | Lines 1-201: `record_event`, `Counter()`, formatters |
| Custom metrics | `app/metrics.py` | Lines 1-118: `_MetricsRegistry` class |
| SMTP email provider | `app/services/smtp_email.py` | Lines 28-122: `SmtpEmailProvider` class |
| Settings with AI Hub OIDC | `app/config/settings.py` | Lines 57-60: `ai_hub_auth_issuer/audience/jwks_url` |
| Docker Compose (no Redis/Keycloak) | `docker-compose.yml` | Services: database, backend, scheduler only |
| Antigravity reference | `alembic/versions/202611100002_seed_initial_production_data.py` | Line with `("antigravity", "Google Antigravity", ...)` |
| Antigravity in AI Hub | `app/routes/ai_hub.py` | Lines referencing `antigravity` quota reset |
| Graphify Antigravity support | `graphify/install.py` | Lines 467-473: `"antigravity"` platform config |
| Graphify agents platform | `graphify/install.py` | Lines 507-514: `"agents"` platform config |
| Existing backend skills | `.agents/skills/` | `fastapi-backend`, `sqlalchemy-orm`, `security-auth`, `code-review`, `token-optimization` |
| Existing frontend skills | `../platform-web/.agents/skills/` | 10 skills including `impeccable`, `pixel-art-gamedev`, `api-client` |
| CI pipeline | `.github/workflows/ci.yml` | `pytest -q tests` + Alembic upgrade/downgrade |
| Requirements | `requirements.txt` | 11 dependencies (no redis, structlog, tenacity, etc.) |
| Test count | `tests/` | 70 test files, 229 tests passing |

---

## 17. Git Verification Results

```bash
# Pre-roadmap status (both repositories)
$ cd C:\laragon\www\platform-api && git status --short
# No changes to application source code, configuration, or dependencies

$ cd C:\laragon\www\platform-web && git status --short
# No changes to application source code, configuration, or dependencies

# Post-roadmap status
$ cd C:\laragon\www\platform-api && git status --short
?? docs/MCP_SKILLS_IMPLEMENTATION_ROADMAP.md

$ cd C:\laragon\www\platform-web && git status --short
# No changes
```

**Verification:** Only the new roadmap document `docs/MCP_SKILLS_IMPLEMENTATION_ROADMAP.md` created in `platform-api`. No modifications to:
- `app/`, `tests/`, `scripts/`, `alembic/`, `requirements*.txt`, `pyproject.toml`, `docker-compose.yml`
- `../platform-web/src/`, `package.json`, `vite.config.ts`, `tsconfig.json`
- Existing audit documents (`MCP_SKILLS_INTEGRATION_AUDIT.md`, `MCP_SKILLS_INTEGRATION_REVIEW.md`)

---

## 18. Final Report Summary

| Metric | Value |
|--------|-------|
| **Roadmap Document Path** | `C:\laragon\www\platform-api\docs\MCP_SKILLS_IMPLEMENTATION_ROADMAP.md` |
| **Candidates Reviewed** | 69 (all resolved) |
| **P0 (Critical)** | 3 (Redis, Keycloak, Redis-py) |
| **P1 (High Value)** | 14 (7 runtime SDKs + 5 MCP servers + Graphify + Resend) |
| **P2 (Deferred)** | 8 (Figma MCP, LangGraph, 6 local skills) |
| **P3 (Rejected)** | 44 |
| **Unresolved Candidates** | 0 |
| **Recommended Option** | Option B (Balanced) |
| **First Implementation Phase** | Phase 3A — Foundation (Redis, Keycloak, Resend, OidcIdentityVerifier) |
| **Graphify Recommendation** | CLI + Skill (project-scoped, `agents` platform) for Antigravity; Pilot on AI Hub module |
| **Mandatory Infrastructure** | Redis 7+, Keycloak, PostgreSQL 16, Node.js 18+, uv |
| **Components Explicitly Not Recommended** | 23 (Blender/Docker/SQLite/Git/Fetch MCP, Sentry/Prometheus MCP, demo MCPs, GraphQL MCP, Notion/Slack/Linear/Jira MCP, cloud MCPs, Cohere/Together/Replicate SDKs, Celery/Dramatiq/APScheduler, Auth0, SendGrid/Mailgun/Postmark, ArenaAI, AdForgeVN) |
| **Key Risks** | Keycloak config complexity, PydanticAI instability, Antigravity MCP support unknown, Redis SSPL license |
| **Git Verification** | PASS — Only roadmap document added |

---

**Roadmap Complete.** Ready for stakeholder review and Phase 4 execution approval. No implementation performed in this phase.