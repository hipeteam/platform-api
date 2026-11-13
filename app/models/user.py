from datetime import datetime
from enum import Enum
from uuid import uuid4
from sqlalchemy import Boolean, Column, DateTime, ForeignKey, Integer, JSON, String, Text, UniqueConstraint, func, true, false
from sqlalchemy.orm import synonym

from app.database.session import Base


class RoleCode(str, Enum):
    """Canonical role codes for the unified users table.

    These values are stored in users.role and must stay in sync with the
    roles table seed (migration 202611100002 and 202611130002).
    """
    ADMIN = "admin"
    OWNER = "owner"
    DEVELOPER = "developer"
    MEMBER = "member"

    @classmethod
    def admin_roles(cls) -> frozenset["RoleCode"]:
        """Roles that grant admin-level access (admin or owner)."""
        return frozenset({cls.ADMIN, cls.OWNER})


class HubScope(str, Enum):
    """Scopes granted to authenticated identities for cross-service access."""
    AI_HUB_ADMIN = "ai_hub:admin"


class Role(Base):
    """System role definition for role-based access control (RBAC)."""

    __tablename__ = "roles"
    __table_args__ = (UniqueConstraint("code", name="uq_roles_code"),)

    id = Column(Integer, primary_key=True)
    code = Column(String(40), nullable=False, unique=True, index=True)
    name = Column(String(100), nullable=False)
    description = Column(String(255), nullable=True)
    permissions_json = Column(JSON, nullable=False, default=list)
    is_system = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())


class User(Base):
    """Unified user table for all platform users: Admin, Developers, and Members/Players."""

    __tablename__ = "users"
    __table_args__ = (
        UniqueConstraint("username", name="uq_users_username"),
        UniqueConstraint("email", name="uq_users_email"),
    )

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    username = Column(String(50), nullable=False, index=True)
    email = Column(String(120), nullable=False, index=True)
    display_name = Column(String(100), nullable=False)
    password_hash = Column(String(255), nullable=False)
    role = Column(String(32), nullable=False, default="member", server_default="member")
    permissions_json = Column(JSON, nullable=False, default=list)
    is_active = Column(Boolean, nullable=False, default=True, server_default=true())
    starter_claimed = Column(Boolean, nullable=False, default=False, server_default=false())
    password_must_change = Column(Boolean, nullable=False, default=False, server_default=false())
    last_login_at = Column(DateTime(timezone=True), nullable=True)
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())


class UserCloudSave(Base):
    """Cloud save bound to each user for Anima Arena / GoPet Online."""

    __tablename__ = "anima_cloud_saves"

    user_id = Column("user_id", String(36), ForeignKey("users.id", ondelete="CASCADE"), primary_key=True)
    player_id = synonym("user_id")
    revision = Column(Integer, nullable=False, default=1)
    snapshot = Column(JSON, nullable=False)
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())


# Compatibility aliases
AnimaCloudSave = UserCloudSave
AnimaPlayer = User
SystemUser = User
