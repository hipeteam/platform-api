---
name: fastapi-backend
description: Maintain FastAPI routes, application setup and service-layer behavior.
---

# FastAPI Backend

## Name
fastapi-backend

## Description
Work on the FastAPI backend routes, app setup, and service-layer behavior.

## When To Use
- Changing `app/main.py`, `app/routes/`, or `app/services/`.
- Adding or modifying API endpoints under `/api`.
- Adjusting response models, status codes, or error handling.

## Concise Rules
- Keep `app/main.py` focused on app creation, middleware, CORS, startup checks, and router registration.
- Keep route functions thin: validate input, call `VersionService`, raise `HTTPException` where needed.
- Put business rules in `app/services/`, not route handlers.
- Use `Depends(get_db)` for database access in routes.
- Add `response_model` and explicit status codes for mutating routes.
- Match existing synchronous FastAPI and SQLAlchemy session patterns.
- Preserve the `/api/health` endpoint and `/api/versions` router contract unless the task requires a breaking change.
- Do not auto-create database schema in production startup; rely on Alembic migrations.

## Validation Checklist
- Routes use Pydantic schemas from `app/schemas/`.
- Errors use appropriate HTTP status codes and concise details.
- Service methods stay testable without FastAPI request objects.
- New endpoints are included through an `APIRouter`.
- API contract changes are reflected in frontend API/types when relevant.
- Startup behavior is safe for both development and production environments.

## Review invariants

- Release registration retries must preserve omitted fields and publication dates. Build update payloads with `exclude_unset=True`.
- An older registration must not demote a newer latest release. Preserve the database single-latest constraint; concurrent writers still require transaction-level conflict handling.
- Use parsed version ordering for release lists and eager-load changelogs used by list serialization.
- Keep release API contracts synchronized with the frontend; avoid changing public endpoint authentication without planning the CI migration.
