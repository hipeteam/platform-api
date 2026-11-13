"""create ai hub platform quota resets table

Revision ID: 202611130030
Revises: 202611130029
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130030"
down_revision = '202611130029'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_platform_quota_resets',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('platform_key', sa.String(80), nullable=False, unique=True),
        sa.Column('platform_name', sa.String(120), nullable=False),
        sa.Column('reset_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('timezone', sa.String(80), nullable=False, server_default='Asia/Ho_Chi_Minh'),
        sa.Column('note', sa.Text(), nullable=False, server_default=''),
        sa.Column('source', sa.String(20), nullable=False, server_default='MANUAL'),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now(), onupdate=sa.func.now()),
    )
    op.create_index('ix_ai_hub_platform_quota_resets_platform_key', 'ai_hub_platform_quota_resets', ['platform_key'], unique=True)


def downgrade() -> None:
    op.drop_index('ix_ai_hub_platform_quota_resets_platform_key', table_name='ai_hub_platform_quota_resets')
    op.drop_table('ai_hub_platform_quota_resets')
