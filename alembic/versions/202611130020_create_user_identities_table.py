"""create user identities table

Revision ID: 202611130020
Revises: 202611130019
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130020"
down_revision = '202611130019'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'user_identities',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('issuer', sa.String(500), nullable=False),
        sa.Column('subject', sa.String(255), nullable=False),
        sa.Column('email', sa.String(320), nullable=True),
        sa.Column('display_name', sa.String(255), nullable=True),
        sa.Column('is_active', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('last_seen_at', sa.DateTime(timezone=True), nullable=True),
        sa.UniqueConstraint('issuer', 'subject', name='uq_user_identity_issuer_subject'),
    )
    op.create_index('ix_user_identity_subject', 'user_identities', ['subject'])


def downgrade() -> None:
    op.drop_index('ix_user_identity_subject', table_name='user_identities')
    op.drop_table('user_identities')
