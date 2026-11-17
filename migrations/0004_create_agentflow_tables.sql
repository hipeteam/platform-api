-- AgentFlow orchestrator tables (mirrors the Python app/models/agentflow models).
-- Idempotent: safe to run against a database already migrated by Alembic.
-- Table and column names are kept identical to the Python backend so both
-- services can share one database during the Strangler-Fig transition.

CREATE TABLE IF NOT EXISTS agentflow_runtimes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    pairing_token_hash VARCHAR(64) NOT NULL,
    status VARCHAR(50) NOT NULL DEFAULT 'disconnected',
    last_heartbeat TIMESTAMPTZ,
    jwt_token_hash VARCHAR(64),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_agentflow_runtime_pairing UNIQUE (pairing_token_hash)
);
CREATE INDEX IF NOT EXISTS ix_agentflow_runtime_status ON agentflow_runtimes (status);

CREATE TABLE IF NOT EXISTS agentflow_agents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    description TEXT,
    role VARCHAR(100) NOT NULL,
    engine VARCHAR(50) NOT NULL,
    provider_id UUID,
    model VARCHAR(255),
    system_instructions TEXT,
    capabilities_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    permissions_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    workspace_permissions_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    timeout_seconds INTEGER NOT NULL DEFAULT 300,
    retry_policy_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_agentflow_agent_role ON agentflow_agents (role);
CREATE INDEX IF NOT EXISTS ix_agentflow_agent_enabled ON agentflow_agents (enabled);

CREATE TABLE IF NOT EXISTS agentflow_providers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    type VARCHAR(50) NOT NULL,
    config_schema_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_agentflow_provider_name UNIQUE (name)
);
CREATE INDEX IF NOT EXISTS ix_agentflow_provider_type ON agentflow_providers (type);
CREATE INDEX IF NOT EXISTS ix_agentflow_provider_enabled ON agentflow_providers (enabled);

CREATE TABLE IF NOT EXISTS agentflow_workflows (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    mode VARCHAR(20) NOT NULL,
    definition_json JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS agentflow_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    workflow_id UUID NOT NULL REFERENCES agentflow_workflows(id) ON DELETE CASCADE,
    runtime_id UUID REFERENCES agentflow_runtimes(id) ON DELETE SET NULL,
    workspace_id UUID,
    status VARCHAR(50) NOT NULL DEFAULT 'pending',
    current_step_id VARCHAR(255),
    input_artifact_ref TEXT,
    output_artifact_ref TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS ix_agentflow_run_workflow_id ON agentflow_runs (workflow_id);
CREATE INDEX IF NOT EXISTS ix_agentflow_run_status ON agentflow_runs (status);
CREATE INDEX IF NOT EXISTS ix_agentflow_run_runtime_id ON agentflow_runs (runtime_id);

CREATE TABLE IF NOT EXISTS agentflow_run_steps (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    run_id UUID NOT NULL REFERENCES agentflow_runs(id) ON DELETE CASCADE,
    step_id VARCHAR(255) NOT NULL,
    agent_id UUID REFERENCES agentflow_agents(id) ON DELETE SET NULL,
    status VARCHAR(50) NOT NULL DEFAULT 'pending',
    input_artifact_ref TEXT,
    output_artifact_ref TEXT,
    error_summary TEXT,
    started_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ,
    retry_count INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS ix_agentflow_run_step_run_id ON agentflow_run_steps (run_id);
CREATE INDEX IF NOT EXISTS ix_agentflow_run_step_status ON agentflow_run_steps (status);

CREATE TABLE IF NOT EXISTS agentflow_approvals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    run_id UUID NOT NULL REFERENCES agentflow_runs(id) ON DELETE CASCADE,
    step_id VARCHAR(255) NOT NULL,
    action VARCHAR(100) NOT NULL,
    risk_level VARCHAR(20) NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'pending',
    requested_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    resolved_at TIMESTAMPTZ,
    resolved_by UUID,
    resolution_note TEXT
);
CREATE INDEX IF NOT EXISTS ix_agentflow_approval_run_id ON agentflow_approvals (run_id);
CREATE INDEX IF NOT EXISTS ix_agentflow_approval_status ON agentflow_approvals (status);

CREATE TABLE IF NOT EXISTS agentflow_workspaces (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    runtime_id UUID NOT NULL REFERENCES agentflow_runtimes(id) ON DELETE CASCADE,
    name VARCHAR(255) NOT NULL,
    path VARCHAR(500) NOT NULL,
    git_remote VARCHAR(500),
    default_branch VARCHAR(100),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_agentflow_workspace_runtime_id ON agentflow_workspaces (runtime_id);
CREATE INDEX IF NOT EXISTS ix_agentflow_workspace_active ON agentflow_workspaces (is_active);

CREATE TABLE IF NOT EXISTS agentflow_mcp_servers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    transport VARCHAR(20) NOT NULL,
    config_json JSONB NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    allowed_tools_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_agentflow_mcp_enabled ON agentflow_mcp_servers (enabled);

CREATE TABLE IF NOT EXISTS agentflow_skills (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(255) NOT NULL,
    description TEXT,
    version VARCHAR(50),
    config_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    permissions_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    source_path VARCHAR(500),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_agentflow_skill_enabled ON agentflow_skills (enabled);

CREATE TABLE IF NOT EXISTS agentflow_settings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    key VARCHAR(100) NOT NULL,
    value_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_agentflow_setting_key UNIQUE (key)
);

CREATE TABLE IF NOT EXISTS agentflow_runtime_commands (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    runtime_id UUID NOT NULL REFERENCES agentflow_runtimes(id) ON DELETE CASCADE,
    step_id UUID NOT NULL REFERENCES agentflow_run_steps(id) ON DELETE CASCADE,
    command_type VARCHAR(50) NOT NULL DEFAULT 'execute_step',
    payload_json JSONB NOT NULL,
    status VARCHAR(30) NOT NULL DEFAULT 'pending',
    result_json JSONB,
    error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    started_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS ix_agentflow_runtime_command_runtime_id ON agentflow_runtime_commands (runtime_id);
CREATE INDEX IF NOT EXISTS ix_agentflow_runtime_command_status ON agentflow_runtime_commands (status);
CREATE INDEX IF NOT EXISTS ix_agentflow_runtime_command_step_id ON agentflow_runtime_commands (step_id);