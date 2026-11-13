"""create ai hub gateway api keys table

Revision ID: 202611130028
Revises: 202611130027
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130028"
down_revision = '202611130027'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_gateway_api_keys',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('workspace_id', sa.Integer(), sa.ForeignKey('ai_hub_workspaces.id', ondelete='CASCADE'), nullable=False),
        sa.Column('name', sa.String(255), nullable=False),
        sa.Column('key_hash', sa.String(128), nullable=False, unique=True),
        sa.Column('scopes_json', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('expires_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('revoked_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    op.create_index('ix_ai_hub_gateway_key_workspace', 'ai_hub_gateway_api_keys', ['workspace_id'])


def downgrade() -> None:
    op.drop_index('ix_ai_hub_gateway_key_workspace', table_name='ai_hub_gateway_api_keys')
    op.drop_table('ai_hub_gateway_api_keys')
