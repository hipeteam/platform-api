import pytest

from app.config.settings import Settings
from app.main import validate_production_settings


def test_non_production_keeps_local_defaults_allowed():
    validate_production_settings(Settings(_env_file=None, app_env="test"))


def test_production_rejects_sqlite():
    with pytest.raises(RuntimeError, match="server database"):
        validate_production_settings(Settings(_env_file=None, app_env="production", database_url_production="sqlite:///prod.db"))


def test_production_requires_explicit_origins():
    with pytest.raises(RuntimeError, match="CORS_ORIGINS"):
        validate_production_settings(Settings(_env_file=None, app_env="production", database_url_production="postgresql://db/app", cors_origins="*"))


def test_production_requires_https_frontend_origin():
    with pytest.raises(RuntimeError, match="HTTPS frontend origin"):
        validate_production_settings(Settings(
            _env_file=None,
            app_env="production",
            database_url_production="postgresql://db/app",
            cors_origins="http://localhost:3000",
        ))


def _production_settings() -> Settings:
    return Settings(
        _env_file=None,
        app_env="production",
        database_url_production="postgresql://db/app",
        cors_origins="https://app.example.com",
    )


def test_production_settings_valid_without_realtime_or_ticket_secrets():
    validate_production_settings(_production_settings())


def test_cors_middleware_allows_only_configured_origins():
    from starlette.testclient import TestClient
    from app.main import create_app
    from app.database.session import engine

    test_settings = Settings(
        _env_file=None,
        app_env="test",
        cors_origins="https://hipppo.vercel.app/",
    )
    test_app = create_app(app_settings=test_settings, db_engine=engine)
    client = TestClient(test_app)

    # Allowed host with trailing-slash normalized origin
    resp_ok = client.get("/api/health", headers={"host": "dev-tool-platform-backend.onrender.com", "origin": "https://hipppo.vercel.app"})
    assert resp_ok.status_code == 200
    assert resp_ok.headers.get("access-control-allow-origin") == "https://hipppo.vercel.app"

    resp_untrusted = client.get("/api/health", headers={"origin": "https://other.example.com"})
    assert resp_untrusted.status_code == 200
    assert "access-control-allow-origin" not in resp_untrusted.headers


def test_database_url_normalizes_legacy_postgres_prefix():
    s = Settings(_env_file=None, database_url_local="postgres://user:pass@host:5432/db")
    assert s.database_url == "postgresql+psycopg://user:pass@host:5432/db"
