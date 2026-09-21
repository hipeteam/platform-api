from typing import Literal

from pydantic import BaseModel, ConfigDict, Field


class DevAdminLoginRequest(BaseModel):
    username: str = Field(min_length=1, max_length=120)
    password: str = Field(min_length=1, max_length=256)


class DevAdminLoginResponse(BaseModel):
    access_token: str
    token_type: Literal["bearer"] = "bearer"
    expires_in: int
    workspace_id: int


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
