"""add revocable local quota agents and telemetry snapshots

Revision ID: 202611100003
Revises: 202611100002
Create Date: 2026-11-08
"""

from alembic import op
import sqlalchemy as sa


revision = "202611100003"
down_revision = "202611100002"
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    inspector = sa.inspect(bind)
    quota_columns = {column["name"] for column in inspector.get_columns("ai_hub_user_quotas")}
    if "telemetry_json" not in quota_columns:
        op.add_column("ai_hub_user_quotas", sa.Column("telemetry_json", sa.JSON(), nullable=True))
    with op.batch_alter_table("ai_hub_user_quotas") as batch_op:
        batch_op.alter_column(
            "plan_tier",
            existing_type=sa.String(length=80),
            existing_nullable=False,
            server_default=sa.text("'Free'"),
        )
    if not inspector.has_table("ai_hub_user_quota_agents"):
        op.create_table(
            "ai_hub_user_quota_agents",
            sa.Column("id", sa.Integer(), primary_key=True),
            sa.Column(
                "quota_id",
                sa.Integer(),
                sa.ForeignKey("ai_hub_user_quotas.id", ondelete="CASCADE"),
                nullable=False,
                unique=True,
            ),
            sa.Column("token_hash", sa.String(length=64), nullable=False, unique=True),
            sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
            sa.Column("last_seen_at", sa.DateTime(timezone=True), nullable=True),
        )

    # Remove only the known placeholder rows from the previous seed revision.
    placeholders = [
        ("codex", "admin_openai", "Codex Admin initial quota"),
        ("antigravity", "admin_antigravity", "Antigravity Admin initial quota"),
        ("cursor", "admin_cursor", "Cursor Admin initial quota"),
    ]
    for platform_key, account_name, note in placeholders:
        bind.execute(
            sa.text(
                "DELETE FROM ai_hub_user_quotas "
                "WHERE platform_key = :platform_key AND account_name = :account_name AND note = :note"
            ),
            {"platform_key": platform_key, "account_name": account_name, "note": note},
        )


def downgrade() -> None:
    op.drop_table("ai_hub_user_quota_agents")
    op.drop_column("ai_hub_user_quotas", "telemetry_json")
