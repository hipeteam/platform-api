from typing import Any, Dict, Optional

from pydantic import SecretStr
from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    app_name: str = "dev-tool-platform-api"
    app_env: str = "development"
    app_host: str = "0.0.0.0"
    app_port: int = 8000
    database_url: str = "sqlite:///./dev-tool-platform.db"
    cors_origins: str = "http://localhost:3000,http://127.0.0.1:3000"
    cors_origin_regex: Optional[str] = None
    admin_api_key: Optional[SecretStr] = None
    github_org: str = "conghiep1997"
    github_repo: str = "Backlog2Redmine"
    github_release_asset_pattern: str = "Backlog2Redmine-v{version}.zip"
    google_drive_credentials: Optional[Dict[str, Any]] = None
    
    # Legacy field - no longer used but kept for backward compatibility
    google_drive_file_id: Optional[str] = None

    model_config = SettingsConfigDict(env_file=".env", env_file_encoding="utf-8")


settings = Settings()
