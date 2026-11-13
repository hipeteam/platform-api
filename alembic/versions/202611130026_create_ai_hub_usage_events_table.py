"""create ai hub usage events table

Revision ID: 202611130026
Revises: 202611130025
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130026"
down_revision = '202611130025'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_usage_events',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('workspace_id', sa.Integer(), sa.ForeignKey('ai_hub_workspaces.id', ondelete='CASCADE'), nullable=False),
        sa.Column('provider_id', sa.Integer(), sa.ForeignKey('ai_hub_providers.id', ondelete='RESTRICT'), nullable=True),
        sa.Column('account_id', sa.Integer(), sa.ForeignKey('ai_hub_provider_accounts.id', ondelete='SET NULL'), nullable=True),
        sa.Column('model', sa.String(160), nullable=False),
        sa.Column('source', sa.String(30), nullable=False, server_default='UNKNOWN'),
        sa.Column('input_tokens', sa.Integer(), nullable=True),
        sa.Column('output_tokens', sa.Integer(), nullable=True),
        sa.Column('estimated_cost', sa.Numeric(24, 8), nullable=True),
        sa.Column('status', sa.String(30), nullable=False),
        sa.Column('request_id', sa.String(120), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    op.create_index('ix_ai_hub_usage_workspace_time', 'ai_hub_usage_events', ['workspace_id', 'created_at'])
    op.create_index('ix_ai_hub_usage_events_request_id', 'ai_hub_usage_events', ['request_id'])


def downgrade() -> None:
    op.drop_index('ix_ai_hub_usage_events_request_id', table_name='ai_hub_usage_events')
    op.drop_index('ix_ai_hub_usage_workspace_time', table_name='ai_hub_usage_events')
    op.drop_table('ai_hub_usage_events')
