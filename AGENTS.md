# Backend Agent Guide (`dev-backend`)

> **Universal Compatibility:** Applies to **all** coding agents (Antigravity/Gemini, Claude Code, OpenAI Codex, Kilo Code, Cursor, Cline, Windsurf, OpenCode, GitHub Copilot). Inherit the repository-root [`../AGENTS.md`](../AGENTS.md) and apply this file to all backend changes.

## 1. Mandatory Default Execution Workflow (Always-On)

Even when the user prompt does **NOT** specify a skill name, you **MUST** automatically follow this workflow for any non-trivial backend task:

1. **Plan & Anti-Overengineering Check (`superpowers:writing-plans` + `anti-overengineering`):**
   - Inspect target files, router registrations, schemas, callers, and tests first (`token-optimization`).
   - Apply the **Ponytail 7-Rung Ladder of Laziness** (`.agents/skills/anti-overengineering/SKILL.md`): reuse existing services/schemas/utils, use Python standard library or installed packages in `requirements.txt`, and **never** add unapproved dependencies or speculative abstractions.
   - Formulate a clear step-by-step plan before editing code. For new features or breaking changes, confirm the design/plan with the user first (`superpowers:brainstorming`).
2. **Test-First & Root-Cause Debugging (`superpowers:test-driven-development` + `superpowers:systematic-debugging` + `build-error-resolver`):**
   - For bugs: reproduce the failure with `pytest`, read the exact traceback, isolate the root cause, and apply a minimal surgical fix without refactoring unrelated code.
   - For features: add/update deterministic `pytest` tests covering happy path, validation errors, auth/permission boundaries, and edge cases.
3. **Verification Loop (`verification-loop` + `superpowers:verification-before-completion`):**
   - Run `python -m pytest -q -p no:cacheprovider tests` and verify `git diff` contains no secrets, no unintended file edits, and no missing Alembic migrations before declaring the task done.
4. **Continuous Learning (`continuous-learning`):**
   - Record any newly discovered backend gotcha or user correction into the relevant `.agents/skills/<skill>/SKILL.md`.

---

## 2. Repo Map

Verify these paths before editing and update this section if the repository differs:

- `app/main.py`: FastAPI app factory, middleware, CORS, router registration, `/api/health` and `/api/ready` checks.
- `app/routes/`: API and WebSocket route entry points:
  - `app/routes/auth.py`: unified authentication API (`/api/auth/login`, `/api/auth/logout`, `/api/auth/me`).
  - `app/routes/anima_accounts.py`: player account registration, profile, password reset, and legacy aliases.
  - `app/routes/ai_hub.py` & `app/routes/gateway.py`: AI Hub admin, providers, routing, usage, and gateway endpoints.
  - `app/routes/agentflow/`: AgentFlow orchestration routes.
  - `app/routes/faction_survival.py`, `app/routes/battle_pets.py`, `app/routes/slither_arena.py`: active WebSocket & realtime game endpoints.
  - `app/routes/happy_club.py`, `app/routes/love_lab.py`, `app/routes/pet_world.py`: feature & game domain routes.
  - `app/routes/versions.py`: version-management API.
- `app/services/`: business logic for auth (`auth_service.py`), AI Hub (`app/services/ai_hub/`), version management (`version_service.py`), Google Drive (`google_drive_service.py`), and game services.
- `app/models/`: SQLAlchemy ORM models.
- `app/schemas/`: Pydantic request and response models (`auth.py`, etc.).
- `app/database/`: engine, session (`get_db`), and declarative base configuration.
- `app/config/settings.py`: environment-backed settings.
- `app/utils/`: shared utilities (e.g., `datetime.py` with `utc_now_naive()`).
- `alembic/versions/`: database migrations.
- `scripts/`: operational, maintenance, and seed scripts (`create_tables.py`, `seed_versions.py`, `migrate_to_github.py`).
- `tests/`: backend `pytest` test suite.
- `apps/realtime/README.md`: retirement note for the former Node.js/Fastify runtime (all active realtime endpoints are served by FastAPI).

---

## 3. Skill Routing (Lazy Loading — Load Only What You Need)

