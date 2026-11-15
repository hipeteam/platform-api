from __future__ import annotations

import uuid
from datetime import datetime, timezone

from sqlalchemy import Boolean, CheckConstraint, DateTime, ForeignKey, Index, Integer, String, UniqueConstraint
from sqlalchemy.dialects.postgresql import JSONB
from sqlalchemy.orm import Mapped, mapped_column
from sqlalchemy.types import JSON

from app.database.session import Base

_JSON = JSON().with_variant(JSONB, "postgresql")


def _utcnow() -> datetime:
    return datetime.now(timezone.utc)


class HappyClubTicketNonce(Base):
    __tablename__ = "happy_club_ticket_nonces"
    __table_args__ = (
        Index("ix_happy_club_ticket_nonces_expires_at", "expires_at"),
        Index("ix_happy_club_ticket_nonces_room_id", "room_id"),
        Index("ix_happy_club_ticket_nonces_subject_id", "subject_id"),
    )

    nonce: Mapped[str] = mapped_column(String(128), primary_key=True)
    room_id: Mapped[str] = mapped_column(String(64), nullable=False)
    subject_id: Mapped[str] = mapped_column(String(36), nullable=False)
    expires_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    consumed_at: Mapped[datetime | None] = mapped_column(DateTime(timezone=True), nullable=True)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False, default=_utcnow)


class HappyClubMatch(Base):
    __tablename__ = "happy_club_matches"
    __table_args__ = (
        CheckConstraint("player_count >= 2 AND player_count <= 10", name="ck_happy_club_matches_player_count"),
        CheckConstraint("ended_at >= started_at", name="ck_happy_club_matches_time_order"),
        CheckConstraint("duration_ms >= 0", name="ck_happy_club_matches_duration"),
        Index("ix_happy_club_matches_ended_at", "ended_at"),
        Index("ix_happy_club_matches_host_subject_id", "host_subject_id"),
        Index("ix_happy_club_matches_game_type", "game_type"),
    )

    id: Mapped[str] = mapped_column(String(36), primary_key=True, default=lambda: str(uuid.uuid4()))
    room_code: Mapped[str] = mapped_column(String(16), nullable=False)
    game_type: Mapped[str] = mapped_column(String(32), nullable=False)
    host_subject_id: Mapped[str] = mapped_column(String(36), nullable=False)
    status: Mapped[str] = mapped_column(String(24), nullable=False)
    player_count: Mapped[int] = mapped_column(Integer, nullable=False)
    started_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    ended_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False)
    duration_ms: Mapped[int] = mapped_column(Integer, nullable=False)
    config_version: Mapped[str] = mapped_column(String(32), nullable=False)
    seed: Mapped[str | None] = mapped_column(String(64), nullable=True)
    result_summary: Mapped[dict] = mapped_column(_JSON, nullable=False)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False, default=_utcnow)


class HappyClubMatchPlayer(Base):
    __tablename__ = "happy_club_match_players"
    __table_args__ = (
        UniqueConstraint("match_id", "subject_id", name="uq_happy_club_match_players_match_subject"),
        CheckConstraint("score >= 0", name="ck_happy_club_match_players_score"),
        CheckConstraint("placement >= 1", name="ck_happy_club_match_players_placement"),
        CheckConstraint("safe_rounds >= 0", name="ck_happy_club_match_players_safe_rounds"),
        Index("ix_happy_club_match_players_match_id", "match_id"),
        Index("ix_happy_club_match_players_subject_id", "subject_id"),
    )

    id: Mapped[str] = mapped_column(String(36), primary_key=True, default=lambda: str(uuid.uuid4()))
    match_id: Mapped[str] = mapped_column(
        String(36), ForeignKey("happy_club_matches.id", ondelete="CASCADE"), nullable=False
    )
    subject_id: Mapped[str] = mapped_column(String(36), nullable=False)
    display_name_snapshot: Mapped[str] = mapped_column(String(80), nullable=False)
    is_guest: Mapped[bool] = mapped_column(Boolean, nullable=False, default=False)
    score: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    placement: Mapped[int] = mapped_column(Integer, nullable=False)
    outcome: Mapped[str] = mapped_column(String(24), nullable=False)
    safe_rounds: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    stats: Mapped[dict | None] = mapped_column(_JSON, nullable=True)
    connected_end_state: Mapped[str] = mapped_column(String(24), nullable=False)
    created_at: Mapped[datetime] = mapped_column(DateTime(timezone=True), nullable=False, default=_utcnow)
