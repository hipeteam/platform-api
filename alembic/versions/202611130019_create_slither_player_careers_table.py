"""create slither player careers table

Revision ID: 202611130019
Revises: 202611130018
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130019"
down_revision = '202611130018'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'slither_player_careers',
        sa.Column('player_name', sa.String(60), primary_key=True),
        sa.Column('highest_score', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('highest_kills', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('max_length', sa.Integer(), nullable=False, server_default='16'),
        sa.Column('total_matches', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('total_kills', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('total_score', sa.BigInteger(), nullable=False, server_default='0'),
        sa.Column('used_skins', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('achievements', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('last_played_at', sa.DateTime(timezone=True), nullable=False),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False),
    )
    op.create_index('ix_slither_player_careers_highest_score', 'slither_player_careers', ['highest_score'])


def downgrade() -> None:
    op.drop_index('ix_slither_player_careers_highest_score', table_name='slither_player_careers')
    op.drop_table('slither_player_careers')
