"""create battle pvp ratings table

Revision ID: 202611130009
Revises: 202611130008
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130009"
down_revision = '202611130008'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'battle_pvp_ratings',
        sa.Column('guest_id', sa.String(64), primary_key=True),
        sa.Column('rating', sa.Integer(), nullable=False, server_default='1000'),
        sa.Column('wins', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('losses', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('streak', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('updated_at', sa.DateTime(), nullable=False),
    )


def downgrade() -> None:
    op.drop_table('battle_pvp_ratings')
