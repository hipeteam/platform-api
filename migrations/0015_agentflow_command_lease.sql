-- Add claim lease and idempotency metadata without changing existing commands.
ALTER TABLE agentflow_runtime_commands
    ADD COLUMN IF NOT EXISTS seq BIGSERIAL,
    ADD COLUMN IF NOT EXISTS attempts INT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS max_attempts INT NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS lease_expires_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS claimed_by UUID,
    ADD COLUMN IF NOT EXISTS idempotency_key TEXT;

UPDATE agentflow_runtime_commands
SET idempotency_key = gen_random_uuid()::text
WHERE idempotency_key IS NULL;

ALTER TABLE agentflow_runtime_commands
    ALTER COLUMN idempotency_key SET DEFAULT gen_random_uuid()::text,
    ALTER COLUMN idempotency_key SET NOT NULL;

CREATE UNIQUE INDEX IF NOT EXISTS uq_agentflow_runtime_command_step_idempotency
    ON agentflow_runtime_commands (step_id, idempotency_key);

CREATE INDEX IF NOT EXISTS ix_agentflow_runtime_command_runtime_status_seq
    ON agentflow_runtime_commands (runtime_id, status, seq);
