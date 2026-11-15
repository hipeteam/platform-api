import os
from pathlib import Path
import subprocess
import sys

from sqlalchemy import create_engine, inspect, text


BACKEND = Path(__file__).parents[1]
HEAD = "202611150001"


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
    env.pop("DATABASE_URL", None)
    env.pop("DATABASE_URL_PRODUCTION", None)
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


def test_fresh_upgrade_and_downgrade_chain(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "head"], env)
    assert _get_version(database) == HEAD

    tables = _get_tables(database)
    assert {
        "roles",
        "users",
        "anima_cloud_saves",
        "versions",
        "version_changelog_items",
        "ai_hub_admin_sessions",
        "password_reset_tokens",
        "faction_survival_ticket_nonces",
        "rate_limit_events",
        "failed_login_counters",
        "happy_club_ticket_nonces",
        "happy_club_matches",
        "happy_club_match_players",
        "agentflow_runtimes",
        "agentflow_runtime_commands",
        "agentflow_agents",
        "agentflow_providers",
        "agentflow_workflows",
        "agentflow_runs",
        "agentflow_run_steps",
        "agentflow_approvals",
        "agentflow_workspaces",
        "agentflow_mcp_servers",
        "agentflow_skills",
        "agentflow_settings",
    }.issubset(tables)
    assert "password_must_change" in _get_columns(database, "users")

    engine = create_engine(f"sqlite:///{database.as_posix()}")
    try:
        with engine.connect() as connection:
            assert connection.execute(text("SELECT count(*) FROM roles")).scalar_one() == 4
            assert connection.execute(text("SELECT count(*) FROM users WHERE username='admin'")).scalar_one() == 1
    finally:
        engine.dispose()

    _run_alembic(["downgrade", "202611130037"], env)
    assert _get_version(database) == "202611130037"
    tables = _get_tables(database)
    assert "failed_login_counters" in tables
    assert "happy_club_ticket_nonces" not in tables
    assert "agentflow_runtimes" not in tables
    assert "agentflow_settings" not in tables
    engine = create_engine(f"sqlite:///{database.as_posix()}")
    try:
        with engine.connect() as connection:
            assert connection.execute(text("SELECT count(*) FROM roles")).scalar_one() == 0
            assert connection.execute(text("SELECT count(*) FROM users WHERE username='admin'")).scalar_one() == 0
    finally:
        engine.dispose()

    _run_alembic(["downgrade", "base"], env)
    tables = _get_tables(database)
    assert "users" not in tables
    assert "roles" not in tables
    assert "alembic_version" in tables


def test_downgrade_individual_table_steps(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "202611130037"], env)
    assert "failed_login_counters" in _get_tables(database)
    assert "rate_limit_events" in _get_tables(database)

    _run_alembic(["downgrade", "202611130036"], env)
    assert _get_version(database) == "202611130036"
    tables = _get_tables(database)
    assert "failed_login_counters" not in tables
    assert "rate_limit_events" in tables

    _run_alembic(["downgrade", "202611130035"], env)
    assert _get_version(database) == "202611130035"
    tables = _get_tables(database)
    assert "rate_limit_events" not in tables
    assert "faction_survival_ticket_nonces" in tables

    _run_alembic(["downgrade", "202611130034"], env)
    assert _get_version(database) == "202611130034"
    tables = _get_tables(database)
    assert "faction_survival_ticket_nonces" not in tables
    assert "password_reset_tokens" in tables

    _run_alembic(["downgrade", "202611130033"], env)
    assert _get_version(database) == "202611130033"
    tables = _get_tables(database)
    assert "password_reset_tokens" not in tables
    assert "ai_hub_admin_sessions" in tables


def test_upgrade_head_twice_is_stable(tmp_path):
    database, env = _fresh_db_env(tmp_path)
    _run_alembic(["upgrade", "head"], env)
    _run_alembic(["upgrade", "head"], env)
    assert _get_version(database) == HEAD
    engine = create_engine(f"sqlite:///{database.as_posix()}")
    try:
        with engine.connect() as connection:
            assert connection.execute(text("SELECT count(*) FROM roles WHERE is_system = true")).scalar_one() == 4
            assert connection.execute(text("SELECT count(*) FROM users WHERE id = 'usr_admin_root_1'")).scalar_one() == 1
    finally:
        engine.dispose()
