-- Seed a default AI Gateway workspace if empty, and add `ai_hub_combos`
-- for Smart 3-Tier Fallback Combos (9Router / OmniRoute style).
-- Idempotent and safe against both fresh DBs and legacy Alembic DBs.

INSERT INTO ai_hub_workspaces (name, slug, is_active)
SELECT 'Default Workspace', 'default', TRUE
WHERE NOT EXISTS (SELECT 1 FROM ai_hub_workspaces);

CREATE TABLE IF NOT EXISTS ai_hub_combos (
    id SERIAL PRIMARY KEY,
    workspace_id INTEGER NOT NULL REFERENCES ai_hub_workspaces(id) ON DELETE CASCADE,
    name VARCHAR(120) NOT NULL,
    description VARCHAR(500) NOT NULL DEFAULT '',
    targets_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_ai_hub_combo_workspace_name UNIQUE (workspace_id, name)
);
CREATE INDEX IF NOT EXISTS ix_ai_hub_combos_workspace ON ai_hub_combos (workspace_id);
