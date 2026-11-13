"""create ai hub workspaces table

Revision ID: 202611130021
Revises: 202611130020
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130021"
down_revision = '202611130020'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_workspaces',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('name', sa.String(255), nullable=False),
        sa.Column('slug', sa.String(120), nullable=False, unique=True),
        sa.Column('is_active', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    op.create_index('ix_ai_hub_workspaces_slug', 'ai_hub_workspaces', ['slug'], unique=True)


def downgrade() -> None:
    op.drop_index('ix_ai_hub_workspaces_slug', table_name='ai_hub_workspaces')
    op.drop_table('ai_hub_workspaces')
