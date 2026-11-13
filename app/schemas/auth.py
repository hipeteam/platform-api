"""Unified authentication request/response schemas."""

from typing import Any, Literal, Optional

from pydantic import AliasChoices, BaseModel, Field


class UnifiedLoginRequest(BaseModel):
    username: str = Field(
        min_length=1,
        max_length=120,
        validation_alias=AliasChoices("username", "identifier"),
        description="Username or email address",
    )
    password: str = Field(
        min_length=6,
        max_length=256,
    )


class PlayerResponse(BaseModel):
    id: str
    username: str
    email: str
    display_name: str
    role: str = "member"
    permissions_json: Optional[Any] = None
    is_active: bool = True
    starter_claimed: bool = False
    pet_count: int = 0
    created_at: Optional[str] = None
    last_login_at: Optional[str] = None


class UnifiedLoginResponse(BaseModel):
    token: str
    access_token: str
    token_type: Literal["bearer"] = "bearer"
    expires_in: int
    user_id: str
    username: str
    email: str | None = None
    display_name: str | None = None
    role: str
    must_change_password: bool = False
    player: PlayerResponse
    workspace_id: int | None = None


class UnifiedLogoutResponse(BaseModel):
    detail: str = "Logged out successfully"
