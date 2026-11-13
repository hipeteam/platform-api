"""create anima cloud saves table

Revision ID: 202611130003
Revises: 202611130002
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130003"
down_revision = '202611130002'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'anima_cloud_saves',
        sa.Column('user_id', sa.String(36), sa.ForeignKey('users.id', ondelete='CASCADE'), primary_key=True),
        sa.Column('revision', sa.Integer(), nullable=False, server_default='1'),
        sa.Column('snapshot', sa.JSON(), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now(), onupdate=sa.func.now()),
    )


def downgrade() -> None:
    op.drop_table('anima_cloud_saves')
