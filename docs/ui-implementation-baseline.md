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

The independent Node realtime runtime is maintained under `apps/realtime/`.
Run its commands from that directory: `npm ci`, `npm run typecheck`,
`npm test`, and `npm run build`.
