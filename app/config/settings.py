from pathlib import Path
from typing import Any, Dict, Literal, Optional
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

_BACKEND_DIR = Path(__file__).resolve().parents[2]
_ROOT_DIR = Path(__file__).resolve().parents[3]

from pydantic import Field, field_validator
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
    capital_flow_raw_storage_root: str = "./var/capital-flow-artifacts"
    capital_flow_http_timeout_seconds: float = 20.0
    capital_flow_http_max_bytes: int = 20_000_000
    capital_flow_user_agent: str = "CapitalFlowRadar/1.0 (+https://localhost)"
    bis_api_base_url: str = "https://stats.bis.org/api/v2"
    bis_dataflow_id: str = "WS_LBS_D_PUB"
    bis_dataflow_agency: str = "BIS"
    bis_dataflow_version: str = "1.0"
    bis_series_key: Optional[str] = "Q.S.L.B.TO1.A.5J.A.5A.H.VN.N"
    imf_api_base_url: str = "https://data.imf.org"
    imf_access_status: str = "AUTH_REQUIRED"
    treasury_tic_data_url: Optional[str] = None
    cftc_cot_data_url: Optional[str] = None
    vietnam_fia_data_url: Optional[str] = None
    unctad_fdi_data_url: Optional[str] = None
    # Runtime reads are database-backed by default. Tests may explicitly opt into fixtures.
    capital_flow_read_source: str = "database"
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
    alembic_expected_head: str = "202611100005"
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

    @field_validator("app_timezone")
    @classmethod
    def validate_app_timezone(cls, value: str) -> str:
        try:
            ZoneInfo(value)
        except ZoneInfoNotFoundError as exc:
            raise ValueError("APP_TIMEZONE must be a valid IANA timezone") from exc
        return value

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
