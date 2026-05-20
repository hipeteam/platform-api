# Backend Agent Guide

## Purpose
- Backend guidance for the FastAPI API in this folder only.
- Use this file for routing. Load only the skill relevant to the current backend task.

## Repo Map
- `app/main.py`: FastAPI app factory, middleware, CORS, router registration, health check.
- `app/routes/`: API route entrypoints.
- `app/services/`: business logic for version management and integrations.
- `app/models/`: SQLAlchemy models.
- `app/schemas/`: Pydantic request/response models.
- `app/database/`: engine, session, and base configuration.
- `app/config/settings.py`: environment-backed settings.
- `alembic/versions/`: database migrations.
- `scripts/`: one-off maintenance and seed scripts.
- `tests/`: backend tests.

## Skill Routing
- FastAPI routes/services: `.agents/skills/fastapi-backend/SKILL.md`
- SQLAlchemy models, sessions, migrations: `.agents/skills/sqlalchemy-database/SKILL.md`
- CORS, headers, env config, secret handling: `.agents/skills/security-auth/SKILL.md`
- Reviews: `.agents/skills/code-review/SKILL.md`
- Large or unclear tasks: `.agents/skills/token-optimization/SKILL.md`

## Core Guardrails
- Do not load all skills by default; load only skills relevant to the task.
- Inspect changed files first before broad review or refactor.
- Avoid unnecessary full repo scans; search for specific symbols or filenames first.
- Do not hardcode secrets, tokens, credentials, account IDs, production URLs, or API keys.
- Do not print full `DATABASE_URL`, credentials, or service account data in logs or errors.
- Do not call `Base.metadata.create_all()` in production app startup; use Alembic migrations.
- Keep route handlers thin; put business logic in `app/services/`.
- Keep request/response contracts in `app/schemas/`.
- Any integration service must have matching settings fields and dependencies.
- Avoid reading or editing generated/heavy paths: `venv/`, `__pycache__/`, `.pytest_cache/`, `*.pyc`, local database files.
- Existing commands here include `python run.py`, `python main.py`, and dependency install from `requirements.txt`.
