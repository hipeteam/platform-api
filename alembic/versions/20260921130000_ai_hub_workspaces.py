"""add AI Hub workspaces and memberships

Revision ID: 20260921130000
Revises: 20260921120000
"""

from alembic import op
import sqlalchemy as sa


revision = "20260921130000"
down_revision = "20260921120000"
branch_labels = None
depends_on = None


def upgrade():
    op.create_table(
        "ai_hub_workspaces",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("name", sa.String(length=255), nullable=False),
        sa.Column("slug", sa.String(length=120), nullable=False),
        sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.UniqueConstraint("slug", name="uq_ai_hub_workspaces_slug"),
    )
    op.create_index("ix_ai_hub_workspaces_slug", "ai_hub_workspaces", ["slug"], unique=True)
    op.create_table(
        "ai_hub_workspace_memberships",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("workspace_id", sa.Integer(), nullable=False),
        sa.Column("user_identity_id", sa.Integer(), nullable=False),
        sa.Column("role", sa.String(length=40), nullable=False, server_default="member"),
        sa.Column("is_active", sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.ForeignKeyConstraint(["workspace_id"], ["ai_hub_workspaces.id"], ondelete="CASCADE"),
        sa.ForeignKeyConstraint(["user_identity_id"], ["user_identities.id"], ondelete="CASCADE"),
        sa.UniqueConstraint("workspace_id", "user_identity_id", name="uq_ai_hub_workspace_member"),
    )
    op.create_index("ix_ai_hub_workspace_membership_user", "ai_hub_workspace_memberships", ["user_identity_id"])


def downgrade():
    op.drop_index("ix_ai_hub_workspace_membership_user", table_name="ai_hub_workspace_memberships")
    op.drop_table("ai_hub_workspace_memberships")
    op.drop_index("ix_ai_hub_workspaces_slug", table_name="ai_hub_workspaces")
    op.drop_table("ai_hub_workspaces")
