"""create ai hub user quota agents table

Revision ID: 202611130032
Revises: 202611130031
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130032"
down_revision = '202611130031'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_user_quota_agents',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('quota_id', sa.Integer(), sa.ForeignKey('ai_hub_user_quotas.id', ondelete='CASCADE'), nullable=False, unique=True),
        sa.Column('token_hash', sa.String(64), nullable=False, unique=True),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('last_seen_at', sa.DateTime(timezone=True), nullable=True),
    )


def downgrade() -> None:
    op.drop_table('ai_hub_user_quota_agents')
