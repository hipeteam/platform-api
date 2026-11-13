# Implementation and validation baseline

Verified repository commands as of 2026-11-10:

| Purpose | Command | Notes |
|---|---|---|
| Install Python dependencies | `python -m pip install -r requirements.txt -r requirements-dev.txt` | Use the repository's Python manifests. |
| Run FastAPI locally | `python -m uvicorn main:app --reload` | Render runs `python -m uvicorn main:app --host 0.0.0.0 --port $PORT`. |
| Upgrade database schema | `python -m alembic upgrade head` | CI also validates downgrade and re-upgrade. |
| Format | Not configured | No Python formatter is configured in the repository. |
| Lint | Not configured | No Python linter is configured in the repository. |
| Type-check | Not configured | No Python type checker is configured in the repository. |
| Test backend | `python -m pytest -q -p no:cacheprovider tests` | This is the CI command. |

Realtime WebSocket endpoints are hosted by the FastAPI application in
`app/routes/faction_survival.py`, `app/routes/battle_pets.py`, and
`app/routes/slither_arena.py`. `app/routes/realtime_ops.py` handles the
authenticated scheduler wake hook. The former standalone Node/Fastify runtime
is retired; its Render deployment definition and CI job are removed.

## Auth unification (2026-11-13)

- `app/services/auth_service.py` (new): unified `login_user()` / `logout_user()` supporting both `pbkdf2` and `pbkdf2_sha256` hash formats, rate-limited via `AdminSessionVerifier`, single `devnexus_session` cookie.
- `app/schemas/auth.py` (new): `UnifiedLoginRequest`, `UnifiedLoginResponse`, `UnifiedLogoutResponse` schemas.
- `app/routes/auth.py` (new): `/auth/login`, `/auth/logout`, `/auth/me` routes.
- `app/routes/anima_accounts.py`: `login_account` delegates to `login_user()`; `LoginBody.username` max_length 32→120; `/forgot-password` returns generic 200; `_secret()` fail-fast outside dev/test.
- `app/services/ai_hub/security.py`: removed dead duplicate `raise`.
- `app/utils/datetime.py` (new): `utc_now_naive()` replaces all 19 `datetime.utcnow()` calls.
- Tests: 218 passed, 6 pre-existing migration failures (unchanged).
