import os
from pathlib import Path
import subprocess
import sys

from sqlalchemy import create_engine, inspect, text


BACKEND = Path(__file__).parents[1]


def _run_alembic(command, env):
    return subprocess.run(
        [sys.executable, "-m", "alembic"] + command,
        cwd=BACKEND,
        env=env,
        check=True,
        capture_output=True,
        text=True,
    )


def _fresh_db_env(tmp_path):
    database = tmp_path / "test.sqlite"
    env = os.environ.copy()
    env["DATABASE_URL_LOCAL"] = f"sqlite:///{database.as_posix()}"
    env["DATABASE_RESET_BACKUP_DIR"] = str(tmp_path / "backups")
    env["APP_ENV"] = "test"
    env["ADMIN_SEED_PASSWORD"] = "Migration!Test_85River"
    return database, env


def _get_version(database):
    engine = create_engine(f"sqlite:///{database.as_posix()}")
    try:
        with engine.connect() as connection:
            return connection.execute(text("SELECT version_num FROM alembic_version")).scalar_one()
    finally:
        engine.dispose()


def _get_tables(database):
    engine = create_engine(f"sqlite:///{database.as_posix()}")
    try:
        with engine.connect() as connection:
            return set(inspect(connection).get_table_names())
    finally:
        engine.dispose()


def _get_columns(database, table_name):
    engine = create_engine(f"sqlite:///{database.as_posix()}")
    try:
        with engine.connect() as connection:
            return {column["name"] for column in inspect(connection).get_columns(table_name)}
    finally:
        engine.dispose()


def test_table_columns_are_created_with_their_tables(tmp_path):
    database, env = _fresh_db_env(tmp_path)

    _run_alembic(["upgrade", "202611100001"], env)
    assert "password_must_change" in _get_columns(database, "users")

    _run_alembic(["upgrade", "202611100005"], env)
    assert {
        "nonce",
        "expires_at",
        "player_id",
        "room_id",
        "preferred_role",
        "consumed_at",
    }.issubset(_get_columns(database, "faction_survival_ticket_nonces"))


def test_downgrade_preserves_creation_schema_until_table_is_dropped(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "head"], env)
    assert _get_version(database) == "202611130004"

    tables = _get_tables(database)
    assert "faction_survival_ticket_nonces" in tables

    _run_alembic(["downgrade", "202611100005"], env)
    assert _get_version(database) == "202611100005"
    assert {
        "player_id",
        "room_id",
        "preferred_role",
        "consumed_at",
    }.issubset(_get_columns(database, "faction_survival_ticket_nonces"))

    _run_alembic(["downgrade", "202611100004"], env)
    assert _get_version(database) == "202611100004"

    tables = _get_tables(database)
    assert "faction_survival_ticket_nonces" not in tables
    assert "password_reset_tokens" in tables


def test_downgrade_0004_to_0003_removes_password_reset_tokens(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "head"], env)

    _run_alembic(["downgrade", "202611100003"], env)
    assert _get_version(database) == "202611100003"

    tables = _get_tables(database)
    assert "password_reset_tokens" not in tables
    assert "ai_hub_admin_sessions" in tables


def test_downgrade_0003_to_0002_removes_ai_hub_admin_sessions(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "head"], env)

    _run_alembic(["downgrade", "202611100002"], env)
    assert _get_version(database) == "202611100002"

    tables = _get_tables(database)
    assert "ai_hub_admin_sessions" not in tables


def test_downgrade_0002_to_0001_removes_seeded_data(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "head"], env)

    _run_alembic(["downgrade", "202611100001"], env)
    assert _get_version(database) == "202611100001"

    engine = create_engine(f"sqlite:///{database.as_posix()}")
    try:
        with engine.connect() as connection:
            assert connection.execute(
                text("SELECT count(*) FROM users WHERE id = 'usr_admin_root_1'")
            ).scalar_one() == 0
            assert connection.execute(
                text("SELECT count(*) FROM roles WHERE is_system = true")
            ).scalar_one() == 0
            assert connection.execute(
                text(
                    "SELECT count(*) FROM ai_hub_platform_quota_resets "
                    "WHERE source = 'SYSTEM_DEFAULT'"
                )
            ).scalar_one() == 0
    finally:
        engine.dispose()


def test_full_downgrade_head_to_0001_step_by_step(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "head"], env)
    assert _get_version(database) == "202611130004"

    for target in ("202611100004", "202611100003", "202611100002", "202611100001"):
        _run_alembic(["downgrade", target], env)
        assert _get_version(database) == target

    tables = _get_tables(database)
    assert "roles" in tables
    assert "users" in tables
    assert "password_must_change" in _get_columns(database, "users")
    assert "versions" in tables
    assert "version_changelog_items" in tables
    assert "faction_survival_ticket_nonces" not in tables
    assert "password_reset_tokens" not in tables
    assert "ai_hub_admin_sessions" not in tables
