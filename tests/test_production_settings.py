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


def test_production_requires_explicit_hosts_and_origins():
    with pytest.raises(RuntimeError, match="TRUSTED_HOSTS"):
        validate_production_settings(Settings(_env_file=None, app_env="production", capital_flow_read_source="database", database_url="postgresql://db/app", trusted_hosts="*"))
