# Backend Agent Guide

## Purpose

- Backend guidance for the FastAPI application in this folder only.
- Inherit the repository-root `AGENTS.md` and apply this file to backend changes.
- Load only the skill relevant to the current task.

## Repo Map

Verify these paths before editing and update this section if the repository differs.

- `app/main.py`: FastAPI app factory, middleware, CORS, router registration, and health check.
- `app/routes/`: API route entry points.
- `app/routes/versions.py`: version-management API.
- `app/routes/automation_playground.py`: existing automation-playground API; do not delete during frontend cleanup without a separate usage review.
- `app/services/`: business logic for version management and integrations.
- `app/services/version_service.py`: version-management logic.
- `app/services/google_drive_service.py`: Google Drive integration.
- `app/models/`: SQLAlchemy models.
- `app/schemas/`: Pydantic request and response models.
- `app/database/`: engine, session, and base configuration.
- `app/config/settings.py`: environment-backed settings.
- `alembic/versions/`: database migrations.
- `scripts/`: maintenance and seed scripts.
- `scripts/create_tables.py`, `scripts/seed_versions.py`, and `scripts/migrate_to_github.py`: existing operational scripts; inspect before changing schema or removing APIs.
- `tests/`: backend tests.
- `apps/realtime/`: separate Node.js/TypeScript Fastify WebSocket runtime with its own package manifest, lockfile, tests, and deploy lifecycle. It is not imported by FastAPI.

## Skill Routing

- FastAPI routes and services: `.agents/skills/fastapi-backend/SKILL.md`
- SQLAlchemy models, sessions, and migrations: `.agents/skills/sqlalchemy-database/SKILL.md`
- CORS, headers, environment configuration, and secret handling: `.agents/skills/security-auth/SKILL.md`
- Reviews: `.agents/skills/code-review/SKILL.md`
- Large or unclear tasks: `.agents/skills/token-optimization/SKILL.md`

Load only the required skill. If a listed skill is missing, report it and follow existing repository patterns when safe.

## Backend Discovery

Before changing a route, schema, model, or integration:

- inspect the target file, router registration, dependencies, callers, and tests;
- verify the active Pydantic, SQLAlchemy, Alembic, and FastAPI versions;
- record the actual install, run, migration, format, lint, type-check, and test commands in the repository-root `docs/ui-implementation-baseline.md`;
- inspect existing error envelopes, pagination, authentication, authorization, request IDs, and logging conventions;
- check whether a schema or endpoint is consumed by the frontend, scripts, scheduled jobs, or external integrations.

## API Contract Rules

- Keep route handlers thin; put business logic in `app/services/`.
- Keep request and response contracts in `app/schemas/`.
- Return typed, user-safe errors through the existing error envelope.
- Preserve API compatibility unless the task explicitly approves a breaking change.
- Coordinate enum values, nullable fields, timestamps, filters, pagination, and error codes with frontend types.
- Use ISO 8601 timestamps and distinguish observation period, release date, retrieval time, and revision.
- Do not calculate authoritative metrics in route handlers when an analytics or service layer owns the calculation.
- Do not return fabricated fallback data from production endpoints.

## Data and Migration Rules

- Use Alembic for production schema changes.
- Do not call `Base.metadata.create_all()` during production startup.
- Preserve raw source payloads and historical observation revisions.
- Every derived metric must retain input observations and method version.
- Add or update migrations, models, schemas, services, and tests as one coherent change.
- Review downgrade behavior and data-loss risk before applying a migration.
- Do not delete a table, column, endpoint, or stored data merely because a frontend page was removed.

## Integration and Security Rules

- Any integration service must have matching settings fields and dependencies.
- Verify external endpoint, schema, terms, license, rate limit, and retry behavior before adding a connector.
- Keep secrets, credentials, tokens, account IDs, production URLs, and API keys out of source.
- Do not print a complete `DATABASE_URL`, credentials, authorization headers, or service-account data.
- Follow existing CORS configuration and allow the Vite development origin only through environment-aware settings.
- Use least-privilege credentials and existing authentication dependencies.
- Bound queries and pagination; do not expose unrestricted data or SQL access to the AI layer.

## Frontend Cleanup Boundary

- Removing legacy frontend pages does not automatically remove backend routes.
- Keep endpoints used by `Backlog2Redmine`.
- Before proposing endpoint deletion, search frontend calls, tests, scripts, integrations, documentation, and scheduled jobs.
- Record any endpoint believed to be obsolete as a separate follow-up decision rather than deleting it during the UI cleanup batch.

## Testing

- Add deterministic tests for changed schemas, services, routes, permissions, and error states.
- Use fixture payloads for external integrations.
- Cover success, validation failure, unauthorized or forbidden access, not found, stale or partial data, and upstream failure where relevant.
- Verify migrations using the repository's established upgrade and downgrade workflow.
- Run the exact commands recorded in the baseline. Do not assume `pytest`, a linter, or a type checker is configured until verified.

## Realtime service boundary

- Keep FastAPI as the application HTTP/auth/persistence API. `apps/realtime/` is a backend runtime component for long-lived WebSocket connections and authoritative realtime simulation.
- Install/build/test the Node service from `apps/realtime/` with `npm ci`, `npm run typecheck`, `npm test`, and `npm run build`; do not add its dependencies to `requirements.txt` or start it from the FastAPI entry point.
- Deploy the realtime directory as a separate Render Web Service using that directory as the service root, `npm ci && npm run build` as the build command, and `npm start` as the start command. FastAPI deployment remains independently configured.
- The backend repository CI validates both Python and realtime Node suites. Keep `node_modules/`, generated `dist/`, and service secrets out of Git and Docker build contexts.

## Operational Guardrails

- Log request IDs and actionable failure context without secrets or unrestricted research content.
- Preserve existing health checks and startup behavior.
- Record source failures, stale data, missing periods, and schema changes.
- Avoid generated and heavy paths such as `venv/`, `__pycache__/`, `.pytest_cache/`, `*.pyc`, coverage output, and local database files.
- Verified test command is `python -m pytest -q tests`; `backend/app/main.py` is the FastAPI app factory and `run.py`/`main.py` are startup wrappers. Dependencies are installed from `requirements.txt` and `requirements-dev.txt`.

## Backend Completion Criteria

- Schema and implementation agree.
- Frontend contract impact is documented.
- Migrations are present and reviewed when required.
- Relevant backend tests pass.
- No secret, internal exception, raw SQL, or unsafe provider response is exposed.
- Documentation and the baseline reflect actual paths and commands.
