"""Slither Arena online multiplayer leaderboards and career models."""

from datetime import datetime, timezone
from uuid import uuid4

from sqlalchemy import (
    BigInteger,
    Boolean,
    Column,
    DateTime,
    Integer,
    JSON,
    String,
)

from app.database.session import Base


class SlitherScoreRecord(Base):
    """Individual match result record for audit, anti-cheat, and periodic ranking."""

    __tablename__ = "slither_score_records"

    id = Column(String(50), primary_key=True, default=lambda: str(uuid4()))
    player_name = Column(String(60), nullable=False, index=True)
    score = Column(Integer, nullable=False, index=True)
    kills = Column(Integer, nullable=False, default=0)
    max_length = Column(Integer, nullable=False, default=16)
    skin_id = Column(String(50), nullable=False, default="gold")
    match_duration_seconds = Column(Integer, nullable=False, default=0)
    was_top1 = Column(Boolean, nullable=False, default=False)
    created_at = Column(
        DateTime(timezone=True),
        nullable=False,
        default=lambda: datetime.now(timezone.utc),
        index=True,
    )


class SlitherPlayerCareer(Base):
    """Aggregated player career stats, highest records, and achievement progress."""

    __tablename__ = "slither_player_careers"

    player_name = Column(String(60), primary_key=True)
    highest_score = Column(Integer, nullable=False, default=0, index=True)
    highest_kills = Column(Integer, nullable=False, default=0)
    max_length = Column(Integer, nullable=False, default=16)
    total_matches = Column(Integer, nullable=False, default=0)
    total_kills = Column(Integer, nullable=False, default=0)
    total_score = Column(BigInteger, nullable=False, default=0)
    used_skins = Column(JSON, nullable=False, default=list)
    achievements = Column(JSON, nullable=False, default=dict)
    last_played_at = Column(
        DateTime(timezone=True),
        nullable=False,
        default=lambda: datetime.now(timezone.utc),
    )
    created_at = Column(
        DateTime(timezone=True),
        nullable=False,
        default=lambda: datetime.now(timezone.utc),
    )
