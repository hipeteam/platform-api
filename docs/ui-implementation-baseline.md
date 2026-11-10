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
