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

- `app/services/auth_service.py`: shared `login_user()` / `logout_user()` supports both `pbkdf2` and `pbkdf2_sha256` hashes and uses the shared session verifier.
- `POST /api/auth/login` is the sole login endpoint for player and admin clients. It accepts `username` (username or email), returns the common session and player fields, and provisions the AI Hub workspace for admin/owner users.
- Retired login routes: `/api/anima/accounts/login`, `/api/accounts/login`, and `/api/ai-hub/auth/login`. Frontend clients use `/api/auth/login`; account registration, profile, refresh, and logout routes remain available.
- `app/schemas/auth.py` defines the canonical request and response contracts.
- `app/routes/auth.py` is registered by `app/main.py`; the legacy route wrappers no longer register login handlers.
- Tests cover the common player/admin login flow and verify retired login paths return 404.
- SQLAlchemy failures during login or admin workspace/player response preparation return 503; invalid credentials remain 401 and unexpected failures remain generic 500s.
- Render starts with `python -m alembic upgrade head` and uses `/api/ready` as its health check so schema lag prevents the service from being marked ready.
