from sqlalchemy import Column, DateTime, Index, String

from app.database.base import Base


class FactionSurvivalTicketNonce(Base):
    __tablename__ = "faction_survival_ticket_nonces"
    __table_args__ = (
        Index("ix_faction_survival_ticket_nonces_expires_at", "expires_at"),
    )

    nonce = Column(String(128), primary_key=True)
    expires_at = Column(DateTime(timezone=True), nullable=False)
