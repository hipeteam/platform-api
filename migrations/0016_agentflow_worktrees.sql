-- AgentFlow worktrees + review bundles (Phase 6)
CREATE TABLE IF NOT EXISTS agentflow_worktrees (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    runtime_id UUID NOT NULL REFERENCES agentflow_runtimes(id) ON DELETE CASCADE,
    repo_path TEXT NOT NULL,
    worktree_path TEXT NOT NULL UNIQUE,
    branch TEXT NOT NULL,
    slug TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    dirty BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_agentflow_worktrees_runtime_status
    ON agentflow_worktrees(runtime_id, status);
CREATE INDEX IF NOT EXISTS ix_agentflow_worktrees_slug
    ON agentflow_worktrees(slug);

CREATE TABLE IF NOT EXISTS agentflow_review_bundles (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    worktree_id UUID NOT NULL REFERENCES agentflow_worktrees(id) ON DELETE CASCADE,
    run_id UUID,
    markdown TEXT NOT NULL,
    bytes BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_agentflow_review_bundles_worktree
    ON agentflow_review_bundles(worktree_id);
