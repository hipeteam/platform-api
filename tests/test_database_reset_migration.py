import os
from pathlib import Path
import subprocess
import sys

import pytest
from sqlalchemy import create_engine, inspect, text


def test_fresh_database_upgrade_creates_complete_feature_schema(tmp_path):
    backend = Path(__file__).parents[1]
    database = tmp_path / "fresh.sqlite"
    env = os.environ.copy()
    env["DATABASE_URL"] = f"sqlite:///{database.as_posix()}"
    env["DATABASE_RESET_BACKUP_DIR"] = str(tmp_path / "backups")
    env["APP_ENV"] = "test"
    for _ in range(2):
        subprocess.run(
            [sys.executable, "-m", "alembic", "upgrade", "head"],
            cwd=backend,
            env=env,
            check=True,
            capture_output=True,
            text=True,
        )

    migrated = create_engine(f"sqlite:///{database.as_posix()}")
    with migrated.connect() as connection:
        tables = set(inspect(connection).get_table_names())
        assert {
            "alembic_version",
            "versions",
            "version_changelog_items",
            "roles",
            "users",
            "anima_cloud_saves",
            "ai_hub_platform_quota_resets",
            "ai_hub_admin_sessions",
            "ai_hub_user_quotas",
            "battle_species_catalog",
            "password_reset_tokens",
        }.issubset(tables)
        assert connection.execute(text("SELECT version_num FROM alembic_version")).scalar_one() == "202611100005"
        # Verify seeded data
        assert connection.execute(text("SELECT count(*) FROM roles")).scalar_one() == 3
        assert connection.execute(text("SELECT count(*) FROM users WHERE username='admin'")).scalar_one() == 1
        from app.routes.anima_accounts import verify_password

        admin_hash = connection.execute(
            text("SELECT password_hash FROM users WHERE username='admin'")
        ).scalar_one()
        assert verify_password("123456@Qwerty", admin_hash)
    migrated.dispose()
