-- AI Hub core tables (mirrors the Python/Alembic ai_hub models).
-- Idempotent: safe to run against a database already migrated by Alembic.
-- Table and column names are kept identical to the Python backend so both
-- services can share one database during the Strangler-Fig transition.

CREATE TABLE IF NOT EXISTS ai_hub_workspaces (
    id SERIAL PRIMARY KEY,
    name VARCHAR(255) NOT NULL,
    slug VARCHAR(120) NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_workspace_slug UNIQUE (slug)
);

CREATE TABLE IF NOT EXISTS user_identities (
    id SERIAL PRIMARY KEY,
    issuer VARCHAR(500) NOT NULL,
    subject VARCHAR(255) NOT NULL,
    email VARCHAR(320),
    display_name VARCHAR(255),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at TIMESTAMPTZ,
    CONSTRAINT uq_user_identity_issuer_subject UNIQUE (issuer, subject)
);
CREATE INDEX IF NOT EXISTS ix_user_identity_subject ON user_identities (subject);

CREATE TABLE IF NOT EXISTS ai_hub_workspace_memberships (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    user_identity_id INTEGER NOT NULL REFERENCES user_identities(id) ON DELETE CASCADE,
    role VARCHAR(40) NOT NULL DEFAULT 'member',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_workspace_member UNIQUE (workspace_id, user_identity_id)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_workspace_membership_user ON ai_hub_workspace_memberships (user_identity_id);

CREATE TABLE IF NOT EXISTS ai_hub_providers (
    id SERIAL PRIMARY KEY,
    key VARCHAR(120) NOT NULL,
    display_name VARCHAR(255) NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    capabilities_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_provider_key UNIQUE (key)
);

CREATE TABLE IF NOT EXISTS ai_hub_provider_models (
    id SERIAL PRIMARY KEY,
    provider_id INTEGER NOT NULL REFERENCES ai_hub_providers(id) ON DELETE CASCADE,
    model_key VARCHAR(160) NOT NULL,
    display_name VARCHAR(255),
    alias VARCHAR(160),
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    input_price_per_1m NUMERIC(24, 8),
    output_price_per_1m NUMERIC(24, 8),
    context_window INTEGER,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ,
    CONSTRAINT uq_ai_hub_provider_model UNIQUE (provider_id, model_key)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_provider_model_provider ON ai_hub_provider_models (provider_id);

CREATE TABLE IF NOT EXISTS ai_hub_provider_accounts (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    provider_id INTEGER NOT NULL REFERENCES ai_hub_providers(id) ON DELETE RESTRICT,
    name VARCHAR(255) NOT NULL,
    state VARCHAR(30) NOT NULL DEFAULT 'UNKNOWN',
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ,
    CONSTRAINT uq_ai_hub_account_workspace_provider_name UNIQUE (workspace_id, provider_id, name)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_account_workspace ON ai_hub_provider_accounts (workspace_id);

CREATE TABLE IF NOT EXISTS ai_hub_credential_references (
    id SERIAL PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES ai_hub_provider_accounts(id) ON DELETE CASCADE,
    secret_ref VARCHAR(500) NOT NULL,
    status VARCHAR(30) NOT NULL DEFAULT 'UNKNOWN',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    rotated_at TIMESTAMPTZ,
    CONSTRAINT uq_ai_hub_credential_account UNIQUE (account_id)
);

CREATE TABLE IF NOT EXISTS ai_hub_routing_policies (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    provider_id INTEGER NOT NULL REFERENCES ai_hub_providers(id) ON DELETE CASCADE,
    mode VARCHAR(30) NOT NULL DEFAULT 'MANUAL',
    allow_fallback BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ,
    CONSTRAINT uq_ai_hub_routing_workspace_provider UNIQUE (workspace_id, provider_id)
);

CREATE TABLE IF NOT EXISTS ai_hub_usage_events (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    provider_id INTEGER REFERENCES ai_hub_providers(id) ON DELETE RESTRICT,
    account_id INTEGER REFERENCES ai_hub_provider_accounts(id) ON DELETE SET NULL,
    model VARCHAR(160) NOT NULL,
    source VARCHAR(30) NOT NULL DEFAULT 'UNKNOWN',
    input_tokens INTEGER,
    output_tokens INTEGER,
    estimated_cost NUMERIC(24, 8),
    status VARCHAR(30) NOT NULL,
    request_id VARCHAR(120),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_usage_workspace_time ON ai_hub_usage_events (workspace_id, created_at);
CREATE INDEX IF NOT EXISTS ix_ai_hub_usage_request ON ai_hub_usage_events (request_id);

CREATE TABLE IF NOT EXISTS ai_hub_gateway_api_keys (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    name VARCHAR(255) NOT NULL,
    key_hash VARCHAR(128) NOT NULL,
    scopes_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    expires_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_gateway_key_hash UNIQUE (key_hash)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_gateway_key_workspace ON ai_hub_gateway_api_keys (workspace_id);

CREATE TABLE IF NOT EXISTS ai_hub_activity_events (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    actor_user_identity_id INTEGER REFERENCES user_identities(id) ON DELETE SET NULL,
    action VARCHAR(120) NOT NULL,
    resource_type VARCHAR(80) NOT NULL,
    resource_id VARCHAR(120),
    request_id VARCHAR(120),
    metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_activity_workspace_time ON ai_hub_activity_events (workspace_id, created_at);
CREATE INDEX IF NOT EXISTS ix_ai_hub_activity_request ON ai_hub_activity_events (request_id);