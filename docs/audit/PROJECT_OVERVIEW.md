# Project Overview — FastAPI Backend Audit

**Repository:** `C:\Projects\dev-tool-platform\platform-api`
**Audit date:** 2026-11-12
**Auditor:** Kilo (automated technical audit)
**Scope:** Entire FastAPI backend application, all routers, services, models, schemas, migrations, integrations, tests, and deployment configuration.
**Status:** Read-only audit — no application source was modified.

## 1. Application Identity

| Attribute | Value | Source |
|---|---|---|
| Application title | DevNexus API | `app/main.py:110` |
| Version | 1.0.1 | `app/main.py:112` |
| Description | DevNexus API - Developer Platform & Gateway | `app/main.py:111` |
| Framework | FastAPI | `requirements.txt` |
| Python entry point | `main.py` (root), `app/main.py` (factory), `run.py` | `app/main.py`, `main.py`, `run.py` |
| Default database | `sqlite:///./dev-tool-platform.db` | `app/database/session.py` (inferred) |
| Production database | PostgreSQL via `DATABASE_URL` | `.env`, `docker-compose.yml` |
| Migration tool | Alembic | `alembic.ini`, `alembic/versions/` |
| Health endpoint | `GET /api/health` | `app/main.py:180` |
| Readiness endpoint | `GET /api/ready` | `app/main.py:184` |
| OpenAPI/docs | Disabled in production | `app/main.py:113-115` |

## 2. Repository Layout (actual, discovered)

```
platform-api/
├── main.py                      # Root entry point (uvicorn.run(app))
├── app/main.py                  # FastAPI app factory (create_app)
├── run.py                       # Alternate entry point (path shim)
├── app/
│   ├── __init__.py
│   ├── main.py                  # Application factory
│   ├── config/
│   │   ├── settings.py          # pydantic-settings configuration
│   │   └── cors.py              # CORS origin parsing/validation
│   ├── database/
│   │   └── session.py           # SQLAlchemy engine, SessionLocal, Base, get_db
│   ├── models/                  # SQLAlchemy ORM models
│   ├── schemas/                 # Pydantic request/response schemas
│   ├── services/                # Business logic
│   ├── routes/                  # API routers
│   └── observability.py         # JSON logging + metrics
├── alembic/
│   ├── env.py                   # Alembic environment (imports all models)
│   └── versions/
│       ├── 202611100001_initial_production_schema.py
│       ├── 202611100002_seed_initial_production_data.py
│       ├── 202611100003_ai_hub_admin_sessions.py
│       ├── 202611100004_password_reset_tokens.py
│       └── 202611100005_faction_survival_ticket_nonces.py
├── tests/                       # ~30+ test files
├── docker-compose.yml           # database + backend + scheduler services
├── Dockerfile                   # Container image definition
├── alembic.ini                  # Alembic configuration
├── requirements.txt             # Production dependencies
├── requirements-dev.txt         # Dev/test dependencies
├── .env.example                 # Environment template
├── .env                         # Local environment (contains connection string — redacted in audit)
├── pytest.ini                   # Pytest configuration
├── conftest.py                  # TestClient fixture, sqlite in-memory DB
├── AGENTS.md                    # Backend agent guide
├── STRUCTURE.md                 # Intended structure reference
├── CHANGELOG.md                 # Changelog
├── CONTRIBUTING.md              # Contribution guide
├── LICENSE
├── README.md
├── MIGRATION_GUIDE.md
├── migration_add_changelog_items.sql
├── apps/realtime/README.md      # Retired Node/Fastify runtime note
├── scripts/                     # Maintenance and seed scripts
└── var/                         # Local runtime data
```

## 3. Domain Inventory (10 business domains)

| Domain | Prefix | Primary Routers | Primary Services | Primary Models | Status |
|---|---|---|---|---|---|
| Version Management | `/api/versions` | `app/routes/versions.py` | `app/services/version_service.py` | `version` | Production-ready |
| Capital Flow Radar | `/api/capital-flow/*` | `app/routes/capital_flow.py` | `app/services/capital_flow_*.py` | `capital_flow_persistence` | Typed deterministic fixtures, read-only |
| AI Hub Gateway | `/api/ai-hub/*` + `/v1` | `app/routes/ai_hub.py`, `app/routes/gateway.py` | `app/services/ai_hub/*` | `ai_hub` | Partially implemented (identity fail-closed until OIDC/JWT configured) |
| Battle Pets | `/api/battle-pets/*` | `app/routes/battle_pets.py` | `app/services/faction_survival/*` | `battle_pet` | Active WebSocket lobby |
| Faction Survival | `/api/faction-survival/*` | `app/routes/faction_survival.py` | `app/services/faction_survival/*` | (in faction_survival services) | Ticket issuance/validation + WebSocket ticks |
| Love Lab | `/api/love-lab/*` | `app/routes/love_lab.py` | `app/services/love_lab/security.py` | `love_pet` | Default password "1997" with default salt |
| Pet World | `/api/pet-world/*` | `app/routes/pet_world.py` | `app/services/pet_world/engine.py`, `battle_engine.py` | (pet_world models) | Engine + battle engine |
| Anima Accounts | `/api/anima/accounts/*` + `/auth` + `/accounts` | `app/routes/anima_accounts.py` | `app/services/anima_save_guard.py` | `anima_account` | OTP/password reset flow |
| Slither Arena | `/api/slither/*` | `app/routes/slither_arena.py` | `app/services/pet_world/battle_engine.py` (shared) | `slither_arena` | Leaderboards + WebSocket |
| Realtime Scheduler/Admin | `/api` | `app/routes/realtime_ops.py` | `app/services/realtime_scheduler.py` | `system_user` | Authenticated wake endpoint |

