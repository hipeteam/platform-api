"""shared counter store for rate limiting and failed-login tracking

Revision ID: 202611120001
Revises: 202611100005
Create Date: 2026-11-12
"""

from alembic import op
import sqlalchemy as sa

revision = "202611120001"
down_revision = "202611100005"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "rate_limit_events",
        sa.Column("id", sa.Integer(), primary_key=True, autoincrement=True),
        sa.Column("scope", sa.String(length=64), nullable=False, server_default="http_rate_limit"),
        sa.Column("counter_key", sa.String(length=512), nullable=False),
        sa.Column("event_ts", sa.Float(), nullable=False),
        sa.Column("member", sa.String(length=128), nullable=False),
        sa.Column("expires_at", sa.DateTime(timezone=True), nullable=False),
    )
    op.create_index(
        "ix_rate_limit_events_scope_key_ts",
        "rate_limit_events",
        ["scope", "counter_key", "event_ts"],
    )
    op.create_index(
        "ix_rate_limit_events_expires_at",
        "rate_limit_events",
        ["expires_at"],
    )

    op.create_table(
        "failed_login_counters",
        sa.Column("id", sa.Integer(), primary_key=True, autoincrement=True),
        sa.Column("scope", sa.String(length=64), nullable=False, server_default="failed_login"),
        sa.Column("counter_key", sa.String(length=512), nullable=False),
        sa.Column("window_start", sa.Float(), nullable=False),
        sa.Column("failures", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("expires_at", sa.DateTime(timezone=True), nullable=False),
        sa.Column("updated_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now(), onupdate=sa.func.now()),
        sa.UniqueConstraint("scope", "counter_key", name="uq_failed_login_counters_scope_key"),
    )
    op.create_index(
        "ix_failed_login_counters_expires_at",
        "failed_login_counters",
        ["expires_at"],
    )


def downgrade() -> None:
    op.drop_index("ix_failed_login_counters_expires_at", table_name="failed_login_counters")
    op.drop_table("failed_login_counters")
    op.drop_index("ix_rate_limit_events_expires_at", table_name="rate_limit_events")
    op.drop_index("ix_rate_limit_events_scope_key_ts", table_name="rate_limit_events")
    op.drop_table("rate_limit_events")
