"""create slither score records table

Revision ID: 202611130018
Revises: 202611130017
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130018"
down_revision = '202611130017'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'slither_score_records',
        sa.Column('id', sa.String(50), primary_key=True),
        sa.Column('player_name', sa.String(60), nullable=False),
        sa.Column('score', sa.Integer(), nullable=False),
        sa.Column('kills', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('max_length', sa.Integer(), nullable=False, server_default='16'),
        sa.Column('skin_id', sa.String(50), nullable=False, server_default='gold'),
        sa.Column('match_duration_seconds', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('was_top1', sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False),
    )
    op.create_index('ix_slither_score_records_player_name', 'slither_score_records', ['player_name'])
    op.create_index('ix_slither_score_records_score', 'slither_score_records', ['score'])
    op.create_index('ix_slither_score_records_created_at', 'slither_score_records', ['created_at'])


def downgrade() -> None:
    op.drop_index('ix_slither_score_records_created_at', table_name='slither_score_records')
    op.drop_index('ix_slither_score_records_score', table_name='slither_score_records')
    op.drop_index('ix_slither_score_records_player_name', table_name='slither_score_records')
    op.drop_table('slither_score_records')
