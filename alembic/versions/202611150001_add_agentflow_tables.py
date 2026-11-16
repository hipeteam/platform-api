"""add agentflow tables

Revision ID: 202611150001
Revises: 202611140001
Create Date: 2026-11-15 07:17:15.692323

"""
from typing import Sequence, Union

from alembic import op
import sqlalchemy as sa


# revision identifiers, used by Alembic.
revision: str = '202611150001'
down_revision: Union[str, Sequence[str], None] = '202611140001'
branch_labels: Union[str, Sequence[str], None] = None
depends_on: Union[str, Sequence[str], None] = None


def upgrade() -> None:
    op.create_table(
        'agentflow_agents',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('name', sa.String(length=255), nullable=False),
        sa.Column('description', sa.Text(), nullable=True),
        sa.Column('role', sa.String(length=100), nullable=False),
        sa.Column('engine', sa.String(length=50), nullable=False),
        sa.Column('provider_id', sa.UUID(), nullable=True),
        sa.Column('model', sa.String(length=255), nullable=True),
        sa.Column('system_instructions', sa.Text(), nullable=True),
        sa.Column('capabilities_json', sa.JSON(), nullable=False),
        sa.Column('permissions_json', sa.JSON(), nullable=False),
        sa.Column('workspace_permissions_json', sa.JSON(), nullable=False),
        sa.Column('timeout_seconds', sa.Integer(), nullable=False),
        sa.Column('retry_policy_json', sa.JSON(), nullable=False),
        sa.Column('enabled', sa.Boolean(), server_default=sa.text('true'), nullable=False),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_agent_enabled', 'agentflow_agents', ['enabled'], unique=False)
    op.create_index('ix_agentflow_agent_role', 'agentflow_agents', ['role'], unique=False)

    op.create_table(
        'agentflow_mcp_servers',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('name', sa.String(length=255), nullable=False),
        sa.Column('transport', sa.String(length=20), nullable=False),
        sa.Column('config_json', sa.JSON(), nullable=False),
        sa.Column('enabled', sa.Boolean(), server_default=sa.text('true'), nullable=False),
        sa.Column('allowed_tools_json', sa.JSON(), nullable=False),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_mcp_enabled', 'agentflow_mcp_servers', ['enabled'], unique=False)

    op.create_table(
        'agentflow_providers',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('name', sa.String(length=255), nullable=False),
        sa.Column('type', sa.String(length=50), nullable=False),
        sa.Column('config_schema_json', sa.JSON(), nullable=False),
        sa.Column('enabled', sa.Boolean(), server_default=sa.text('true'), nullable=False),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_provider_enabled', 'agentflow_providers', ['enabled'], unique=False)
    op.create_index('ix_agentflow_provider_type', 'agentflow_providers', ['type'], unique=False)
    op.create_index(
        op.f('ix_agentflow_providers_name'), 'agentflow_providers', ['name'], unique=True
    )

    op.create_table(
        'agentflow_runtimes',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('name', sa.String(length=255), nullable=False),
        sa.Column('pairing_token_hash', sa.String(length=64), nullable=False),
        sa.Column('status', sa.String(length=50), server_default='disconnected', nullable=False),
        sa.Column('last_heartbeat', sa.DateTime(timezone=True), nullable=True),
        sa.Column('jwt_token_hash', sa.String(length=64), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_runtime_status', 'agentflow_runtimes', ['status'], unique=False)
    op.create_index(
        op.f('ix_agentflow_runtimes_pairing_token_hash'),
        'agentflow_runtimes',
        ['pairing_token_hash'],
        unique=True,
    )

    op.create_table(
        'agentflow_skills',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('name', sa.String(length=255), nullable=False),
        sa.Column('description', sa.Text(), nullable=True),
        sa.Column('version', sa.String(length=50), nullable=True),
        sa.Column('config_json', sa.JSON(), nullable=False),
        sa.Column('permissions_json', sa.JSON(), nullable=False),
        sa.Column('enabled', sa.Boolean(), server_default=sa.text('true'), nullable=False),
        sa.Column('source_path', sa.String(length=500), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_skill_enabled', 'agentflow_skills', ['enabled'], unique=False)

    op.create_table(
        'agentflow_workflows',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('name', sa.String(length=255), nullable=False),
        sa.Column('mode', sa.String(length=20), nullable=False),
        sa.Column('definition_json', sa.JSON(), nullable=False),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.PrimaryKeyConstraint('id'),
    )

    op.create_table(
        'agentflow_runs',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('workflow_id', sa.UUID(), nullable=False),
        sa.Column('runtime_id', sa.UUID(), nullable=True),
        sa.Column('workspace_id', sa.UUID(), nullable=True),
        sa.Column('status', sa.String(length=50), server_default='pending', nullable=False),
        sa.Column('current_step_id', sa.String(length=255), nullable=True),
        sa.Column('input_artifact_ref', sa.Text(), nullable=True),
        sa.Column('output_artifact_ref', sa.Text(), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('completed_at', sa.DateTime(timezone=True), nullable=True),
        sa.ForeignKeyConstraint(['runtime_id'], ['agentflow_runtimes.id'], ondelete='SET NULL'),
        sa.ForeignKeyConstraint(['workflow_id'], ['agentflow_workflows.id'], ondelete='CASCADE'),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_run_runtime_id', 'agentflow_runs', ['runtime_id'], unique=False)
    op.create_index('ix_agentflow_run_status', 'agentflow_runs', ['status'], unique=False)
    op.create_index('ix_agentflow_run_workflow_id', 'agentflow_runs', ['workflow_id'], unique=False)

    op.create_table(
        'agentflow_workspaces',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('runtime_id', sa.UUID(), nullable=False),
        sa.Column('name', sa.String(length=255), nullable=False),
        sa.Column('path', sa.String(length=500), nullable=False),
        sa.Column('git_remote', sa.String(length=500), nullable=True),
        sa.Column('default_branch', sa.String(length=100), nullable=True),
        sa.Column('is_active', sa.Boolean(), server_default=sa.text('true'), nullable=False),
        sa.Column('created_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('updated_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.ForeignKeyConstraint(['runtime_id'], ['agentflow_runtimes.id'], ondelete='CASCADE'),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_workspace_active', 'agentflow_workspaces', ['is_active'], unique=False)
    op.create_index('ix_agentflow_workspace_runtime_id', 'agentflow_workspaces', ['runtime_id'], unique=False)

    op.create_table(
        'agentflow_approvals',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('run_id', sa.UUID(), nullable=False),
        sa.Column('step_id', sa.String(length=255), nullable=False),
        sa.Column('action', sa.String(length=100), nullable=False),
        sa.Column('risk_level', sa.String(length=20), nullable=False),
        sa.Column('status', sa.String(length=20), nullable=False),
        sa.Column('requested_at', sa.DateTime(timezone=True), server_default=sa.text('now()'), nullable=False),
        sa.Column('resolved_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('resolved_by', sa.UUID(), nullable=True),
        sa.Column('resolution_note', sa.Text(), nullable=True),
        sa.ForeignKeyConstraint(['run_id'], ['agentflow_runs.id'], ondelete='CASCADE'),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_approval_run_id', 'agentflow_approvals', ['run_id'], unique=False)
    op.create_index('ix_agentflow_approval_status', 'agentflow_approvals', ['status'], unique=False)

    op.create_table(
        'agentflow_run_steps',
        sa.Column('id', sa.UUID(), server_default=sa.text('gen_random_uuid()'), nullable=False),
        sa.Column('run_id', sa.UUID(), nullable=False),
        sa.Column('step_id', sa.String(length=255), nullable=False),
        sa.Column('agent_id', sa.UUID(), nullable=True),
        sa.Column('status', sa.String(length=50), nullable=False),
        sa.Column('input_artifact_ref', sa.Text(), nullable=True),
        sa.Column('output_artifact_ref', sa.Text(), nullable=True),
        sa.Column('error_summary', sa.Text(), nullable=True),
        sa.Column('started_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('completed_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('retry_count', sa.Integer(), nullable=False),
        sa.ForeignKeyConstraint(['agent_id'], ['agentflow_agents.id'], ondelete='SET NULL'),
        sa.ForeignKeyConstraint(['run_id'], ['agentflow_runs.id'], ondelete='CASCADE'),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_agentflow_run_step_run_id', 'agentflow_run_steps', ['run_id'], unique=False)
    op.create_index('ix_agentflow_run_step_status', 'agentflow_run_steps', ['status'], unique=False)


def downgrade() -> None:
    op.drop_index('ix_agentflow_run_step_status', table_name='agentflow_run_steps')
    op.drop_index('ix_agentflow_run_step_run_id', table_name='agentflow_run_steps')
    op.drop_table('agentflow_run_steps')
    op.drop_index('ix_agentflow_approval_status', table_name='agentflow_approvals')
    op.drop_index('ix_agentflow_approval_run_id', table_name='agentflow_approvals')
    op.drop_table('agentflow_approvals')
    op.drop_index('ix_agentflow_workspace_runtime_id', table_name='agentflow_workspaces')
    op.drop_index('ix_agentflow_workspace_active', table_name='agentflow_workspaces')
    op.drop_table('agentflow_workspaces')
    op.drop_index('ix_agentflow_run_workflow_id', table_name='agentflow_runs')
    op.drop_index('ix_agentflow_run_status', table_name='agentflow_runs')
    op.drop_index('ix_agentflow_run_runtime_id', table_name='agentflow_runs')
    op.drop_table('agentflow_runs')
    op.drop_table('agentflow_workflows')
    op.drop_index('ix_agentflow_skill_enabled', table_name='agentflow_skills')
    op.drop_table('agentflow_skills')
    op.drop_index(op.f('ix_agentflow_runtimes_pairing_token_hash'), table_name='agentflow_runtimes')
    op.drop_index('ix_agentflow_runtime_status', table_name='agentflow_runtimes')
    op.drop_table('agentflow_runtimes')
    op.drop_index(op.f('ix_agentflow_providers_name'), table_name='agentflow_providers')
    op.drop_index('ix_agentflow_provider_type', table_name='agentflow_providers')
    op.drop_index('ix_agentflow_provider_enabled', table_name='agentflow_providers')
    op.drop_table('agentflow_providers')
    op.drop_index('ix_agentflow_mcp_enabled', table_name='agentflow_mcp_servers')
    op.drop_table('agentflow_mcp_servers')
    op.drop_index('ix_agentflow_agent_role', table_name='agentflow_agents')
    op.drop_index('ix_agentflow_agent_enabled', table_name='agentflow_agents')
    op.drop_table('agentflow_agents')
