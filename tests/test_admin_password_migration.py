import importlib.util
import os
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest
from alembic.migration import MigrationContext
from alembic.operations import Operations
from app.config.settings import Settings
from pydantic import SecretStr
from sqlalchemy import create_engine, text

from app.services.system_user_passwords import verify_password


SEED_MIGRATION_PATH = (
    Path(__file__).resolve().parents[1]
    / "alembic"
    / "versions"
    / "202611130038_seed_initial_data.py"
)


def test_admin_seed_password_loads_from_env_file_as_secret(tmp_path):
    password = "Migration!Test_85River"
    env_file = tmp_path / ".env"
    env_file.write_text(f"ADMIN_SEED_PASSWORD={password}\n", encoding="utf-8")

    settings = Settings(_env_file=env_file, app_env="test")

    assert settings.admin_seed_password is not None
    assert settings.admin_seed_password.get_secret_value() == password
    assert password not in repr(settings)


def load_seed_migration():
    spec = importlib.util.spec_from_file_location("seed_initial_data_migration", SEED_MIGRATION_PATH)
    assert spec is not None and spec.loader is not None
    migration = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(migration)
    return migration


def test_admin_seed_migration_hashes_configured_password(monkeypatch):
    migration = load_seed_migration()
    password = "Migration!Test_85River"
    engine = create_engine("sqlite://")
    try:
        with engine.begin() as connection:
            connection.execute(text(
                "CREATE TABLE roles (id INTEGER PRIMARY KEY, code TEXT UNIQUE, name TEXT, description TEXT, permissions_json TEXT, is_system BOOLEAN)"
            ))
            connection.execute(text(
                "CREATE TABLE users (id TEXT PRIMARY KEY, username TEXT, email TEXT, display_name TEXT, password_hash TEXT, role TEXT, permissions_json TEXT, is_active BOOLEAN, starter_claimed BOOLEAN, password_must_change BOOLEAN)"
            ))
            connection.execute(text(
                "CREATE TABLE ai_hub_platform_quota_resets (id INTEGER PRIMARY KEY, platform_key TEXT UNIQUE, platform_name TEXT, timezone TEXT, note TEXT, source TEXT)"
            ))
            connection.execute(text(
                "CREATE TABLE battle_species_catalog (id TEXT PRIMARY KEY)"
            ))

            monkeypatch.setattr(migration, "op", Operations(MigrationContext.configure(connection)))
            monkeypatch.setattr(
                migration,
                "settings",
                SimpleNamespace(
                    app_env="production",
                    admin_seed_password=SecretStr(password),
                ),
            )

            migration.upgrade()

            row = connection.execute(
                text("SELECT password_hash, password_must_change FROM users WHERE username = 'admin'")
            ).one()
            assert verify_password(password, row.password_hash)
            assert not row.password_must_change
    finally:
        engine.dispose()


def test_admin_seed_migration_requires_password_in_production(monkeypatch):
    migration = load_seed_migration()
    engine = create_engine("sqlite://")
    try:
        with engine.begin() as connection:
            connection.execute(text(
                "CREATE TABLE roles (id INTEGER PRIMARY KEY, code TEXT UNIQUE, name TEXT, description TEXT, permissions_json TEXT, is_system BOOLEAN)"
            ))
            connection.execute(text(
                "CREATE TABLE users (id TEXT PRIMARY KEY, username TEXT, email TEXT, display_name TEXT, password_hash TEXT, role TEXT, permissions_json TEXT, is_active BOOLEAN, starter_claimed BOOLEAN, password_must_change BOOLEAN)"
            ))
            connection.execute(text(
                "CREATE TABLE ai_hub_platform_quota_resets (id INTEGER PRIMARY KEY, platform_key TEXT UNIQUE, platform_name TEXT, timezone TEXT, note TEXT, source TEXT)"
            ))
            connection.execute(text("CREATE TABLE battle_species_catalog (id TEXT PRIMARY KEY)"))
            monkeypatch.setattr(migration, "op", Operations(MigrationContext.configure(connection)))
            monkeypatch.setattr(
                migration,
                "settings",
                SimpleNamespace(app_env="production", admin_seed_password=None),
            )
            with pytest.raises(RuntimeError, match="ADMIN_SEED_PASSWORD must be set"):
                migration.upgrade()
    finally:
        engine.dispose()


def test_fresh_upgrade_in_production_requires_admin_seed_password(tmp_path):
    backend = Path(__file__).resolve().parents[1]
    database = tmp_path / "fresh.sqlite"
    env = os.environ.copy()
    env["DATABASE_URL_PRODUCTION"] = f"sqlite:///{database.as_posix()}"
    env["DATABASE_URL_LOCAL"] = f"sqlite:///{database.as_posix()}"
    env.pop("DATABASE_URL", None)
    env.pop("DATABASE_URL_ENV", None)
    env["APP_ENV"] = "production"
    env["ADMIN_SEED_PASSWORD"] = ""
    proc = subprocess.run(
        [sys.executable, "-m", "alembic", "upgrade", "202611130037"],
        cwd=backend,
        env=env,
        capture_output=True,
        text=True,
    )
    assert proc.returncode == 0, proc.stdout + proc.stderr
    proc = subprocess.run(
        [sys.executable, "-m", "alembic", "upgrade", "head"],
        cwd=backend,
        env=env,
        capture_output=True,
        text=True,
    )
    assert proc.returncode != 0
    assert "ADMIN_SEED_PASSWORD must be set" in (proc.stdout + proc.stderr)
