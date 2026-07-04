import importlib.util
from pathlib import Path

from alembic.migration import MigrationContext
from alembic.operations import Operations
from sqlalchemy import create_engine, inspect, text


def test_changelog_migration_and_single_latest_index() -> None:
    engine = create_engine("sqlite://")
    with engine.begin() as connection:
        connection.execute(text(
            "CREATE TABLE versions ("
            "id INTEGER PRIMARY KEY, name VARCHAR(100) NOT NULL, "
            "description TEXT, version_number VARCHAR(50) NOT NULL UNIQUE, "
            "is_latest BOOLEAN NOT NULL DEFAULT 0, release_date DATETIME, "
            "changelog JSON, download_url VARCHAR(500), "
            "created_at DATETIME, updated_at DATETIME)"
        ))
        connection.execute(
            text(
                "INSERT INTO versions (id, name, version_number, is_latest, changelog) "
                "VALUES (1, 'One', '1.0.0', 1, :items), "
                "(2, 'Two', '2.0.0', 1, :items)"
            ),
            {"items": '["Fixed one", {"text": "Added two", "type": "Added"}]'},
        )

        migration_path = Path(__file__).parents[1] / "alembic" / "versions" / "20260704090000_normalize_changelog_and_latest.py"
        spec = importlib.util.spec_from_file_location("migration_under_test", migration_path)
        assert spec and spec.loader
        migration = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(migration)
        migration.op = Operations(MigrationContext.configure(connection))
        migration.upgrade()

        assert "version_changelog_items" in inspect(connection).get_table_names()
        assert connection.execute(text("SELECT COUNT(*) FROM version_changelog_items")).scalar_one() == 4
        assert connection.execute(text("SELECT COUNT(*) FROM versions WHERE is_latest = 1")).scalar_one() == 1

    engine.dispose()
