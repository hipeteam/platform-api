---
name: build-error-resolver
description: "ECC diagnostic workflow to systematically isolate and fix build failures, import errors, Alembic migration conflicts, and pytest failures with minimal diffs."
---

# Build & Error Resolver (ECC — Backend)

## Purpose
Diagnose and resolve Python import errors, FastAPI startup failures, Pydantic validation mismatches, SQLAlchemy/Alembic migration errors, and `pytest` failures quickly with the smallest possible diff.

## When To Use
- `uvicorn` fails to start or `import app.main` raises an exception.
- `alembic upgrade head` or `downgrade` fails.
- `pytest` fails with unexpected tracebacks, fixture errors, or 500/422 status mismatches.

## Core Rules (Minimal-Diff Discipline)
1. **Read the Exact Traceback First:** Identify the exact file, line number, and exception type from the bottom of the traceback before touching any code.
2. **Isolate Root Cause vs. Symptom:**
   - `ImportError` / `ModuleNotFoundError`: Check module path, `__init__.py` exports, circular imports between `app/models/`, `app/schemas/`, and `app/services/`, and `requirements.txt`.
   - `ValidationError` / `ResponseValidationError`: Compare the SQLAlchemy ORM return object against `app/schemas/` fields and `from_attributes=True` (`orm_mode`).
   - `OperationalError` / `IntegrityError`: Check SQLite vs. PostgreSQL dialect differences, nullable constraints, foreign keys, and transaction rollback handling.
3. **Minimal Surgical Fix:**
   - Change only the lines required to resolve the error.
   - **NEVER** refactor unrelated code, rename unrelated variables, or silence errors by deleting assertions/tests while fixing a build/test failure.
4. **Verify Immediately:** Re-run the exact failing command (`python -m pytest -q <test_file>`) after each fix before moving to the next error.
