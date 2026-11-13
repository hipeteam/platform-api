"""create password reset tokens table

Revision ID: 202611130034
Revises: 202611130033
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130034"
down_revision = '202611130033'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'password_reset_tokens',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('email', sa.String(120), nullable=False),
        sa.Column('otp', sa.String(6), nullable=False),
        sa.Column('expires_at', sa.DateTime(timezone=True), nullable=False),
        sa.Column('used', sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    op.create_index('ix_password_reset_tokens_email', 'password_reset_tokens', ['email'])


def downgrade() -> None:
    op.drop_index('ix_password_reset_tokens_email', table_name='password_reset_tokens')
    op.drop_table('password_reset_tokens')
