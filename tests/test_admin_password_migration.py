import importlib.util
from pathlib import Path
from types import SimpleNamespace

import pytest
from alembic.migration import MigrationContext
from alembic.operations import Operations
from app.config.settings import Settings
from pydantic import SecretStr
from sqlalchemy import create_engine, text

from app.services.system_user_passwords import verify_password


MIGRATION_PATH = (
    Path(__file__).resolve().parents[1]
    / "alembic"
    / "versions"
    / "202611130004_admin_password_from_env.py"
)


def test_admin_seed_password_loads_from_env_file_as_secret(tmp_path):
    password = "Migration!Test_85River"
    env_file = tmp_path / ".env"
    env_file.write_text(f"ADMIN_SEED_PASSWORD={password}\n", encoding="utf-8")

    settings = Settings(_env_file=env_file, app_env="test")

    assert settings.admin_seed_password is not None
    assert settings.admin_seed_password.get_secret_value() == password
    assert password not in repr(settings)


def load_migration():
    spec = importlib.util.spec_from_file_location("admin_password_migration", MIGRATION_PATH)
    assert spec is not None and spec.loader is not None
    migration = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(migration)
    return migration


def test_admin_password_migration_hashes_configured_password(monkeypatch):
    migration = load_migration()
    password = "Migration!Test_85River"
    engine = create_engine("sqlite://")
    try:
        with engine.begin() as connection:
            connection.execute(text(
                "CREATE TABLE users (id TEXT PRIMARY KEY, username TEXT, password_hash TEXT, "
                "password_must_change BOOLEAN)"
            ))
            connection.execute(text(
                "INSERT INTO users VALUES ('admin-id', 'admin', 'old-hash', true)"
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


def test_admin_password_migration_requires_password_in_production(monkeypatch):
    migration = load_migration()
    monkeypatch.setattr(
        migration,
        "settings",
        SimpleNamespace(app_env="production", admin_seed_password=None),
    )

    with pytest.raises(RuntimeError, match="ADMIN_SEED_PASSWORD must be set"):
        migration.upgrade()
