"""create ai hub admin sessions table

Revision ID: 202611130033
Revises: 202611130032
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130033"
down_revision = '202611130032'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'ai_hub_admin_sessions',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('token_hash', sa.String(64), nullable=False, unique=True),
        sa.Column('subject', sa.String(255), nullable=False),
        sa.Column('display_name', sa.String(255), nullable=True),
        sa.Column('email', sa.String(320), nullable=True),
        sa.Column('roles', sa.Text(), nullable=False, server_default=''),
        sa.Column('scopes', sa.Text(), nullable=False, server_default=''),
        sa.Column('issued_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('expires_at', sa.DateTime(timezone=True), nullable=False),
        sa.Column('revoked', sa.Boolean(), nullable=False, server_default=sa.false()),
    )
    op.create_index('ix_ai_hub_admin_sessions_token_hash', 'ai_hub_admin_sessions', ['token_hash'])
    op.create_index('ix_ai_hub_admin_sessions_expires_at', 'ai_hub_admin_sessions', ['expires_at'])


def downgrade() -> None:
    op.drop_index('ix_ai_hub_admin_sessions_expires_at', table_name='ai_hub_admin_sessions')
    op.drop_index('ix_ai_hub_admin_sessions_token_hash', table_name='ai_hub_admin_sessions')
    op.drop_table('ai_hub_admin_sessions')
