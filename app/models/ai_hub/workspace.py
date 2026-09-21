from sqlalchemy import Boolean, Column, DateTime, ForeignKey, Index, Integer, String, UniqueConstraint
from sqlalchemy.orm import relationship
from sqlalchemy.sql import func, true

from app.database.base import Base


class Workspace(Base):
    __tablename__ = "ai_hub_workspaces"

    id = Column(Integer, primary_key=True)
    name = Column(String(255), nullable=False)
    slug = Column(String(120), nullable=False, unique=True, index=True)
    is_active = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())

    memberships = relationship("WorkspaceMembership", back_populates="workspace", cascade="all, delete-orphan")


class WorkspaceMembership(Base):
    __tablename__ = "ai_hub_workspace_memberships"
    __table_args__ = (
        UniqueConstraint("workspace_id", "user_identity_id", name="uq_ai_hub_workspace_member"),
        Index("ix_ai_hub_workspace_membership_user", "user_identity_id"),
    )

    id = Column(Integer, primary_key=True)
    workspace_id = Column(Integer, ForeignKey("ai_hub_workspaces.id", ondelete="CASCADE"), nullable=False)
    user_identity_id = Column(Integer, ForeignKey("user_identities.id", ondelete="CASCADE"), nullable=False)
    role = Column(String(40), nullable=False, default="member", server_default="member")
    is_active = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())

    workspace = relationship("Workspace", back_populates="memberships")
    user_identity = relationship("UserIdentity")
