"""create ai hub provider accounts table

Revision ID: 202611130024
Revises: 202611130023
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130024"
down_revision = '202611130023'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_provider_accounts',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('workspace_id', sa.Integer(), sa.ForeignKey('ai_hub_workspaces.id', ondelete='CASCADE'), nullable=False),
        sa.Column('provider_id', sa.Integer(), sa.ForeignKey('ai_hub_providers.id', ondelete='RESTRICT'), nullable=False),
        sa.Column('name', sa.String(255), nullable=False),
        sa.Column('state', sa.String(30), nullable=False, server_default='UNKNOWN'),
        sa.Column('enabled', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint('workspace_id', 'provider_id', 'name', name='uq_ai_hub_account_workspace_provider_name'),
    )
    op.create_index('ix_ai_hub_account_workspace', 'ai_hub_provider_accounts', ['workspace_id'])


def downgrade() -> None:
    op.drop_index('ix_ai_hub_account_workspace', table_name='ai_hub_provider_accounts')
    op.drop_table('ai_hub_provider_accounts')
