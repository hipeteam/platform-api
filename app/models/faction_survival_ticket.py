from sqlalchemy import Column, DateTime, Index, String

from app.database.base import Base


class FactionSurvivalTicketNonce(Base):
    """Server-side, single-use Faction Survival WebSocket ticket.

    ``nonce`` is the random opaque ticket value handed to the client.
    """

    __tablename__ = "faction_survival_ticket_nonces"
    __table_args__ = (
        Index("ix_faction_survival_ticket_nonces_expires_at", "expires_at"),
    )

    nonce = Column(String(128), primary_key=True)
    expires_at = Column(DateTime(timezone=True), nullable=False)
    player_id = Column(String(64), nullable=False, default="", server_default="")
    room_id = Column(String(128), nullable=False, default="", server_default="")
    preferred_role = Column(String(64), nullable=True)
    consumed_at = Column(DateTime(timezone=True), nullable=True)