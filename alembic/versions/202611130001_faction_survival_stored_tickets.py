"""store Faction Survival tickets server-side (no signing secret)

Revision ID: 202611130001
Revises: 202611120001
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130001"
down_revision = "202611120001"
branch_labels = None
depends_on = None

TABLE = "faction_survival_ticket_nonces"


def upgrade() -> None:
    # Previously signed tickets only recorded consumed nonces; drop them (tickets are short lived).
    op.execute(sa.text(f"DELETE FROM {TABLE}"))


def downgrade() -> None:
    op.execute(sa.text(f"DELETE FROM {TABLE}"))