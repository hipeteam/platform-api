# Security Testing Skill (Backend)

## Purpose
Run static and dynamic security analysis against the DevNexus FastAPI backend: SAST with Semgrep, API contract testing with Schemathesis, and dependency vulnerability scanning.

## When to use
- Before merging authentication/authorization changes
- When auditing API endpoints for IDOR, broken access control, injection
- When verifying rate limiting, CORS, session management
- When scanning for secret exposure and insecure dependencies

## Prerequisites
- Python 3.14 with `pip`
- Backend running locally (for dynamic scans against authorized local/staging only)
- `requirements-dev.txt` installed (pytest, ruff, mypy)

## Commands
- `pip install semgrep schemathesis` — install security tools
- `semgrep --config auto --json -o semgrep-results.json .` — SAST scan (local only)
- `schemathesis run --base-url=http://localhost:8000/openapi.json <targets>` — API contract fuzzing (local only)
- `python -m pytest -q tests` — backend unit tests (includes auth/security tests)
- `ruff check .` — lint check
- `mypy .` — type check

## Rules
- Only scan local or authorized staging environments
- Do not run destructive scans against production
- Do not expose real secrets, tokens, or credentials in scan output
- Distinguish exploitable vulnerabilities from theoretical risks
- Provide reproducible evidence without modifying production data

## Backend security surface (known)
- Auth routes: `/api/auth/login`, `/api/auth/register`, `/api/auth/refresh`, `/api/auth/logout`, `/api/auth/me`, `/api/auth/forgot-password`, `/api/auth/reset-password`
- AI Hub admin: `/api/ai-hub/auth/login`, `/api/ai-hub/auth/logout`, `/api/ai-hub/auth/refresh`, `/api/ai-hub/auth/me`
- Rate limiting: `AUTH_ATTEMPTS` in-memory dict (anima_accounts.py:43), PostgreSQL shared counters (ai_hub security.py)
- CORS: environment-aware origins in `app/main.py`
- Session cookies: `set_session_cookie`, `delete_session_cookies` in `app/services/ai_hub/security.py`
- Password hashing: PBKDF2 with 120,000 iterations (anima_accounts.py), system user passwords in `app/services/system_user_passwords.py`

## Test coverage areas
- `tests/test_ai_hub_admin_auth.py` — AI Hub admin authentication
- `tests/test_ai_hub_security_boundary.py` — AI Hub security boundary
- `tests/test_anima_accounts.py` — Anima accounts auth
- `tests/test_anima_logout_auth001.py` — Logout auth
- `tests/test_auth_routes.py` — Auth routes
- `tests/test_cors.py` — CORS configuration