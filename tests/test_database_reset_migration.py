import hashlib
import importlib.util
import json
from pathlib import Path
import os
import subprocess
import sys

import pytest
from sqlalchemy.exc import IntegrityError

from alembic.migration import MigrationContext
from alembic.operations import Operations
from sqlalchemy import create_engine, inspect, text


def test_reset_backup_migration_preserves_only_versions_and_changelog(tmp_path):
    engine = create_engine("sqlite://")
    with engine.connect() as connection:
        connection.connection.driver_connection.execute("PRAGMA foreign_keys=OFF")
        connection.execute(text("CREATE TABLE alembic_version (version_num VARCHAR(255) PRIMARY KEY)"))
        connection.execute(text("INSERT INTO alembic_version VALUES ('20261109110000')"))
        connection.execute(text("CREATE TABLE versions (id INTEGER PRIMARY KEY, name TEXT NOT NULL, version_number TEXT NOT NULL, is_latest BOOLEAN, release_date DATETIME, download_url TEXT, created_at DATETIME, updated_at DATETIME)"))
        connection.execute(text("INSERT INTO versions (id,name,version_number,is_latest) VALUES (7,'B2R','2.0',1)"))
        connection.execute(text("CREATE TABLE version_changelog_items (id INTEGER PRIMARY KEY, version_id INTEGER, type TEXT, text TEXT, level INTEGER, order_index INTEGER)"))
        connection.execute(text("INSERT INTO version_changelog_items VALUES (9,7,'Added','saved',0,0)"))
        connection.execute(text("CREATE TABLE user_identities (id INTEGER PRIMARY KEY, subject TEXT)"))
        connection.execute(text("INSERT INTO user_identities VALUES (1,'must-be-removed')"))
        connection.execute(text("CREATE TABLE child_rows (id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES user_identities(id))"))
        connection.execute(text("INSERT INTO child_rows VALUES (1,1)"))

        migration_path = Path(__file__).parents[1] / "alembic" / "versions" / "20261109120000_reset_database_to_b2r.py"
        spec = importlib.util.spec_from_file_location("database_reset_migration", migration_path)
        assert spec and spec.loader
        migration = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(migration)
        migration.op = Operations(MigrationContext.configure(connection))
        migration.os.environ["DATABASE_RESET_BACKUP_DIR"] = str(tmp_path)
        migration.upgrade()
        connection.commit()
        backup_path = tmp_path / "database-reset-20261109120000.json"
        first_backup = backup_path.read_text(encoding="utf-8")

        tables = set(inspect(connection).get_table_names())
        assert tables == {"alembic_version", "versions", "version_changelog_items"}
        assert connection.execute(text("SELECT id, product_slug, version_number FROM versions")).one() == (7, "backlog2redmine", "2.0")
        assert connection.execute(text("SELECT text FROM version_changelog_items")).scalar_one() == "saved"
        assert connection.execute(text("SELECT version_num FROM alembic_version")).scalar_one() == "20261109110000"

        connection.execute(text("UPDATE alembic_version SET version_num='20261109120000'"))
        migration.upgrade()
        assert set(inspect(connection).get_table_names()) == {"alembic_version", "versions", "version_changelog_items"}

    backup_path.write_text(first_backup, encoding="utf-8")
    backup = json.loads(first_backup)
    serialized = json.dumps(backup["payload"], ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    assert backup["sha256"] == hashlib.sha256(serialized.encode("utf-8")).hexdigest()
    assert backup["payload"]["tables"]["user_identities"][0]["subject"] == "must-be-removed"
    engine.dispose()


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
        assert {"alembic_version", "versions", "version_changelog_items", "ai_hub_platform_quota_resets", "user_pets", "battle_pvp_matches", "slither_score_records", "anima_cloud_saves", "observations", "system_users"}.issubset(tables)
        assert connection.execute(text("SELECT version_num FROM alembic_version")).scalar_one() == "20261109140000"
        connection.execute(text(
            "INSERT INTO versions (name, version_number, product_slug, is_latest) "
            "VALUES ('Release one', '1.0.0', 'backlog2redmine', 1)"
        ))
        connection.commit()
        with pytest.raises(IntegrityError):
            connection.execute(text(
                "INSERT INTO versions (name, version_number, product_slug, is_latest) "
                "VALUES ('Release two', '2.0.0', 'backlog2redmine', 1)"
            ))
        connection.rollback()
    migrated.dispose()


def test_feature_schema_upgrade_keeps_existing_b2r_rows(tmp_path):
    backend = Path(__file__).parents[1]
    database = tmp_path / "existing-b2r.sqlite"
    database_url = f"sqlite:///{database.as_posix()}"
    existing = create_engine(database_url)
    with existing.begin() as connection:
        connection.execute(text("CREATE TABLE alembic_version (version_num VARCHAR(255) PRIMARY KEY)"))
        connection.execute(text("INSERT INTO alembic_version VALUES ('20261109120000')"))
        connection.execute(text("CREATE TABLE versions (id INTEGER PRIMARY KEY, product_slug VARCHAR(100) NOT NULL, name VARCHAR(100) NOT NULL, description TEXT, version_number VARCHAR(50) NOT NULL, is_latest BOOLEAN, release_date DATETIME, download_url VARCHAR(500), created_at DATETIME, updated_at DATETIME)"))
        connection.execute(text("INSERT INTO versions (id, product_slug, name, version_number, is_latest) VALUES (41, 'backlog2redmine', 'B2R', '9.9.9', 1)"))
        connection.execute(text("CREATE TABLE version_changelog_items (id INTEGER PRIMARY KEY, version_id INTEGER NOT NULL, type VARCHAR(50), text TEXT NOT NULL, level INTEGER, order_index INTEGER)"))
        connection.execute(text("INSERT INTO version_changelog_items VALUES (72, 41, 'Fixed', 'Preserve this release note', 0, 0)"))
    existing.dispose()

    env = os.environ.copy()
    env["DATABASE_URL"] = database_url
    env["DATABASE_RESET_BACKUP_DIR"] = str(tmp_path / "backups")
    subprocess.run(
        [sys.executable, "-m", "alembic", "upgrade", "head"],
        cwd=backend,
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )

    upgraded = create_engine(database_url)
    with upgraded.connect() as connection:
        tables = set(inspect(connection).get_table_names())
        assert {"versions", "version_changelog_items", "ai_hub_platform_quota_resets", "user_pets", "battle_pvp_matches", "slither_score_records", "anima_cloud_saves", "observations", "system_users"}.issubset(tables)
        assert connection.execute(text("SELECT version_number FROM versions WHERE id=41")).scalar_one() == "9.9.9"
        assert connection.execute(text("SELECT text FROM version_changelog_items WHERE id=72")).scalar_one() == "Preserve this release note"
        assert connection.execute(text("SELECT version_num FROM alembic_version")).scalar_one() == "20261109140000"
    upgraded.dispose()
