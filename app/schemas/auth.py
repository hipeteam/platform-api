"""Unified authentication request/response schemas."""

from typing import Literal

from pydantic import BaseModel, Field


class UnifiedLoginRequest(BaseModel):
    identifier: str = Field(
        ...,
        min_length=1,
        max_length=120,
        description="Username or email address",
    )
    password: str = Field(..., min_length=1, max_length=256)


class UnifiedLoginResponse(BaseModel):
    access_token: str
    token_type: Literal["bearer"] = "bearer"
    expires_in: int
    user_id: str
    username: str
    email: str | None = None
    display_name: str | None = None
    role: str
    must_change_password: bool = False


class UnifiedLogoutResponse(BaseModel):
    detail: str = "Logged out successfully"
