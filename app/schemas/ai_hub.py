from datetime import datetime, timezone
from typing import Literal

from pydantic import BaseModel, ConfigDict, Field, field_validator, model_validator

from app.models.user import RoleCode

# Valid role codes — must stay in sync with the roles table seed and the
# is_admin_identity() helper in app/services/ai_hub/security.py.
VALID_ROLE_CODES = tuple(r.value for r in RoleCode)


class AdminRefreshResponse(BaseModel):
    access_token: str
    token_type: Literal["bearer"] = "bearer"
    expires_in: int


class CurrentIdentityResponse(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    issuer: str
    subject: str
    email: str | None = None
    display_name: str | None = None
    roles: list[str] = []
    scopes: list[str] = []


class UsageEventResponse(BaseModel):
    id: int
    workspace_id: int
    provider_id: int | None
    account_id: int | None
    model: str
    source: str
    input_tokens: int | None
    output_tokens: int | None
    estimated_cost: float | None
    status: str
    request_id: str | None

    model_config = ConfigDict(from_attributes=True)


class ProviderResponse(BaseModel):
    id: int
    key: str
    display_name: str
    enabled: bool
    capabilities_json: dict
    model_config = ConfigDict(from_attributes=True)


class ProviderModelResponse(BaseModel):
    id: int
    provider_id: int
    model_key: str
    display_name: str | None = None
    alias: str | None = None
    enabled: bool
    input_price_per_1m: float | None = None
    output_price_per_1m: float | None = None
    context_window: int | None = None
    model_config = ConfigDict(from_attributes=True)


class ProviderModelUpsertRequest(BaseModel):
    display_name: str | None = Field(default=None, max_length=255)
    alias: str | None = Field(default=None, max_length=160)
    enabled: bool = True
    input_price_per_1m: float | None = Field(default=None, ge=0)
    output_price_per_1m: float | None = Field(default=None, ge=0)
    context_window: int | None = Field(default=None, ge=1, le=10_000_000)


class AccountCreateRequest(BaseModel):
    workspace_id: int
    provider_id: int
    name: str = Field(min_length=1, max_length=255)
    secret_ref: str = Field(min_length=1, max_length=500)


class AccountResponse(BaseModel):
    id: int
    workspace_id: int
    provider_id: int
    name: str
    state: str
    enabled: bool
    credential_status: str


class ActivityEventResponse(BaseModel):
    id: int
    workspace_id: int
    action: str
    resource_type: str
    resource_id: str | None
    request_id: str | None
    created_at: object
    model_config = ConfigDict(from_attributes=True)


class RoutingPolicyResponse(BaseModel):
    id: int
    workspace_id: int
    provider_id: int
    mode: str
    allow_fallback: bool
    model_config = ConfigDict(from_attributes=True)


class RoutingPolicyRequest(BaseModel):
    workspace_id: int
    provider_id: int
    mode: str = Field(pattern="^(MANUAL|STICKY|HEALTH_AWARE|POLICY_AWARE)$")
    allow_fallback: bool = False


class GatewayKeyCreateRequest(BaseModel):
    workspace_id: int
    name: str = Field(min_length=1, max_length=255)
    scopes: list[str] = Field(min_length=1)
    expires_at: object | None = None


class GatewayKeyCreateResponse(BaseModel):
    id: int
    name: str
    key: str
    scopes: list[str]


class QuotaResponse(BaseModel):
    source: str = "UNKNOWN"
    status: str = "UNKNOWN"
    quota: float | None = None
    reset_at: object | None = None


class DashboardSummaryResponse(BaseModel):
    provider_count: int
    account_count: int
    usage_event_count: int
    active_gateway_key_count: int


class PlatformQuotaResetRequest(BaseModel):
    platform_key: str = Field(pattern="^[a-z0-9-]{1,80}$")
    platform_name: str = Field(min_length=1, max_length=120)
    reset_at: datetime | None = None
    timezone: str = Field(default="Asia/Ho_Chi_Minh", min_length=1, max_length=80)
    note: str = Field(default="", max_length=1000)

    @field_validator("reset_at")
    @classmethod
    def require_timezone(cls, value: datetime | None) -> datetime | None:
        if value is not None and (value.tzinfo is None or value.utcoffset() is None):
            raise ValueError("reset_at must include a timezone")
        return value.astimezone(timezone.utc) if value is not None else None


class PlatformQuotaResetResponse(PlatformQuotaResetRequest):
    id: int
    source: Literal["MANUAL", "AUTOMATIC"]
    updated_at: datetime
    model_config = ConfigDict(from_attributes=True)

    @field_validator("reset_at", "updated_at", mode="before")
    @classmethod
    def normalize_database_datetime(cls, value):
        if isinstance(value, datetime) and value.tzinfo is None:
            return value.replace(tzinfo=timezone.utc)
        return value



class RoleResponse(BaseModel):
    id: int
    code: str
    name: str
    description: str | None = None
    permissions_json: list[str] = []
    is_system: bool = True
    model_config = ConfigDict(from_attributes=True)


class AdminUserItemResponse(BaseModel):
    id: str
    username: str
    email: str | None = None
    display_name: str | None = None
    role: str
    permissions_json: list[str] = []
    is_active: bool
    starter_claimed: bool = False
    pet_count: int = 0
    source: Literal["system", "player"] = "player"
    created_at: str | None = None
    last_login_at: str | None = None


class AdminUserCreateRequest(BaseModel):
    username: str = Field(min_length=3, max_length=32)
    email: str = Field(min_length=5, max_length=120)
    display_name: str = Field(min_length=2, max_length=48)
    password: str = Field(min_length=8, max_length=128)
    role: str = Field(default="member", min_length=2, max_length=32)
    permissions_json: list[str] = Field(default_factory=list)

    @field_validator("role")
    @classmethod
    def validate_role_code(cls, value: str) -> str:
        if value not in VALID_ROLE_CODES:
            raise ValueError(
                f"Invalid role '{value}'. Must be one of: {', '.join(VALID_ROLE_CODES)}"
            )
        return value


class AdminUserUpdateRequest(BaseModel):
    email: str | None = Field(default=None, max_length=120)
    display_name: str | None = Field(default=None, max_length=48)
    password: str | None = Field(default=None, min_length=8, max_length=128)
    role: str | None = Field(default=None, min_length=2, max_length=32)
    permissions_json: list[str] | None = None
    is_active: bool | None = None

    @field_validator("role")
    @classmethod
    def validate_role_code(cls, value: str | None) -> str | None:
        if value is not None and value not in VALID_ROLE_CODES:
            raise ValueError(
                f"Invalid role '{value}'. Must be one of: {', '.join(VALID_ROLE_CODES)}"
            )
        return value


class UserQuotaRequest(BaseModel):
    platform_key: str = Field(pattern="^[a-z0-9-]{1,80}$")
    account_name: str = Field(min_length=1, max_length=120)
    user_email: str | None = Field(default=None, max_length=120)
    plan_tier: str = Field(default="Free", max_length=80)
    quota_remaining: int | None = Field(default=None, ge=0)
    quota_limit: int | None = Field(default=None, ge=0)
    quota_unit: str = Field(default="requests", max_length=40)
    reset_at: datetime | None = None
    quota_windows: list["UserQuotaWindow"] = Field(default_factory=list, max_length=32)
    timezone: str = Field(default="Asia/Ho_Chi_Minh", max_length=80)
    status: str = Field(default="ACTIVE", max_length=30)
    note: str = Field(default="", max_length=1000)

    @field_validator("reset_at")
    @classmethod
    def require_tz(cls, value: datetime | None) -> datetime | None:
        if value is not None and (value.tzinfo is None or value.utcoffset() is None):
            return value.replace(tzinfo=timezone.utc)
        return value.astimezone(timezone.utc) if value is not None else None


class UserQuotaResponse(UserQuotaRequest):
    id: int
    source: str
    sync_policy_note: str
    telemetry_json: dict | None = None
    quota_windows: list["UserQuotaWindow"] = Field(default_factory=list)
    agent_paired: bool = False
    agent_last_seen_at: datetime | None = None
    cooldown_until: datetime | None = None
    created_at: datetime
    updated_at: datetime
    model_config = ConfigDict(from_attributes=True)

    @field_validator("reset_at", "cooldown_until", "created_at", "updated_at", "agent_last_seen_at", mode="before")
    @classmethod
    def normalize_dates(cls, value):
        if isinstance(value, datetime) and value.tzinfo is None:
            return value.replace(tzinfo=timezone.utc)
        return value


class UserQuotaPassiveSyncRequest(BaseModel):
    platform_key: str = Field(pattern="^[a-z0-9-]{1,80}$")
    account_name: str = Field(min_length=1, max_length=120)
    remaining_requests: int | None = None
    remaining_tokens: int | None = None
    reset_seconds: int | None = None
    status: str = Field(default="ACTIVE", max_length=30)


class UserQuotaWindow(BaseModel):
    limit_id: str | None = Field(default=None, max_length=120)
    label: str = Field(min_length=1, max_length=120)
    scope: str | None = Field(default=None, max_length=120)
    used_percent: float | None = Field(default=None, ge=0, le=100)
    remaining_percent: float | None = Field(default=None, ge=0, le=100)
    remaining_fraction: float | None = Field(default=None, ge=0, le=1)
    usage_known: bool = True
    window_duration_minutes: int | None = Field(default=None, gt=0)
    resets_at: datetime | None = None

    @model_validator(mode="after")
    def validate_usage_fields(self):
        supplied = sum(value is not None for value in (self.used_percent, self.remaining_percent, self.remaining_fraction))
        if self.usage_known and supplied == 0:
            raise ValueError("A quota window with known usage must include a percentage or fraction.")
        if not self.usage_known and supplied:
            raise ValueError("A quota window with unknown usage cannot include a percentage or fraction.")
        return self


UserQuotaAgentSyncWindow = UserQuotaWindow


class UserQuotaAgentSyncRequest(BaseModel):
    provider: str = Field(pattern="^[a-z0-9-]{1,80}$")
    account_email: str | None = Field(default=None, max_length=120)
    plan_tier: str | None = Field(default=None, max_length=80)
    windows: list[UserQuotaWindow] = Field(min_length=1, max_length=32)
    collector_version: str = Field(default="unknown", max_length=40)


class UserQuotaAgentTokenResponse(BaseModel):
    pairing_token: str
    quota_id: int
