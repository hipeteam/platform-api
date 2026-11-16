from pathlib import Path
from typing import Optional
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

_BACKEND_DIR = Path(__file__).resolve().parents[2]
_ROOT_DIR = Path(__file__).resolve().parents[3]

from pydantic import Field, SecretStr, field_validator
from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    app_name: str = "devnexus-api"
    app_env: str = "development"
    app_host: str = "0.0.0.0"
    app_port: int = 8000
    database_url_local: str = "sqlite:///./dev-tool-platform.db"
    database_url_production: Optional[str] = None
    # Accept DATABASE_URL as a fallback for production (common on Render/Heroku).
    database_url_env: Optional[str] = None
    admin_seed_password: Optional[SecretStr] = None

    @property
    def database_url(self) -> str:
        return self.get_database_url()

    def get_database_url(self) -> str:
        """Resolve the active database URL.

        In production, prefers DATABASE_URL_PRODUCTION, then falls back to
        DATABASE_URL (common on Render/Heroku). In development, uses the local
        SQLite file.
        """
        if self.app_env.lower() == "production":
            url = self.database_url_production or self.database_url_env
            if not url:
                raise RuntimeError(
                    "DATABASE_URL_PRODUCTION or DATABASE_URL must be set when APP_ENV=production"
                )
            return self._normalize_database_url(url)
        return self._normalize_database_url(self.database_url_local)

    @field_validator("database_url_local", "database_url_production", "database_url_env", mode="before")
    @classmethod
    def _normalize_database_url(cls, v: Optional[str]) -> Optional[str]:
        if v is None:
            return v
        if v.startswith("postgres://"):
            v = v.replace("postgres://", "postgresql://", 1)
        if v.startswith("postgresql://") and not v.startswith("postgresql+"):
            v = v.replace("postgresql://", "postgresql+psycopg://", 1)
        return v

    cors_origins: str = "http://localhost:3000,http://127.0.0.1:3000,https://hipppo.vercel.app"
    max_request_body_bytes: int = 1_000_000

    # AI Hub external identity verification (optional, production may configure)
    ai_hub_auth_required: bool = True
    ai_hub_admin_token_ttl_seconds: int = Field(default=3600, ge=60, le=86400)
    ai_hub_admin_workspace_name: str = "AI Hub Administration"
    ai_hub_admin_workspace_slug: str = "ai-hub-admin"
    alembic_expected_head: str = "202611150001"
    agentflow_runtime_jwt_secret: Optional[str] = None
    app_timezone: str = "Asia/Ho_Chi_Minh"

    # Database connection pooling (PostgreSQL only; SQLite uses StaticPool)
    db_pool_size: int = Field(default=5, ge=1)
    db_max_overflow: int = Field(default=10, ge=0)
    db_pool_timeout: int = Field(default=30, ge=1)
    db_pool_recycle: int = Field(default=300, ge=60)

    # Trusted proxy configuration for correct client IP extraction (SEC-C5)
    # Comma-separated CIDR ranges of trusted reverse proxies
    # Example: "10.0.0.0/8,172.16.0.0/12,192.168.0.0/16"
    trusted_proxy_cidrs: str = ""

    # Observability/operational controls (safe defaults)
    feature_structured_logging: bool = True
    feature_metrics_enabled: bool = False
    feature_compression_enabled: bool = True
    metrics_endpoint_enabled: bool = False
    compression_minimum_size: int = Field(default=500, ge=0)
    shutdown_timeout_seconds: float = Field(default=10.0, ge=0.1)
    log_format: str = "auto"  # auto|json|text
    log_level: str = "INFO"

    @field_validator("app_timezone")
    @classmethod
    def validate_app_timezone(cls, value: str) -> str:
        try:
            ZoneInfo(value)
        except ZoneInfoNotFoundError as exc:
            raise ValueError("APP_TIMEZONE must be a valid IANA timezone") from exc
        return value

    # Session cookie configuration
    session_cookie_name: str = "devnexus_session"
    ai_hub_session_cookie_name: str = "ai_hub_session"
    ai_hub_session_cookie_secure: bool = False
    ai_hub_session_cookie_samesite: str = "lax"

    # Love Lab (Xưởng tình yêu) access credentials
    # These MUST be set via environment variables; no default values are provided
    # to prevent accidental use of well-known credentials in production.
    love_lab_access_password: Optional[str] = None
    love_lab_secret_salt: Optional[str] = None

    # Gmail SMTP for transactional emails (forgot-password OTP etc.)
    # Use a Google App Password (16 chars) -- never your real Gmail password.
    smtp_host: str = "smtp.gmail.com"
    smtp_port: int = 587
    smtp_user: Optional[str] = None
    smtp_password: Optional[str] = None
    smtp_from_name: str = "DevNexus Support"
    frontend_url: str = "https://hipppo.vercel.app"

    model_config = SettingsConfigDict(env_file=(_BACKEND_DIR / ".env", _ROOT_DIR / ".env", ".env", "dev-backend/.env"), env_file_encoding="utf-8", extra="ignore")


settings = Settings()
