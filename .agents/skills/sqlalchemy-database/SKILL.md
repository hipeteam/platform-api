---
name: sqlalchemy-database
description: "Work on SQLAlchemy models, sessions, queries, and Alembic migrations."
---

# SQLAlchemy Database (Backend)

## Name
sqlalchemy-database

## Description
Work on SQLAlchemy models, sessions, queries, and Alembic migrations.

## When To Use
- Changing `app/models/`, `app/database/`, `alembic/`, `migrate.py`, or DB scripts.
- Adding fields, relationships, indexes, constraints, or seed data.
- Debugging query behavior or transaction boundaries.

## Concise Rules
- Use `app.database.session.get_db` for request-scoped sessions.
- Keep models in `app/models/` and import `Base` from `app.database.base` where existing models do.
- Preserve `Version` and `VersionChangelogItem` relationship semantics and ordering.
- Update Alembic migrations when model schema changes.
- Keep `is_latest` changes atomic enough that only one latest version is expected.
- Use ORM queries consistently with existing service patterns.
- Do not use `Base.metadata.create_all()` as a production migration substitute.
- Avoid ad hoc SQL unless working on migration scripts.

## Validation Checklist
- Model changes have matching migration changes.
- Foreign keys, cascade rules, and indexes match access patterns.
- Writes commit once per service operation and refresh returned models when needed.
- SQLite local behavior and PostgreSQL deployment behavior are both considered.
- No local `.db` files or generated cache files are treated as source.
