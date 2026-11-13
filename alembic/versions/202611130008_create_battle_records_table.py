"""create battle records table

Revision ID: 202611130008
Revises: 202611130007
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130008"
down_revision = '202611130007'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'battle_records',
        sa.Column('id', sa.String(36), primary_key=True),
        sa.Column('guest_id', sa.String(64), nullable=False),
        sa.Column('opponent_name', sa.String(100), nullable=False),
        sa.Column('battle_type', sa.String(30), nullable=False, server_default='pve_wild'),
        sa.Column('is_victory', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('coins_reward', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('xp_reward', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('combat_log', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('created_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_battle_records_guest_id', 'battle_records', ['guest_id'])


def downgrade() -> None:
    op.drop_index('ix_battle_records_guest_id', table_name='battle_records')
    op.drop_table('battle_records')
