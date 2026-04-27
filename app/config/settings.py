from pydantic_settings import BaseSettings, SettingsConfigDict
from typing import Optional, Dict, Any
import json


class Settings(BaseSettings):
    app_name: str = "dev-tool-platform-api"
    app_env: str = "development"
    app_host: str = "0.0.0.0"
    app_port: int = 8000
    database_url: str = "sqlite:///./dev-tool-platform.db"
    google_drive_credentials_json: Optional[str] = None

    @property
    def google_drive_credentials(self) -> Optional[Dict[str, Any]]:
        if not self.google_drive_credentials_json:
            return None
        try:
            return json.loads(self.google_drive_credentials_json)
        except json.JSONDecodeError:
            return None

    model_config = SettingsConfigDict(env_file=".env", env_file_encoding="utf-8")


settings = Settings()
