from sqlalchemy import Boolean, Column, DateTime, Index, Integer, String, Text, UniqueConstraint
from sqlalchemy.sql import func, true

from app.database.base import Base


class AdminSession(Base):
    """Persisted bearer session for AI Hub admin users.

    Storing the token hash allows sessions to survive backend restarts while
    keeping the raw token secret (only the client holds it).
    """

    __tablename__ = "ai_hub_admin_sessions"
    __table_args__ = (Index("ix_ai_hub_admin_sessions_expires_at", "expires_at"),)

    id = Column(Integer, primary_key=True)
    token_hash = Column(String(64), nullable=False, unique=True, index=True)
    subject = Column(String(255), nullable=False)
    display_name = Column(String(255), nullable=True)
    email = Column(String(320), nullable=True)
    roles = Column(Text, nullable=False, default="")
    scopes = Column(Text, nullable=False, default="")
    issued_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    expires_at = Column(DateTime(timezone=True), nullable=False)
    revoked = Column(Boolean, nullable=False, default=False, server_default="false")


class UserIdentity(Base):
    """Local projection of an externally authenticated identity.

    The external subject and issuer are the stable identity key. Credentials,
    bearer tokens and passwords are intentionally not represented here.
    """

    __tablename__ = "user_identities"
    __table_args__ = (
        UniqueConstraint("issuer", "subject", name="uq_user_identity_issuer_subject"),
        Index("ix_user_identity_subject", "subject"),
    )

    id = Column(Integer, primary_key=True)
    issuer = Column(String(500), nullable=False)
    subject = Column(String(255), nullable=False)
    email = Column(String(320), nullable=True)
    display_name = Column(String(255), nullable=True)
    is_active = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    last_seen_at = Column(DateTime(timezone=True), nullable=True)
