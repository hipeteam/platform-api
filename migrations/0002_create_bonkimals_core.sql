-- Bonkimals / Bonkimals core tables (mirrors Alembic 202611140001_add_bonkimals_core).
-- Idempotent: safe to run against a database already migrated by Alembic.
CREATE TABLE IF NOT EXISTS bonkimals_ticket_nonces (
    nonce VARCHAR(128) PRIMARY KEY,
    room_id VARCHAR(64) NOT NULL,
    subject_id VARCHAR(36) NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS ix_bonkimals_ticket_nonces_expires_at
    ON bonkimals_ticket_nonces (expires_at);
CREATE INDEX IF NOT EXISTS ix_bonkimals_ticket_nonces_room_id
    ON bonkimals_ticket_nonces (room_id);
CREATE INDEX IF NOT EXISTS ix_bonkimals_ticket_nonces_subject_id
    ON bonkimals_ticket_nonces (subject_id);

CREATE TABLE IF NOT EXISTS bonkimals_matches (
    id VARCHAR(36) PRIMARY KEY,
    room_code VARCHAR(16) NOT NULL,
    game_type VARCHAR(32) NOT NULL,
    host_subject_id VARCHAR(36) NOT NULL,
    status VARCHAR(24) NOT NULL,
    player_count INTEGER NOT NULL,
    started_at TIMESTAMPTZ NOT NULL,
    ended_at TIMESTAMPTZ NOT NULL,
    duration_ms INTEGER NOT NULL,
    config_version VARCHAR(32) NOT NULL,
    seed VARCHAR(64),
    result_summary JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT ck_bonkimals_matches_player_count
        CHECK (player_count >= 2 AND player_count <= 10),
    CONSTRAINT ck_bonkimals_matches_time_order
        CHECK (ended_at >= started_at),
    CONSTRAINT ck_bonkimals_matches_duration
        CHECK (duration_ms >= 0)
);

CREATE INDEX IF NOT EXISTS ix_bonkimals_matches_ended_at
    ON bonkimals_matches (ended_at);
CREATE INDEX IF NOT EXISTS ix_bonkimals_matches_host_subject_id
    ON bonkimals_matches (host_subject_id);
CREATE INDEX IF NOT EXISTS ix_bonkimals_matches_game_type
    ON bonkimals_matches (game_type);

CREATE TABLE IF NOT EXISTS bonkimals_match_players (
    id VARCHAR(36) PRIMARY KEY,
    match_id VARCHAR(36) NOT NULL
        REFERENCES bonkimals_matches (id) ON DELETE CASCADE,
    subject_id VARCHAR(36) NOT NULL,
    display_name_snapshot VARCHAR(80) NOT NULL,
    is_guest BOOLEAN NOT NULL DEFAULT FALSE,
    score INTEGER NOT NULL DEFAULT 0,
    placement INTEGER NOT NULL,
    outcome VARCHAR(24) NOT NULL,
    safe_rounds INTEGER NOT NULL DEFAULT 0,
    stats JSONB,
    connected_end_state VARCHAR(24) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT uq_bonkimals_match_players_match_subject
        UNIQUE (match_id, subject_id),
    CONSTRAINT ck_bonkimals_match_players_score
        CHECK (score >= 0),
    CONSTRAINT ck_bonkimals_match_players_placement
        CHECK (placement >= 1),
    CONSTRAINT ck_bonkimals_match_players_safe_rounds
        CHECK (safe_rounds >= 0)
);

CREATE INDEX IF NOT EXISTS ix_bonkimals_match_players_match_id
    ON bonkimals_match_players (match_id);
CREATE INDEX IF NOT EXISTS ix_bonkimals_match_players_subject_id
    ON bonkimals_match_players (subject_id);