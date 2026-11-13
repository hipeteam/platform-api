"""create ai hub workspace memberships table

Revision ID: 202611130022
Revises: 202611130021
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130022"
down_revision = '202611130021'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_workspace_memberships',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('workspace_id', sa.Integer(), sa.ForeignKey('ai_hub_workspaces.id', ondelete='CASCADE'), nullable=False),
        sa.Column('user_identity_id', sa.Integer(), sa.ForeignKey('user_identities.id', ondelete='CASCADE'), nullable=False),
        sa.Column('role', sa.String(40), nullable=False, server_default='member'),
        sa.Column('is_active', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.UniqueConstraint('workspace_id', 'user_identity_id', name='uq_ai_hub_workspace_member'),
    )
    op.create_index('ix_ai_hub_workspace_membership_user', 'ai_hub_workspace_memberships', ['user_identity_id'])


def downgrade() -> None:
    op.drop_index('ix_ai_hub_workspace_membership_user', table_name='ai_hub_workspace_memberships')
    op.drop_table('ai_hub_workspace_memberships')
