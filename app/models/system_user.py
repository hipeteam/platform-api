from sqlalchemy import Boolean, Column, DateTime, Integer, String, UniqueConstraint, func, true

from app.database.base import Base


class SystemUser(Base):
    """Global operator account; feature-level roles can be added as needed."""

    __tablename__ = "system_users"
    __table_args__ = (UniqueConstraint("username", name="uq_system_users_username"),)

    id = Column(Integer, primary_key=True)
    username = Column(String(80), nullable=False)
    password_hash = Column(String(255), nullable=False)
    role = Column(String(32), nullable=False, default="admin", server_default="admin")
    is_active = Column(Boolean, nullable=False, default=True, server_default=true())
    created_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now())
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())
    last_login_at = Column(DateTime(timezone=True), nullable=True)