All skills in `.agents/skills/` are formatted in universal Markdown (`SKILL.md`) for all coding agents:

- **Workflow & Planning (Superpowers):** `.agents/skills/superpowers/SKILL.md` (`brainstorming`, `writing-plans`, `test-driven-development`, `subagent-driven-development`, `systematic-debugging`, `requesting-code-review`, `verification-before-completion`, `finishing-a-development-branch`)
- **Quality Gate (ECC Verification Loop):** `.agents/skills/verification-loop/SKILL.md`
- **Anti-Overengineering (Ponytail Ladder):** `.agents/skills/anti-overengineering/SKILL.md`
- **Build / Test / Migration Error Fixing (ECC):** `.agents/skills/build-error-resolver/SKILL.md`
- **Self-Improvement / Instincts (ECC):** `.agents/skills/continuous-learning/SKILL.md`
- **Context & Token Efficiency:** `.agents/skills/token-optimization/SKILL.md`
- **FastAPI Routes & Services:** `.agents/skills/fastapi-backend/SKILL.md`
- **SQLAlchemy Models & Alembic Migrations:** `.agents/skills/sqlalchemy-database/SKILL.md`
- **CORS, Headers, Auth, Env & Secret Safety:** `.agents/skills/security-auth/SKILL.md`
- **Security Scanning (Semgrep / Schemathesis):** `.agents/skills/security-testing/SKILL.md`
- **Code Review:** `.agents/skills/code-review/SKILL.md`
- **Knowledge Graph (Explicit `/graphify` only):** `.agents/skills/graphify/SKILL.md`

---

## 4. Backend Discovery & API Contract Rules

- Inspect target files, router registration, dependencies, callers, and tests before changing a route, schema, model, or integration.
- Keep route handlers thin; put business logic in `app/services/`.
- Keep request and response contracts in `app/schemas/`.
- Return typed, user-safe errors through the existing error envelope.
- Preserve API compatibility unless the task explicitly approves a breaking change.
- Coordinate enum values, nullable fields, timestamps, filters, pagination, and error codes with frontend types (`dev-frontend/src/types/`).
- Use `utc_now_naive()` from `app/utils/datetime.py` instead of deprecated `datetime.utcnow()`.
- Do not return fabricated fallback data from production endpoints.

## 5. Data, Migration, and Security Rules

- Use Alembic (`python -m alembic upgrade head`) for production schema changes.
- Do not call `Base.metadata.create_all()` during production startup.
- Add or update migrations, models, schemas, services, and tests as one coherent change.
- Review downgrade behavior and data-loss risk before applying a migration.
- Do not delete a table, column, endpoint, or stored data merely because a frontend page was removed.
- Keep secrets, credentials, tokens, account IDs, production URLs, and API keys out of source.
- Do not print or log a complete `DATABASE_URL`, credentials, authorization headers, or service-account data.
- `POST /api/auth/login` (`app/routes/auth.py` -> `app/services/auth_service.py`) is the unified login endpoint; do not restore retired login handlers.

## 6. Realtime Service Boundary

- FastAPI serves active WebSocket endpoints for Faction Survival, Anima Arena / Battle Pets, and Slither Arena in the existing application process.
- Faction Survival tickets construct the WebSocket URL from the API request and use the persisted, single-use ticket nonce validator in `faction_survival_ticket_nonces` (5-minute TTL).
- The standalone Node/Fastify runtime is retired; do not restore its deployment or CI job without a new product decision.

## 7. Operational Guardrails & Completion Criteria

- Avoid generated and heavy paths: `venv/`, `__pycache__/`, `.pytest_cache/`, `.mypy_cache/`, `.ruff_cache/`, `*.pyc`, local `.db` files.
- Verified test command: `python -m pytest -q -p no:cacheprovider tests` (recorded in `docs/ui-implementation-baseline.md`).
- **Completion Criteria:**
  - Schema, service, route, and migration agree.
  - Frontend contract impact is documented/aligned.
  - `python -m pytest -q -p no:cacheprovider tests` passes.
  - No secret, internal exception, raw SQL, or unsafe provider response is exposed.
