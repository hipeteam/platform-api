"""create ai hub activity events table

Revision ID: 202611130029
Revises: 202611130028
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130029"
down_revision = '202611130028'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_activity_events',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('workspace_id', sa.Integer(), sa.ForeignKey('ai_hub_workspaces.id', ondelete='CASCADE'), nullable=False),
        sa.Column('actor_user_identity_id', sa.Integer(), sa.ForeignKey('user_identities.id', ondelete='SET NULL'), nullable=True),
        sa.Column('action', sa.String(120), nullable=False),
        sa.Column('resource_type', sa.String(80), nullable=False),
        sa.Column('resource_id', sa.String(120), nullable=True),
        sa.Column('request_id', sa.String(120), nullable=True),
        sa.Column('metadata_json', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    op.create_index('ix_ai_hub_activity_workspace_time', 'ai_hub_activity_events', ['workspace_id', 'created_at'])
    op.create_index('ix_ai_hub_activity_events_request_id', 'ai_hub_activity_events', ['request_id'])


def downgrade() -> None:
    op.drop_index('ix_ai_hub_activity_events_request_id', table_name='ai_hub_activity_events')
    op.drop_index('ix_ai_hub_activity_workspace_time', table_name='ai_hub_activity_events')
    op.drop_table('ai_hub_activity_events')
