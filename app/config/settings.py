from pathlib import Path
from typing import Any, Dict, Literal, Optional
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

_BACKEND_DIR = Path(__file__).resolve().parents[2]
_ROOT_DIR = Path(__file__).resolve().parents[3]

from pydantic import Field, field_validator, model_validator
from pydantic_settings import BaseSettings, SettingsConfigDict


class Settings(BaseSettings):
    app_name: str = "devnexus-api"
    app_env: str = "development"
    app_host: str = "0.0.0.0"
    app_port: int = 8000
    database_url: str = "sqlite:///./dev-tool-platform.db"

    @field_validator("database_url")
    @classmethod
    def normalize_database_url(cls, v: str) -> str:
        if v.startswith("postgres://"):
            v = v.replace("postgres://", "postgresql://", 1)
        if v.startswith("postgresql://") and not v.startswith("postgresql+"):
            v = v.replace("postgresql://", "postgresql+psycopg://", 1)
        return v

    cors_origins: str = "http://localhost:3000,http://127.0.0.1:3000,https://hipppo.vercel.app"
    trusted_hosts: str = "localhost,127.0.0.1,testserver,devnexus-backend.onrender.com,dev-tool-platform-backend.onrender.com,*.onrender.com"
    max_request_body_bytes: int = 1_000_000
    github_org: str = "conghiep1997"
    github_repo: str = "b2r"
    github_release_asset_pattern: str = "Backlog2Redmine-v{version}.zip"

    ai_research_provider: str = "openai"
    openai_api_key: Optional[str] = None
    openai_research_model: str = "gpt-5"
    ai_research_timeout_seconds: float = 20.0
    ai_research_max_evidence_items: int = 10
    # AI Hub external identity verification. Production requires explicit values.
    ai_hub_auth_issuer: Optional[str] = None
    ai_hub_auth_audience: Optional[str] = None
    ai_hub_auth_jwks_url: Optional[str] = None
    ai_hub_auth_required: bool = True
    ai_hub_auth_clock_skew_seconds: int = 30
    ai_hub_admin_token_ttl_seconds: int = Field(default=3600, ge=60, le=86400)
    ai_hub_admin_workspace_name: str = "AI Hub Administration"
    ai_hub_admin_workspace_slug: str = "ai-hub-admin"
    database_reset_backup_dir: str = "./var/database-reset-backups"
    alembic_expected_head: str = "202611120001"
    faction_survival_ticket_secret: Optional[str] = None
    scheduler_secret: Optional[str] = None
    admin_api_key: Optional[str] = None
    realtime_mode: Literal["AUTO", "ON_DEMAND", "ALWAYS_ON", "MANUAL"] = "AUTO"
    app_timezone: str = "Asia/Ho_Chi_Minh"
    world_boss_wake_lead_seconds: int = Field(default=300, ge=0)
    world_boss_keepalive_interval_seconds: int = Field(default=600, ge=1)
    world_boss_grace_period_seconds: int = Field(default=300, ge=0)

    # Database connection pooling (PostgreSQL only; SQLite uses StaticPool)
    db_pool_size: int = Field(default=5, ge=1)
    db_max_overflow: int = Field(default=10, ge=0)
    db_pool_timeout: int = Field(default=30, ge=1)
    db_pool_recycle: int = Field(default=300, ge=60)

    # Valkey settings retained for backward-compatible config parsing (Phase 3.7 migration).
    # Distributed rate limiting and failed-login tracking now use PostgreSQL shared counters.
    valkey_url: Optional[str] = None
    valkey_connect_timeout: float = Field(default=2.0, ge=0.1, le=30.0)
    valkey_socket_timeout: float = Field(default=2.0, ge=0.1, le=30.0)
    valkey_max_connections: int = Field(default=50, ge=1, le=200)
    valkey_health_check_interval: int = Field(default=30, ge=5, le=300)
    # TLS settings retained for backward-compatible config parsing
    valkey_ssl_enabled: bool = False
    valkey_ssl_ca_certs: Optional[str] = None
    valkey_ssl_certfile: Optional[str] = None
    valkey_ssl_keyfile: Optional[str] = None
    valkey_ssl_cert_reqs: str = "required"  # none, optional, required

    # Trusted proxy configuration for correct client IP extraction (SEC-C5)
    # Comma-separated CIDR ranges of trusted reverse proxies
    # Example: "10.0.0.0/8,172.16.0.0/12,192.168.0.0/16"
    trusted_proxy_cidrs: str = ""

    # Batch 5: observability/operational controls (safe defaults)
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

    @field_validator("valkey_ssl_cert_reqs")
    @classmethod
    def validate_valkey_ssl_cert_reqs(cls, value: str) -> str:
        allowed = {"none", "optional", "required"}
        if value not in allowed:
            raise ValueError("VALKEY_SSL_CERT_REQS must be one of: none, optional, required")
        return value

    @field_validator("valkey_url")
    @classmethod
    def validate_valkey_url(cls, value: Optional[str]) -> Optional[str]:
        if value is not None:
            value = value.strip()
            if not value:
                return None
        return value

    # Valkey no longer required for distributed counters (Phase 3.7 PostgreSQL migration).

    ai_hub_session_cookie_name: str = "ai_hub_session"
    ai_hub_session_cookie_secure: bool = False
    ai_hub_session_cookie_samesite: str = "lax"
    session_cookie_name: str = "devnexus_session"

    # Love Lab (Xưởng tình yêu) access credentials
    love_lab_access_password: str = "1997"
    love_lab_secret_salt: str = "devnexus_love_lab_secret_salt_2026"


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
