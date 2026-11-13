"""Slither Arena realtime connection ticket service.

Generates single-use, server-stored tickets for WebSocket authentication.
Tickets are random opaque values stored in the database, so they work across
multiple workers without needing a shared HMAC secret.

Security model:
- Player identity is derived from a verified Anima bearer token (require_player).
- Browser-supplied player IDs are NOT trusted.
- Tickets are single-use and expire after 5 minutes.
- Each ticket is bound to the player, room, and game it was issued for.
"""

import secrets
from datetime import datetime, timedelta, timezone
from typing import Optional

from sqlalchemy import Column, DateTime, String, Boolean
from sqlalchemy.orm import Session

from app.database.base import Base


class SlitherTicket(Base):
    """Single-use WebSocket connection ticket for Slither Arena."""

    __tablename__ = "slither_tickets"

    id = Column(String(36), primary_key=True, default=lambda: __import__("uuid").uuid4().__str__())
    ticket = Column(String(64), nullable=False, unique=True, index=True)
    player_id = Column(String(36), nullable=False, index=True)
    room_id = Column(String(64), nullable=False)
    skin_id = Column(String(64), nullable=True)
    expires_at = Column(DateTime(timezone=True), nullable=False, index=True)
    used = Column(Boolean, nullable=False, default=False, server_default="false")
    created_at = Column(DateTime(timezone=True), nullable=False, default=lambda: datetime.now(timezone.utc))

    @property
    def is_expired(self) -> bool:
        return datetime.now(timezone.utc) > self.expires_at

    @property
    def is_valid(self) -> bool:
        return not self.used and not self.is_expired


TICKET_TTL_SECONDS = 300  # 5 minutes


def issue_ticket(
    db: Session,
    player_id: str,
    room_id: str,
    skin_id: Optional[str] = None,
    ttl_seconds: int = TICKET_TTL_SECONDS,
) -> SlitherTicket:
    """Issue a new single-use ticket for a Slither Arena WebSocket connection."""
    ticket = SlitherTicket(
        ticket=secrets.token_hex(32),
        player_id=player_id,
        room_id=room_id,
        skin_id=skin_id,
        expires_at=datetime.now(timezone.utc) + timedelta(seconds=ttl_seconds),
    )
    db.add(ticket)
    db.commit()
    db.refresh(ticket)
    return ticket


def validate_ticket(db: Session, ticket_value: str) -> Optional[SlitherTicket]:
    """Validate and consume a single-use ticket.

    Returns the ticket row if valid, None otherwise.
    The ticket is marked as used to prevent replay.
    """
    ticket = db.query(SlitherTicket).filter(
        SlitherTicket.ticket == ticket_value
    ).first()
    if ticket is None or not ticket.is_valid:
        return None
    ticket.used = True
    db.commit()
    return ticket


def cleanup_expired_tickets(db: Session) -> int:
    """Remove expired tickets. Returns the number of tickets deleted."""
    cutoff = datetime.now(timezone.utc)
    result = db.query(SlitherTicket).filter(
        SlitherTicket.expires_at < cutoff
    ).delete()
    db.commit()
    return result