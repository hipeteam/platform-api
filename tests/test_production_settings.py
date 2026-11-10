import pytest

from app.config.settings import Settings
from app.main import validate_production_settings


def test_non_production_keeps_local_defaults_allowed():
    validate_production_settings(Settings(_env_file=None, app_env="test"))


def test_production_rejects_fixture_mode():
    with pytest.raises(RuntimeError, match="CAPITAL_FLOW_READ_SOURCE=database"):
        validate_production_settings(Settings(_env_file=None, app_env="production", capital_flow_read_source="fixture", database_url="postgresql://db/app"))


def test_production_rejects_sqlite():
    with pytest.raises(RuntimeError, match="server database"):
        validate_production_settings(Settings(_env_file=None, app_env="production", capital_flow_read_source="database", database_url="sqlite:///prod.db"))


def test_production_requires_explicit_origins():
    with pytest.raises(RuntimeError, match="CORS_ORIGINS"):
        validate_production_settings(Settings(_env_file=None, app_env="production", capital_flow_read_source="database", database_url="postgresql://db/app", cors_origins="*"))


def test_production_requires_https_frontend_origin():
    with pytest.raises(RuntimeError, match="HTTPS frontend origin"):
        validate_production_settings(Settings(
            _env_file=None,
            app_env="production",
            capital_flow_read_source="database",
            database_url="postgresql://db/app",
            cors_origins="http://localhost:3000",
        ))


def test_production_requires_realtime_ticket_secret():
    with pytest.raises(RuntimeError, match="FACTION_SURVIVAL_TICKET_SECRET"):
        validate_production_settings(Settings(
            _env_file=None,
            app_env="production",
            capital_flow_read_source="database",
            database_url="postgresql://db/app",
            cors_origins="https://app.example.com",
        ))


def test_production_rejects_realtime_development_placeholder_secret():
    with pytest.raises(RuntimeError, match="FACTION_SURVIVAL_TICKET_SECRET"):
        validate_production_settings(Settings(
            _env_file=None,
            app_env="production",
            capital_flow_read_source="database",
            database_url="postgresql://db/app",
            cors_origins="https://app.example.com",
            faction_survival_ticket_secret="dev_fs_placeholder_32chars_secret!",
        ))


def test_production_requires_realtime_service_url():
    with pytest.raises(RuntimeError, match="FACTION_SURVIVAL_WS_URL"):
        validate_production_settings(Settings(
            _env_file=None,
            app_env="production",
            capital_flow_read_source="database",
            database_url="postgresql://db/app",
            cors_origins="https://app.example.com",
            faction_survival_ticket_secret="production-ticket-secret-with-32-chars",
        ))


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
    s = Settings(_env_file=None, database_url="postgres://user:pass@host:5432/db")
    assert s.database_url == "postgresql+psycopg://user:pass@host:5432/db"