## 4. Key Configuration

### Settings (`app/config/settings.py`)
- `APP_NAME`, `APP_ENV` (development/production/test)
- `DATABASE_URL` (sqlite default, postgres in production)
- `CORS_ORIGINS`, `CORS_ORIGIN_REGEX`
- `TRUSTED_HOSTS`
- `CAPITAL_FLOW_READ_SOURCE` (production requires "database")
- `FACTION_SURVIVAL_TICKET_SECRET` (min 32 chars in production)
- `AI_HUB_ADMIN_TOKEN_TTL_SECONDS`
- `MAX_REQUEST_BODY_BYTES`
- `ALEMBIC_EXPECTED_HEAD`
- Google Drive settings (integration placeholder)

### Production validation (`validate_production_settings`, `app/main.py:56`)
Rejects production startup if:
- `CAPITAL_FLOW_READ_SOURCE` != "database"
- Database URL starts with `sqlite:`
- CORS origins cannot be parsed or are empty
- No HTTPS origin in CORS origins
- Faction survival ticket secret missing, < 32 chars, or contains "placeholder"

## 5. Infrastructure

| Component | Technology | Details |
|---|---|---|
| Web server | Uvicorn | `uvicorn main:app` |
| Container | Docker | `Dockerfile`, `docker-compose.yml` (database, backend, scheduler) |
| Database | SQLite (dev) / PostgreSQL (prod) | SQLAlchemy 2.0+, Alembic migrations |
| Cache | None (in-memory rate limiting only) | `app/security.py` |
| Messaging | In-process asyncio | Faction Survival tick loop (30 Hz) |
| Secrets | Environment variables only | No secret manager integration |
| Observability | JSON logging + Counter/Timer metrics | `app/observability.py` |
| Background jobs | asyncio task + RealtimeScheduler | `RealtimeScheduler` in `app/main.py` |

## 6. Security Posture (observed)

- **Authentication:** AI Hub identity verifier is `UnconfiguredIdentityVerifier` (fail-closed, returns 503) until OIDC/JWT is configured. Admin sessions use hashed bearer tokens persisted in DB with in-memory cache.
- **Authorization:** Workspace membership + role-based access control in AI Hub (`app/services/ai_hub/workspaces.py`).
- **CORS:** Strict origin allowlist, no wildcards, path rejection, default-port normalization (`app/config/cors.py`).
- **Rate limiting:** In-memory per-process middleware (`app/security.py`).
- **Security headers:** `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Content-Security-Policy: default-src 'self'`, `X-Request-ID` on every response.
- **Request body:** Max size enforced via `MAX_REQUEST_BODY_BYTES`.
- **Secrets:** NOT hardcoded in source; `.env` contains a Supabase connection string (redacted in audit output).
- **Path traversal:** Raw artifact storage rejects `../` suffixes (`app/services/capital_flow_persistence.py`).
- **HTTP client:** HTTPS-only, allowlisted hosts (`app/integrations/capital_flow/http.py`).
- **Gateway API keys:** `aikh_*` prefix, SHA-256 hashed.
- **Love Lab:** Default password "1997" with default salt (development only concern).

## 7. Known Limitations (facts, not opinions)

1. **Capital Flow Radar** is read-only with deterministic fixtures; live ingestion and persistence are not configured (`app/integrations/capital_flow/` has connector infrastructure but no live sources wired).
2. **AI Hub identity** is fail-closed (503) until OIDC/JWT verifier is configured; no production identity provider integration exists yet.
3. **No formatter, linter, or type checker** is configured for Python (per `docs/ui-implementation-baseline.md`).
4. **Rate limiting is in-memory only** — not shared across workers/instances.
5. **Faction Survival tick loop** runs at 30 Hz in-process; no distributed tick coordination.
6. **`.env` contains a production Supabase connection string** with credentials — should not be committed.
7. **Love Lab default password "1997"** is a development default.
8. **Test database** uses sqlite in-memory via `conftest.py` override pattern.

## 8. Verification Commands (from baseline)

| Purpose | Command |
|---|---|
| Install dependencies | `python -m pip install -r requirements.txt -r requirements-dev.txt` |
| Run FastAPI locally | `python -m uvicorn main:app --reload` |
| Run production server | `python -m uvicorn main:app --host 0.0.0.0 --port $PORT` |
| Upgrade database | `python -m alembic upgrade head` |
| Run tests | `python -m pytest -q -p no:cacheprovider tests` |
| Format | Not configured |
| Lint | Not configured |
| Type-check | Not configured |

## 9. Evidence State

All findings above are derived from direct reads of source files in `platform-api/`. Configuration values from `.env` are referenced but not reproduced (credential redaction). Migration contents were read. Test files were partially sampled for coverage assessment. No external APIs were called. No secrets were exposed in this document.
