"""add password_reset_tokens table for OTP forgot-password flow

Revision ID: 202611100004
Revises: 202611100003
Create Date: 2026-11-10

Stores short-lived 6-digit OTP codes keyed by email address.
Tokens expire after 10 minutes and are marked used on first consumption.
"""

from alembic import op
import sqlalchemy as sa

revision = "202611100004"
down_revision = "202611100003"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "password_reset_tokens",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("email", sa.String(120), nullable=False),
        sa.Column("otp", sa.String(6), nullable=False),
        sa.Column("expires_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("used", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
    )
    op.create_index(
        "ix_password_reset_tokens_email",
        "password_reset_tokens",
        ["email"],
    )


def downgrade() -> None:
    op.drop_index("ix_password_reset_tokens_email", table_name="password_reset_tokens")
    op.drop_table("password_reset_tokens")
