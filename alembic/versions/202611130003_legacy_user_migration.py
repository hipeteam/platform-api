"""legacy user data migration: copy anima_players / system_users to users

Revision ID: 202611130003
Revises: 202611130002
Create Date: 2026-11-13

This migration copies legacy user data from anima_players and system_users
tables (if they exist) into the unified users table. It is idempotent —
rows that already exist in users are skipped.

Legacy hash formats supported:
  - pbkdf2$<salt>.<digest>  (anima_accounts legacy, 120_000 iterations)
  - pbkdf2_sha256$<iter>$<salt>$<digest>  (system_users, 600_000 iterations)
"""

import sqlalchemy as sa
from alembic import op

revision = "202611130003"
down_revision = "202611130002"
branch_labels = None
depends_on = None


def _table_exists(bind, table_name: str) -> bool:
    inspector = sa.inspect(bind)
    return inspector.has_table(table_name)


def _column_exists(bind, table_name: str, column_name: str) -> bool:
    try:
        cols = {c["name"] for c in bind.dialect.get_columns(bind, table_name)}
        return column_name in cols
    except Exception:
        return False


def upgrade() -> None:
    bind = op.get_bind()

    if not _table_exists(bind, "users"):
        return

    # ------------------------------------------------------------------ #
    # 1. Migrate from anima_players (legacy player table)                 #
    # ------------------------------------------------------------------ #
    if _table_exists(bind, "anima_players"):
        # Determine available columns in anima_players
        cols = {c["name"] for c in bind.dialect.get_columns(bind, "anima_players")}
        has_pmchange = "password_must_change" in cols

        select_cols = [
            "id", "username", "email", "display_name", "password_hash",
            "role", "permissions_json", "is_active", "starter_claimed",
            "last_login_at", "created_at",
        ]
        # Only select columns that actually exist
        available_cols = [c for c in select_cols if c in cols]

        rows = bind.execute(
            sa.text(
                f"SELECT {', '.join(available_cols)} FROM anima_players"
            )
        ).fetchall()

        for row in rows:
            row_dict = dict(zip(available_cols, row))
            existing = bind.execute(
                sa.text("SELECT id FROM users WHERE id = :id"),
                {"id": row_dict["id"]},
            ).first()
            if existing:
                continue

            # Build INSERT dynamically based on available columns
            insert_cols = ["id", "username", "email", "display_name", "password_hash",
                           "role", "permissions_json", "is_active", "starter_claimed",
                           "last_login_at", "created_at"]
            insert_placeholders = [f":{c}" for c in insert_cols]

            # password_must_change: default to true for migrated legacy users
            # so they are forced to set a new password.
            if has_pmchange:
                insert_cols.append("password_must_change")
                insert_placeholders.append(":password_must_change")

            bind.execute(
                sa.text(
                    f"INSERT INTO users ({', '.join(insert_cols)}) "
                    f"VALUES ({', '.join(insert_placeholders)})"
                ),
                {
                    **row_dict,
                    "password_must_change": True,
                },
            )

    # ------------------------------------------------------------------ #
    # 2. Migrate from system_users (legacy admin table)                   #
    # ------------------------------------------------------------------ #
    if _table_exists(bind, "system_users"):
        cols = {c["name"] for c in bind.dialect.get_columns(bind, "system_users")}
        has_pmchange = "password_must_change" in cols

        select_cols = [
            "id", "username", "email", "display_name", "password_hash",
            "role", "permissions_json", "is_active", "last_login_at", "created_at",
        ]
        available_cols = [c for c in select_cols if c in cols]

        rows = bind.execute(
            sa.text(
                f"SELECT {', '.join(available_cols)} FROM system_users"
            )
        ).fetchall()

        for row in rows:
            row_dict = dict(zip(available_cols, row))
            existing = bind.execute(
                sa.text("SELECT id FROM users WHERE id = :id"),
                {"id": row_dict["id"]},
            ).first()
            if existing:
                continue

            insert_cols = ["id", "username", "email", "display_name", "password_hash",
                           "role", "permissions_json", "is_active",
                           "last_login_at", "created_at"]
            insert_placeholders = [f":{c}" for c in insert_cols]

            if has_pmchange:
                insert_cols.append("password_must_change")
                insert_placeholders.append(":password_must_change")

            bind.execute(
                sa.text(
                    f"INSERT INTO users ({', '.join(insert_cols)}) "
                    f"VALUES ({', '.join(insert_placeholders)})"
                ),
                {
                    **row_dict,
                    "password_must_change": True,
                },
            )

    # ------------------------------------------------------------------ #
    # 3. Ensure anima_cloud_saves references valid users                   #
    #    (No action needed if FK is CASCADE; just verify integrity.)      #
    # ------------------------------------------------------------------ #


def downgrade() -> None:
    # This migration is not reversible — legacy tables may already be dropped.
    pass