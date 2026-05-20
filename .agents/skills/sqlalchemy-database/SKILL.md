# SQLAlchemy Database Skill

## Purpose
Rules for database modeling, migrations, and session management using SQLAlchemy 2.0.

## Rules
- Use SQLAlchemy 2.0 style (declarative base, mapped classes).
- Place models in `app/models/` and database configuration in `app/database/`.
- Use `Session` from `app.database.session.get_db` via `Depends`.
- Always `commit()` changes and `refresh()` models after creation/update.
- Use explicit relationships with `back_populates` where applicable.
- Index frequently queried columns (e.g., `version_number`, `is_latest`).
- Handle database connection errors gracefully in `main.py`.
- Prefer bulk operations or `flush()` for performance in complex transactions.

## Validation Checklist
- [ ] SQLAlchemy 2.0 syntax used correctly?
- [ ] DB session managed via `Depends(get_db)`?
- [ ] Commits and refreshes performed where needed?
- [ ] Foreign keys and relationships defined correctly?
- [ ] Queries are optimized and use indexes?
- [ ] Migrations (Alembic) reflect model changes?
