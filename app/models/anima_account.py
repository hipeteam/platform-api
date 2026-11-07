"""Anima Arena accounts and the cloud save bound to each account."""

from datetime import datetime
from uuid import uuid4

from sqlalchemy import Column, DateTime, Integer, JSON, String

from app.database.session import Base


class AnimaPlayer(Base):
    __tablename__ = "anima_players"

    id = Column(String(36), primary_key=True, default=lambda: str(uuid4()))
    username = Column(String(32), nullable=False, unique=True, index=True)
    email = Column(String(120), nullable=False, unique=True, index=True)
    display_name = Column(String(48), nullable=False)
    password_hash = Column(String(180), nullable=False)
    created_at = Column(DateTime, nullable=False, default=datetime.utcnow)


class AnimaCloudSave(Base):
    __tablename__ = "anima_cloud_saves"

    player_id = Column(String(36), primary_key=True)
    revision = Column(Integer, nullable=False, default=1)
    snapshot = Column(JSON, nullable=False)
    updated_at = Column(DateTime, nullable=False, default=datetime.utcnow)
