"""persist AI Hub admin sessions to survive backend restarts

Revision ID: 202611100003
Revises: 202611100002
Create Date: 2026-11-09

Creates the ai_hub_admin_sessions table which stores hashed bearer tokens for
AI Hub administrator sessions.  Keeping the token hash in the database allows
sessions to survive backend restarts while the raw token stays only on the
client side.
"""

from alembic import op
import sqlalchemy as sa

revision = "202611100003"
down_revision = "202611100002"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "ai_hub_admin_sessions",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("token_hash", sa.String(64), nullable=False, unique=True),
        sa.Column("subject", sa.String(255), nullable=False),
        sa.Column("display_name", sa.String(255), nullable=True),
        sa.Column("email", sa.String(320), nullable=True),
        sa.Column("roles", sa.Text(), nullable=False, server_default=""),
        sa.Column("scopes", sa.Text(), nullable=False, server_default=""),
        sa.Column(
            "issued_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.now(),
        ),
        sa.Column("expires_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column(
            "revoked",
            sa.Boolean(),
            nullable=False,
            server_default=sa.false(),
        ),
    )
    op.create_index(
        "ix_ai_hub_admin_sessions_token_hash",
        "ai_hub_admin_sessions",
        ["token_hash"],
    )
    op.create_index(
        "ix_ai_hub_admin_sessions_expires_at",
        "ai_hub_admin_sessions",
        ["expires_at"],
    )


def downgrade() -> None:
    op.drop_index("ix_ai_hub_admin_sessions_expires_at", table_name="ai_hub_admin_sessions")
    op.drop_index("ix_ai_hub_admin_sessions_token_hash", table_name="ai_hub_admin_sessions")
    op.drop_table("ai_hub_admin_sessions")
