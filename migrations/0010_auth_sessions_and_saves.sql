-- Auth sessions, cloud saves, password reset OTPs, and rate-limit tables.
-- Matches the live Supabase schema 1:1 and uses IF NOT EXISTS so applying
-- against an already-migrated database is an idempotent no-op.

CREATE TABLE IF NOT EXISTS ai_hub_admin_sessions (
    id SERIAL PRIMARY KEY,
    token_hash VARCHAR NOT NULL,
    subject VARCHAR NOT NULL,
    display_name VARCHAR,
    email VARCHAR,
    roles TEXT NOT NULL DEFAULT '',
    scopes TEXT NOT NULL DEFAULT '',
    issued_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE INDEX IF NOT EXISTS ix_ai_hub_admin_sessions_token_hash
    ON ai_hub_admin_sessions (token_hash);
CREATE INDEX IF NOT EXISTS ix_ai_hub_admin_sessions_expires_at
    ON ai_hub_admin_sessions (expires_at);

CREATE TABLE IF NOT EXISTS anima_cloud_saves (
    user_id VARCHAR PRIMARY KEY,
    revision INTEGER NOT NULL DEFAULT 1,
    snapshot JSON NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS password_reset_tokens (
    id SERIAL PRIMARY KEY,
    email VARCHAR NOT NULL,
    otp VARCHAR NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    used BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_password_reset_tokens_email
    ON password_reset_tokens (email);
CREATE INDEX IF NOT EXISTS ix_password_reset_tokens_expires_at
    ON password_reset_tokens (expires_at);

CREATE TABLE IF NOT EXISTS failed_login_counters (
    id SERIAL PRIMARY KEY,
    scope VARCHAR NOT NULL DEFAULT 'failed_login',
    counter_key VARCHAR NOT NULL,
    window_start DOUBLE PRECISION NOT NULL,
    failures INTEGER NOT NULL DEFAULT 0,
    expires_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_failed_login_counters_scope_key
    ON failed_login_counters (scope, counter_key);
CREATE INDEX IF NOT EXISTS ix_failed_login_counters_expires_at
    ON failed_login_counters (expires_at);

CREATE TABLE IF NOT EXISTS rate_limit_events (
    id SERIAL PRIMARY KEY,
    scope VARCHAR NOT NULL DEFAULT 'http_rate_limit',
    counter_key VARCHAR NOT NULL,
    event_ts DOUBLE PRECISION NOT NULL,
    member VARCHAR NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS ix_rate_limit_events_scope_key_ts
    ON rate_limit_events (scope, counter_key, event_ts);
CREATE INDEX IF NOT EXISTS ix_rate_limit_events_expires_at
    ON rate_limit_events (expires_at);
