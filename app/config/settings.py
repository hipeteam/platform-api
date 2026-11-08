from typing import Any, Dict, Optional

from pydantic import Field, field_validator
from pydantic_settings import BaseSettings, SettingsConfigDict


COMMON_ADMIN_PASSWORDS = {
    "123456", "123456789", "12345678", "1234567890", "password", "password1",
    "admin", "admin123", "administrator", "qwerty", "qwerty123", "letmein",
    "welcome", "welcome123", "iloveyou", "abc123", "changeme", "passw0rd",
    "111111", "000000", "123123", "root", "toor", "test", "guest",
}


def validate_admin_password(password: str | None) -> str | None:
    if password is None:
        return None
    candidate = password.strip()
    if not candidate:
        return None
    normalized = candidate.lower()
    if len(candidate) < 14:
        raise ValueError("AI_HUB_DEV_ADMIN_PASSWORD must be at least 14 characters")
    if normalized in COMMON_ADMIN_PASSWORDS or any(
        common in normalized for common in ("password", "admin", "qwerty", "letmein", "welcome", "changeme", "iloveyou")
    ):
        raise ValueError("AI_HUB_DEV_ADMIN_PASSWORD is a commonly used password")
    if len(set(normalized)) < 7:
        raise ValueError("AI_HUB_DEV_ADMIN_PASSWORD must use more varied characters")
    return candidate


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
    cors_origin_regex: Optional[str] = r"^https://.*\.vercel\.app$"
    trusted_hosts: str = "localhost,127.0.0.1,testserver,devnexus-backend.onrender.com,dev-tool-platform-backend.onrender.com,*.onrender.com"
    max_request_body_bytes: int = 1_000_000
    github_org: str = "conghiep1997"
    github_repo: str = "b2r"
    github_release_asset_pattern: str = "Backlog2Redmine-v{version}.zip"
    google_drive_credentials: Optional[Dict[str, Any]] = None
    
    # Legacy field - no longer used but kept for backward compatibility
    google_drive_file_id: Optional[str] = None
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
    # Local-only test login. Keep disabled unless explicitly enabled in development/test.
    ai_hub_dev_admin_enabled: bool = False
    ai_hub_dev_admin_username: str = "admin"
    ai_hub_dev_admin_allow_weak_password: bool = False
    ai_hub_dev_admin_password: Optional[str] = None
    ai_hub_dev_admin_token_ttl_seconds: int = Field(default=3600, ge=60, le=86400)
    ai_hub_dev_admin_workspace_name: str = "AI Hub Development"
    ai_hub_dev_admin_workspace_slug: str = "ai-hub-development"
    database_reset_backup_dir: str = "./var/database-reset-backups"
    alembic_expected_head: str = "20261109130000"

    @field_validator("ai_hub_dev_admin_password")
    @classmethod
    def validate_admin_password_setting(cls, value: str | None, info) -> str | None:
        if info.data.get("ai_hub_dev_admin_allow_weak_password", False):
            return value
        return validate_admin_password(value)
    ai_hub_session_cookie_name: str = "ai_hub_session"
    ai_hub_session_cookie_secure: bool = False
    ai_hub_session_cookie_samesite: str = "lax"

    # Love Lab (Xưởng tình yêu) access credentials
    love_lab_access_password: str = "1997"
    love_lab_secret_salt: str = "devnexus_love_lab_secret_salt_2026"

    model_config = SettingsConfigDict(env_file=".env", env_file_encoding="utf-8", extra="ignore")


settings = Settings()
