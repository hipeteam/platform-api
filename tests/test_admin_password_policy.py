import pytest

from app.config.settings import Settings, validate_admin_password


@pytest.mark.parametrize("password", ["123456", "password", "admin123", "qwerty123", "Welcome123!"])
def test_common_admin_passwords_are_rejected(password):
    with pytest.raises(ValueError):
        validate_admin_password(password)


def test_strong_admin_password_is_accepted():
    assert validate_admin_password("OakRiver!72Cobalt_Sun") == "OakRiver!72Cobalt_Sun"


def test_admin_password_setting_rejects_common_password():
    with pytest.raises(ValueError):
        Settings(_env_file=None, ai_hub_dev_admin_password="password")


def test_weak_admin_password_requires_explicit_dev_override():
    settings = Settings(
        _env_file=None,
        app_env="local",
        ai_hub_dev_admin_enabled=True,
        ai_hub_dev_admin_allow_weak_password=True,
        ai_hub_dev_admin_password="gain3",
    )
    assert settings.ai_hub_dev_admin_password == "gain3"


def test_production_rejects_weak_admin_password_override():
    settings = Settings(
        _env_file=None,
        app_env="production",
        database_url="postgresql://db.example/app",
        cors_origins="https://app.example.com",
        ai_hub_dev_admin_allow_weak_password=True,
    )
    from app.main import validate_production_settings

    with pytest.raises(RuntimeError, match="AI_HUB_DEV_ADMIN_ALLOW_WEAK_PASSWORD"):
        validate_production_settings(settings)
