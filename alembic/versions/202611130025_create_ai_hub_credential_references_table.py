"""create ai hub credential references table

Revision ID: 202611130025
Revises: 202611130024
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130025"
down_revision = '202611130024'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_credential_references',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('account_id', sa.Integer(), sa.ForeignKey('ai_hub_provider_accounts.id', ondelete='CASCADE'), nullable=False),
        sa.Column('secret_ref', sa.String(500), nullable=False),
        sa.Column('status', sa.String(30), nullable=False, server_default='UNKNOWN'),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('rotated_at', sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint('account_id', name='uq_ai_hub_credential_account'),
    )


def downgrade() -> None:
    op.drop_table('ai_hub_credential_references')
