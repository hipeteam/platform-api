-- Complete AI Hub control-plane schema: roles, workspaces, identities,
-- memberships, platform quota resets, user quotas, quota sync agents, and secrets.
-- Matches live Supabase Postgres schema 1:1 and uses IF NOT EXISTS so applying
-- against an already-migrated database or a fresh local database both succeed.

CREATE TABLE IF NOT EXISTS roles (
    id SERIAL PRIMARY KEY,
    code VARCHAR NOT NULL,
    name VARCHAR NOT NULL,
    description VARCHAR,
    permissions_json JSON NOT NULL DEFAULT '[]'::json,
    is_system BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_roles_code UNIQUE (code)
);
CREATE INDEX IF NOT EXISTS ix_roles_code ON roles (code);

INSERT INTO roles (code, name, description, permissions_json, is_system)
SELECT v.code, v.name, v.description, v.permissions_json::json, v.is_system
FROM (VALUES
    ('admin', 'Quản trị viên toàn hệ thống', 'Toàn quyền quản trị hệ thống, người dùng, quota và dữ liệu game', '["*"]', TRUE),
    ('owner', 'Chủ sở hữu hệ thống', 'Toàn quyền tối cao: quản trị, phát triển, và phân quyền vai trò', '["*"]', TRUE),
    ('developer', 'Nhà phát triển / Vận hành', 'Quyền cấu hình hệ thống, AI Hub và dữ liệu game', '["read:*", "write:game", "write:ai_hub"]', TRUE),
    ('member', 'Thành viên / Game thủ', 'Người chơi tiêu chuẩn, trải nghiệm game và dịch vụ', '["read:game", "play:game"]', TRUE)
) AS v(code, name, description, permissions_json, is_system)
WHERE NOT EXISTS (SELECT 1 FROM roles r WHERE r.code = v.code);

CREATE TABLE IF NOT EXISTS user_identities (
    id SERIAL PRIMARY KEY,
    issuer VARCHAR NOT NULL,
    subject VARCHAR NOT NULL,
    email VARCHAR,
    display_name VARCHAR,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at TIMESTAMPTZ,
    CONSTRAINT uq_user_identity_issuer_subject UNIQUE (issuer, subject)
);
CREATE INDEX IF NOT EXISTS ix_user_identity_subject ON user_identities (subject);

CREATE TABLE IF NOT EXISTS ai_hub_workspaces (
    id SERIAL PRIMARY KEY,
    name VARCHAR NOT NULL,
    slug VARCHAR NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_workspace_slug UNIQUE (slug)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_workspaces_slug ON ai_hub_workspaces (slug);

CREATE TABLE IF NOT EXISTS ai_hub_workspace_memberships (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    user_identity_id INTEGER NOT NULL REFERENCES user_identities(id) ON DELETE CASCADE,
    role VARCHAR NOT NULL DEFAULT 'member',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_workspace_member UNIQUE (workspace_id, user_identity_id)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_workspace_membership_user
    ON ai_hub_workspace_memberships (user_identity_id);
CREATE INDEX IF NOT EXISTS ix_ai_hub_workspace_membership_workspace
    ON ai_hub_workspace_memberships (workspace_id);

CREATE TABLE IF NOT EXISTS ai_hub_platform_quota_resets (
    id SERIAL PRIMARY KEY,
    platform_key VARCHAR NOT NULL,
    platform_name VARCHAR NOT NULL,
    reset_at TIMESTAMPTZ,
    timezone VARCHAR NOT NULL DEFAULT 'Asia/Ho_Chi_Minh',
    note TEXT NOT NULL DEFAULT '',
    source VARCHAR NOT NULL DEFAULT 'MANUAL',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_platform_quota_resets_platform_key UNIQUE (platform_key)
);
CREATE UNIQUE INDEX IF NOT EXISTS ix_ai_hub_platform_quota_resets_platform_key
    ON ai_hub_platform_quota_resets (platform_key);

CREATE TABLE IF NOT EXISTS ai_hub_user_quotas (
    id SERIAL PRIMARY KEY,
    platform_key VARCHAR NOT NULL,
    account_name VARCHAR NOT NULL,
    user_email VARCHAR,
    plan_tier VARCHAR NOT NULL DEFAULT 'Free',
    quota_remaining INTEGER,
    quota_limit INTEGER,
    quota_unit VARCHAR NOT NULL DEFAULT 'requests',
    reset_at TIMESTAMPTZ,
    timezone VARCHAR NOT NULL DEFAULT 'Asia/Ho_Chi_Minh',
    cooldown_until TIMESTAMPTZ,
    status VARCHAR NOT NULL DEFAULT 'ACTIVE',
    source VARCHAR NOT NULL DEFAULT 'MANUAL',
    sync_policy_note VARCHAR NOT NULL DEFAULT 'Policy-compliant passive sync only; active scraping prohibited to prevent ban',
    note TEXT NOT NULL DEFAULT '',
    telemetry_json JSON,
    quota_windows_json JSON,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_user_quotas_platform_account UNIQUE (platform_key, account_name)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_user_quotas_platform_key
    ON ai_hub_user_quotas (platform_key);

CREATE TABLE IF NOT EXISTS ai_hub_user_quota_agents (
    id SERIAL PRIMARY KEY,
    quota_id INTEGER NOT NULL REFERENCES ai_hub_user_quotas(id) ON DELETE CASCADE,
    token_hash VARCHAR NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at TIMESTAMPTZ,
    CONSTRAINT uq_ai_hub_user_quota_agents_quota_id UNIQUE (quota_id),
    CONSTRAINT uq_ai_hub_user_quota_agents_token_hash UNIQUE (token_hash)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_user_quota_agents_quota_id
    ON ai_hub_user_quota_agents (quota_id);
CREATE INDEX IF NOT EXISTS ix_ai_hub_user_quota_agents_token_hash
    ON ai_hub_user_quota_agents (token_hash);

CREATE TABLE IF NOT EXISTS ai_hub_secrets (
    id SERIAL PRIMARY KEY,
    name VARCHAR NOT NULL,
    encrypted_value TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_secrets_name UNIQUE (name)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_secrets_name ON ai_hub_secrets (name);
