# FastAPI Backend Skill

## Purpose
Guidelines for developing and maintaining the FastAPI backend, ensuring idiomatic code and consistent patterns.

## Rules
- Use `APIRouter` for grouping endpoints by resource.
- Define request/response models using Pydantic schemas in `app/schemas/`.
- Keep business logic in `app/services/` (Service Layer).
- Use `Depends` for dependency injection (e.g., database sessions).
- Return standard HTTP exception types with clear detail messages.
- Always include `response_model` in route decorators.
- Follow Python 3.9+ type hinting conventions.
- Keep `main.py` minimal; use it for app factory and global configuration.

## Validation Checklist
- [ ] Business logic is in services, not routes?
- [ ] Pydantic schemas used for all request/response data?
- [ ] Route-level error handling uses `HTTPException`?
- [ ] Type hints are complete and accurate?
- [ ] `response_model` matches the actual return type?
- [ ] Dependencies are properly injected using `Depends`?
