# Capital Flow Radar deployment

The backend repository includes a Docker Compose deployment with PostgreSQL, the FastAPI backend, persistent raw artifacts, and a one-shot ingestion scheduler. Build the frontend image separately from `platform-frontend/`.

## Start

Create a deployment-only `.env` beside `docker-compose.yml`:

```text
POSTGRES_PASSWORD=<strong-random-password>
CORS_ORIGINS=http://localhost
# Optional, only when research is activated:
# OPENAI_API_KEY=<secret>
```

Run `docker compose up --build` from `backend/`. The backend applies Alembic migrations before starting. Readiness is available at `/api/ready`; health is `/api/health`. In production, readiness also verifies that `alembic_version` equals `20260919110000`; an un-migrated database returns HTTP 503 with `DATABASE_MIGRATION_REQUIRED`.

For local seeded database E2E, run `python scripts/run_database_e2e.py` from `backend/`. It creates a temporary SQLite database, applies migrations, seeds recorded BIS/World Bank bytes through the persistence path, starts FastAPI and Vite in API mode, runs Chromium and 320px Playwright projects, then terminates processes and removes the temporary database/artifacts.

The runner uses ports 18000/13000 by default; override `CAPITAL_FLOW_E2E_BACKEND_PORT` and `CAPITAL_FLOW_E2E_FRONTEND_PORT` when needed.

The scheduler command is intentionally one-shot. Run it from cron, Windows Task Scheduler, or a container scheduler with `docker compose run --rm scheduler`; the scheduler lock prevents overlapping cycles. Use `--dry-run` when validating configuration. Scheduler timestamps are UTC; inspect the last state with `python scripts/schedule_capital_flow.py --status --state-path ./var/capital-flow-scheduler.json`.

## Operations

- Never commit `.env`, API keys, or database passwords.
- Back up the `postgres-data` volume and the `raw-artifacts` volume together; provenance must not be separated from its raw artifacts.
- Retain raw artifacts and ingestion logs according to the organization’s retention policy; do not delete artifacts still referenced by observations or evidence.
- Capital Flow API reads are database-backed by default. Production mode never falls back to fixtures; fixture mode is only explicitly enabled by tests.
- Configure `OPENAI_API_KEY` only to activate research; without it the UI reports `CONFIGURATION_REQUIRED`.
- PostgreSQL has not been executed in this environment; run the compose health checks before declaring deployment verified.
