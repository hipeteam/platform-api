"""store each quota reset window as normalized JSON

Revision ID: 202611100004
Revises: 202611100003
Create Date: 2026-11-08
"""

from alembic import op
import sqlalchemy as sa


revision = "202611100004"
down_revision = "202611100003"
branch_labels = None
depends_on = None


def upgrade() -> None:
    inspector = sa.inspect(op.get_bind())
    columns = {column["name"] for column in inspector.get_columns("ai_hub_user_quotas")}
    if "quota_windows_json" not in columns:
        op.add_column("ai_hub_user_quotas", sa.Column("quota_windows_json", sa.JSON(), nullable=True))


def downgrade() -> None:
    inspector = sa.inspect(op.get_bind())
    columns = {column["name"] for column in inspector.get_columns("ai_hub_user_quotas")}
    if "quota_windows_json" in columns:
        with op.batch_alter_table("ai_hub_user_quotas") as batch_op:
            batch_op.drop_column("quota_windows_json")
