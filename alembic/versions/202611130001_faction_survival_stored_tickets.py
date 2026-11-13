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
    with op.batch_alter_table(TABLE) as batch:
        batch.add_column(sa.Column("player_id", sa.String(64), nullable=False, server_default=""))
        batch.add_column(sa.Column("room_id", sa.String(128), nullable=False, server_default=""))
        batch.add_column(sa.Column("preferred_role", sa.String(64), nullable=True))
        batch.add_column(sa.Column("consumed_at", sa.DateTime(timezone=True), nullable=True))


def downgrade() -> None:
    op.execute(sa.text(f"DELETE FROM {TABLE}"))
    with op.batch_alter_table(TABLE) as batch:
        batch.drop_column("consumed_at")
        batch.drop_column("preferred_role")
        batch.drop_column("room_id")
        batch.drop_column("player_id")