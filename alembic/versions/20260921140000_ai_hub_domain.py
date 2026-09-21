"""add AI Hub provider, usage, routing and audit foundation

Revision ID: 20260921140000
Revises: 20260921130000
"""

from alembic import op
import sqlalchemy as sa


revision = "20260921140000"
down_revision = "20260921130000"
branch_labels = None
depends_on = None


def upgrade():
    op.create_table("ai_hub_providers", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("key", sa.String(120), nullable=False), sa.Column("display_name", sa.String(255), nullable=False), sa.Column("enabled", sa.Boolean(), nullable=False, server_default=sa.true()), sa.Column("capabilities_json", sa.JSON(), nullable=False), sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()), sa.UniqueConstraint("key", name="uq_ai_hub_providers_key"))
    op.create_index("ix_ai_hub_providers_key", "ai_hub_providers", ["key"], unique=True)
    op.create_table("ai_hub_provider_accounts", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("workspace_id", sa.Integer(), nullable=False), sa.Column("provider_id", sa.Integer(), nullable=False), sa.Column("name", sa.String(255), nullable=False), sa.Column("state", sa.String(30), nullable=False, server_default="UNKNOWN"), sa.Column("enabled", sa.Boolean(), nullable=False, server_default=sa.true()), sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()), sa.Column("updated_at", sa.DateTime(timezone=True)), sa.ForeignKeyConstraint(["workspace_id"], ["ai_hub_workspaces.id"], ondelete="CASCADE"), sa.ForeignKeyConstraint(["provider_id"], ["ai_hub_providers.id"], ondelete="RESTRICT"), sa.UniqueConstraint("workspace_id", "provider_id", "name", name="uq_ai_hub_account_workspace_provider_name"))
    op.create_index("ix_ai_hub_account_workspace", "ai_hub_provider_accounts", ["workspace_id"])
    op.create_table("ai_hub_credential_references", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("account_id", sa.Integer(), nullable=False), sa.Column("secret_ref", sa.String(500), nullable=False), sa.Column("status", sa.String(30), nullable=False, server_default="UNKNOWN"), sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()), sa.Column("rotated_at", sa.DateTime(timezone=True)), sa.ForeignKeyConstraint(["account_id"], ["ai_hub_provider_accounts.id"], ondelete="CASCADE"), sa.UniqueConstraint("account_id", name="uq_ai_hub_credential_account"))
    op.create_table("ai_hub_usage_events", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("workspace_id", sa.Integer(), nullable=False), sa.Column("provider_id", sa.Integer()), sa.Column("account_id", sa.Integer()), sa.Column("model", sa.String(160), nullable=False), sa.Column("source", sa.String(30), nullable=False, server_default="UNKNOWN"), sa.Column("input_tokens", sa.Integer()), sa.Column("output_tokens", sa.Integer()), sa.Column("estimated_cost", sa.Numeric(24, 8)), sa.Column("status", sa.String(30), nullable=False), sa.Column("request_id", sa.String(120)), sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()), sa.ForeignKeyConstraint(["workspace_id"], ["ai_hub_workspaces.id"], ondelete="CASCADE"), sa.ForeignKeyConstraint(["provider_id"], ["ai_hub_providers.id"], ondelete="RESTRICT"), sa.ForeignKeyConstraint(["account_id"], ["ai_hub_provider_accounts.id"], ondelete="SET NULL"))
    op.create_index("ix_ai_hub_usage_workspace_time", "ai_hub_usage_events", ["workspace_id", "created_at"])
    op.create_index("ix_ai_hub_usage_request", "ai_hub_usage_events", ["request_id"])
    op.create_table("ai_hub_routing_policies", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("workspace_id", sa.Integer(), nullable=False), sa.Column("provider_id", sa.Integer(), nullable=False), sa.Column("mode", sa.String(30), nullable=False, server_default="MANUAL"), sa.Column("allow_fallback", sa.Boolean(), nullable=False, server_default=sa.false()), sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()), sa.Column("updated_at", sa.DateTime(timezone=True)), sa.ForeignKeyConstraint(["workspace_id"], ["ai_hub_workspaces.id"], ondelete="CASCADE"), sa.ForeignKeyConstraint(["provider_id"], ["ai_hub_providers.id"], ondelete="CASCADE"), sa.UniqueConstraint("workspace_id", "provider_id", name="uq_ai_hub_routing_workspace_provider"))
    op.create_table("ai_hub_gateway_api_keys", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("workspace_id", sa.Integer(), nullable=False), sa.Column("name", sa.String(255), nullable=False), sa.Column("key_hash", sa.String(128), nullable=False), sa.Column("scopes_json", sa.JSON(), nullable=False), sa.Column("expires_at", sa.DateTime(timezone=True)), sa.Column("revoked_at", sa.DateTime(timezone=True)), sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()), sa.ForeignKeyConstraint(["workspace_id"], ["ai_hub_workspaces.id"], ondelete="CASCADE"), sa.UniqueConstraint("key_hash", name="uq_ai_hub_gateway_key_hash"))
    op.create_index("ix_ai_hub_gateway_key_workspace", "ai_hub_gateway_api_keys", ["workspace_id"])
    op.create_table("ai_hub_activity_events", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("workspace_id", sa.Integer(), nullable=False), sa.Column("actor_user_identity_id", sa.Integer()), sa.Column("action", sa.String(120), nullable=False), sa.Column("resource_type", sa.String(80), nullable=False), sa.Column("resource_id", sa.String(120)), sa.Column("request_id", sa.String(120)), sa.Column("metadata_json", sa.JSON(), nullable=False), sa.Column("created_at", sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()), sa.ForeignKeyConstraint(["workspace_id"], ["ai_hub_workspaces.id"], ondelete="CASCADE"), sa.ForeignKeyConstraint(["actor_user_identity_id"], ["user_identities.id"], ondelete="SET NULL"))
    op.create_index("ix_ai_hub_activity_workspace_time", "ai_hub_activity_events", ["workspace_id", "created_at"])
    op.create_index("ix_ai_hub_activity_request", "ai_hub_activity_events", ["request_id"])


def downgrade():
    for index_name, table_name in [("ix_ai_hub_activity_request", "ai_hub_activity_events"), ("ix_ai_hub_activity_workspace_time", "ai_hub_activity_events")]: op.drop_index(index_name, table_name=table_name)
    op.drop_table("ai_hub_activity_events")
    op.drop_index("ix_ai_hub_gateway_key_workspace", table_name="ai_hub_gateway_api_keys")
    op.drop_table("ai_hub_gateway_api_keys")
    op.drop_table("ai_hub_routing_policies")
    for index_name, table_name in [("ix_ai_hub_usage_request", "ai_hub_usage_events"), ("ix_ai_hub_usage_workspace_time", "ai_hub_usage_events")]: op.drop_index(index_name, table_name=table_name)
    op.drop_table("ai_hub_usage_events")
    op.drop_table("ai_hub_credential_references")
    op.drop_index("ix_ai_hub_account_workspace", table_name="ai_hub_provider_accounts")
    op.drop_table("ai_hub_provider_accounts")
    op.drop_index("ix_ai_hub_providers_key", table_name="ai_hub_providers")
    op.drop_table("ai_hub_providers")
