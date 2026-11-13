"""create faction survival ticket nonces table

Revision ID: 202611130035
Revises: 202611130034
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130035"
down_revision = '202611130034'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'faction_survival_ticket_nonces',
        sa.Column('nonce', sa.String(128), primary_key=True),
        sa.Column('expires_at', sa.DateTime(timezone=True), nullable=False),
        sa.Column('player_id', sa.String(64), nullable=False, server_default=''),
        sa.Column('room_id', sa.String(128), nullable=False, server_default=''),
        sa.Column('preferred_role', sa.String(64), nullable=True),
        sa.Column('consumed_at', sa.DateTime(timezone=True), nullable=True),
    )
    op.create_index('ix_faction_survival_ticket_nonces_expires_at', 'faction_survival_ticket_nonces', ['expires_at'])


def downgrade() -> None:
    op.drop_index('ix_faction_survival_ticket_nonces_expires_at', table_name='faction_survival_ticket_nonces')
    op.drop_table('faction_survival_ticket_nonces')
