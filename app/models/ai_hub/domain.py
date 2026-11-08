from sqlalchemy import Boolean, Column, DateTime, ForeignKey, Index, Integer, JSON, Numeric, String, Text, UniqueConstraint
from sqlalchemy.orm import relationship
from sqlalchemy.sql import false, func, true

from app.database.base import Base


class Provider(Base):
    __tablename__ = "ai_hub_providers"
    id = Column(Integer, primary_key=True)
    key = Column(String(120), nullable=False, unique=True, index=True)
    display_name = Column(String(255), nullable=False)
    enabled = Column(Boolean, nullable=False, default=True, server_default=true())
    capabilities_json = Column(JSON, nullable=False, default=dict)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())


class ProviderAccount(Base):
    __tablename__ = "ai_hub_provider_accounts"
    __table_args__ = (
        UniqueConstraint("workspace_id", "provider_id", "name", name="uq_ai_hub_account_workspace_provider_name"),
        Index("ix_ai_hub_account_workspace", "workspace_id"),
    )
    id = Column(Integer, primary_key=True)
    workspace_id = Column(Integer, ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"), nullable=False)
    provider_id = Column(Integer, ForeignKey("ai_hub_providers.id", ondelete="RESTRICT"), nullable=False)
    name = Column(String(255), nullable=False)
    state = Column(String(30), nullable=False, default="UNKNOWN", server_default="UNKNOWN")
    enabled = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), onupdate=func.now())
    provider = relationship("Provider")


class CredentialReference(Base):
    __tablename__ = "ai_hub_credential_references"
    __table_args__ = (UniqueConstraint("account_id", name="uq_ai_hub_credential_account"),)
    id = Column(Integer, primary_key=True)
    account_id = Column(Integer, ForeignKey("ai_hub_provider_accounts.id", ondelete="CASCADE"), nullable=False)
    secret_ref = Column(String(500), nullable=False)
    status = Column(String(30), nullable=False, default="UNKNOWN", server_default="UNKNOWN")
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    rotated_at = Column(DateTime(timezone=True), nullable=True)


class UsageEvent(Base):
    __tablename__ = "ai_hub_usage_events"
    __table_args__ = (Index("ix_ai_hub_usage_workspace_time", "workspace_id", "created_at"),)
    id = Column(Integer, primary_key=True)
    workspace_id = Column(Integer, ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"), nullable=False)
    provider_id = Column(Integer, ForeignKey("ai_hub_providers.id", ondelete="RESTRICT"), nullable=True)
    account_id = Column(Integer, ForeignKey("ai_hub_provider_accounts.id", ondelete="SET NULL"), nullable=True)
    model = Column(String(160), nullable=False)
    source = Column(String(30), nullable=False, default="UNKNOWN", server_default="UNKNOWN")
    input_tokens = Column(Integer, nullable=True)
    output_tokens = Column(Integer, nullable=True)
    estimated_cost = Column(Numeric(24, 8), nullable=True)
    status = Column(String(30), nullable=False)
    request_id = Column(String(120), nullable=True, index=True)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())


class RoutingPolicy(Base):
    __tablename__ = "ai_hub_routing_policies"
    __table_args__ = (UniqueConstraint("workspace_id", "provider_id", name="uq_ai_hub_routing_workspace_provider"),)
    id = Column(Integer, primary_key=True)
    workspace_id = Column(Integer, ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"), nullable=False)
    provider_id = Column(Integer, ForeignKey("ai_hub_providers.id", ondelete="CASCADE"), nullable=False)
    mode = Column(String(30), nullable=False, default="MANUAL", server_default="MANUAL")
    allow_fallback = Column(Boolean, nullable=False, default=False, server_default=false())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), onupdate=func.now())


class GatewayApiKey(Base):
    __tablename__ = "ai_hub_gateway_api_keys"
    __table_args__ = (Index("ix_ai_hub_gateway_key_workspace", "workspace_id"),)
    id = Column(Integer, primary_key=True)
    workspace_id = Column(Integer, ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"), nullable=False)
    name = Column(String(255), nullable=False)
    key_hash = Column(String(128), nullable=False, unique=True)
    scopes_json = Column(JSON, nullable=False, default=list)
    expires_at = Column(DateTime(timezone=True), nullable=True)
    revoked_at = Column(DateTime(timezone=True), nullable=True)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())


class ActivityEvent(Base):
    __tablename__ = "ai_hub_activity_events"
    __table_args__ = (Index("ix_ai_hub_activity_workspace_time", "workspace_id", "created_at"),)
    id = Column(Integer, primary_key=True)
    workspace_id = Column(Integer, ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"), nullable=False)
    actor_user_identity_id = Column(Integer, ForeignKey("user_identities.id", ondelete="SET NULL"), nullable=True)
    action = Column(String(120), nullable=False)
    resource_type = Column(String(80), nullable=False)
    resource_id = Column(String(120), nullable=True)
    request_id = Column(String(120), nullable=True, index=True)
    metadata_json = Column(JSON, nullable=False, default=dict)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())


class PlatformQuotaReset(Base):
    """Admin-managed quota refresh schedule; automatic checks can populate source later."""

    __tablename__ = "ai_hub_platform_quota_resets"
    id = Column(Integer, primary_key=True)
    platform_key = Column(String(80), nullable=False, unique=True, index=True)
    platform_name = Column(String(120), nullable=False)
    reset_at = Column(DateTime(timezone=True), nullable=True)
    timezone = Column(String(80), nullable=False, default="Asia/Ho_Chi_Minh", server_default="Asia/Ho_Chi_Minh")
    note = Column(Text, nullable=False, default="", server_default="")
    source = Column(String(20), nullable=False, default="MANUAL", server_default="MANUAL")
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())
