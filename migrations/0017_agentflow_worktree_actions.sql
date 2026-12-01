ALTER TABLE agentflow_worktrees
    ADD COLUMN IF NOT EXISTS verify_status TEXT NOT NULL DEFAULT 'not_run',
    ADD COLUMN IF NOT EXISTS verify_result_json JSONB,
    ADD COLUMN IF NOT EXISTS verify_updated_at TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS agentflow_worktree_actions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    runtime_id UUID NOT NULL REFERENCES agentflow_runtimes(id) ON DELETE CASCADE,
    worktree_id UUID NOT NULL REFERENCES agentflow_worktrees(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('verify', 'build_review_bundle', 'open_ide')),
    worktree_path TEXT NOT NULL,
    args_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    timeout_secs INTEGER NOT NULL DEFAULT 300 CHECK (timeout_secs BETWEEN 1 AND 1200),
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'running', 'succeeded', 'failed')),
    result_json JSONB,
    error TEXT,
    claimed_by UUID REFERENCES agentflow_runtimes(id) ON DELETE SET NULL,
    lease_expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    started_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS ix_agentflow_worktree_actions_claim
    ON agentflow_worktree_actions(runtime_id, status, created_at);
CREATE INDEX IF NOT EXISTS ix_agentflow_worktree_actions_worktree
    ON agentflow_worktree_actions(worktree_id, created_at DESC);
