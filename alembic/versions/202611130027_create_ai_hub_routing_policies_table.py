"""create ai hub routing policies table

Revision ID: 202611130027
Revises: 202611130026
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130027"
down_revision = '202611130026'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_routing_policies',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('workspace_id', sa.Integer(), sa.ForeignKey('ai_hub_workspaces.id', ondelete='CASCADE'), nullable=False),
        sa.Column('provider_id', sa.Integer(), sa.ForeignKey('ai_hub_providers.id', ondelete='CASCADE'), nullable=False),
        sa.Column('mode', sa.String(30), nullable=False, server_default='MANUAL'),
        sa.Column('allow_fallback', sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint('workspace_id', 'provider_id', name='uq_ai_hub_routing_workspace_provider'),
    )


def downgrade() -> None:
    op.drop_table('ai_hub_routing_policies')
