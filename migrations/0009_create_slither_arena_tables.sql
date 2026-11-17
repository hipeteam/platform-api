-- Slither Arena tables (mirrors app/models/slither_arena.py + slither tickets).
-- Idempotent: safe to re-run.
-- Python uses timezone-aware datetimes here, so TIMESTAMPTZ is used.

CREATE TABLE IF NOT EXISTS slither_score_records (
    id VARCHAR(50) PRIMARY KEY,
    player_name VARCHAR(60) NOT NULL,
    score INTEGER NOT NULL,
    kills INTEGER NOT NULL DEFAULT 0,
    max_length INTEGER NOT NULL DEFAULT 16,
    skin_id VARCHAR(50) NOT NULL DEFAULT 'gold',
    match_duration_seconds INTEGER NOT NULL DEFAULT 0,
    was_top1 BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_slither_score_records_player_name ON slither_score_records (player_name);
CREATE INDEX IF NOT EXISTS ix_slither_score_records_score ON slither_score_records (score);
CREATE INDEX IF NOT EXISTS ix_slither_score_records_created_at ON slither_score_records (created_at);

CREATE TABLE IF NOT EXISTS slither_player_careers (
    player_name VARCHAR(60) PRIMARY KEY,
    highest_score INTEGER NOT NULL DEFAULT 0,
    highest_kills INTEGER NOT NULL DEFAULT 0,
    max_length INTEGER NOT NULL DEFAULT 16,
    total_matches INTEGER NOT NULL DEFAULT 0,
    total_kills INTEGER NOT NULL DEFAULT 0,
    total_score BIGINT NOT NULL DEFAULT 0,
    used_skins JSONB NOT NULL DEFAULT '[]'::jsonb,
    achievements JSONB NOT NULL DEFAULT '{}'::jsonb,
    last_played_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_slither_player_careers_highest_score ON slither_player_careers (highest_score);

CREATE TABLE IF NOT EXISTS slither_tickets (
    id VARCHAR(36) PRIMARY KEY,
    ticket VARCHAR(64) NOT NULL UNIQUE,
    player_id VARCHAR(36) NOT NULL,
    room_id VARCHAR(64) NOT NULL,
    skin_id VARCHAR(64),
    expires_at TIMESTAMPTZ NOT NULL,
    used BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_slither_tickets_ticket ON slither_tickets (ticket);
CREATE INDEX IF NOT EXISTS ix_slither_tickets_player_id ON slither_tickets (player_id);
CREATE INDEX IF NOT EXISTS ix_slither_tickets_expires_at ON slither_tickets (expires_at);