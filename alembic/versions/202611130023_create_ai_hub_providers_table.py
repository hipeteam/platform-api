"""create ai hub providers table

Revision ID: 202611130023
Revises: 202611130022
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130023"
down_revision = '202611130022'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_providers',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('key', sa.String(120), nullable=False, unique=True),
        sa.Column('display_name', sa.String(255), nullable=False),
        sa.Column('enabled', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('capabilities_json', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    op.create_index('ix_ai_hub_providers_key', 'ai_hub_providers', ['key'], unique=True)


def downgrade() -> None:
    op.drop_index('ix_ai_hub_providers_key', table_name='ai_hub_providers')
    op.drop_table('ai_hub_providers')
