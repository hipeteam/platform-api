-- Anima Arena / Battle Pet World tables (mirrors app/models/battle_pet.py).
-- Idempotent. Naive-UTC TIMESTAMP columns match the Python SQLAlchemy `DateTime`.

CREATE TABLE IF NOT EXISTS battle_species_catalog (
    id VARCHAR(50) PRIMARY KEY,
    name VARCHAR(100) NOT NULL,
    title VARCHAR(100) NOT NULL,
    description TEXT NOT NULL,
    element VARCHAR(20) NOT NULL DEFAULT 'fire',
    role VARCHAR(20) NOT NULL DEFAULT 'attacker',
    is_starter BOOLEAN NOT NULL DEFAULT FALSE,
    base_hp INTEGER NOT NULL DEFAULT 500,
    base_atk INTEGER NOT NULL DEFAULT 85,
    base_def INTEGER NOT NULL DEFAULT 50,
    base_spd INTEGER NOT NULL DEFAULT 60,
    base_crit_rate DOUBLE PRECISION NOT NULL DEFAULT 0.05,
    skills JSONB NOT NULL DEFAULT '[]'::jsonb,
    evolution_line JSONB NOT NULL DEFAULT '[]'::jsonb,
    asset_bundle_id VARCHAR(100) NOT NULL
);

CREATE TABLE IF NOT EXISTS player_creatures (
    id VARCHAR(36) PRIMARY KEY,
    guest_id VARCHAR(64) NOT NULL,
    species_id VARCHAR(50) NOT NULL REFERENCES battle_species_catalog(id),
    nickname VARCHAR(100) NOT NULL,
    level INTEGER NOT NULL DEFAULT 1,
    xp INTEGER NOT NULL DEFAULT 0,
    evolution_tier INTEGER NOT NULL DEFAULT 1,
    is_in_team BOOLEAN NOT NULL DEFAULT TRUE,
    team_position INTEGER NOT NULL DEFAULT 0,
    current_hp INTEGER NOT NULL DEFAULT 500,
    max_hp INTEGER NOT NULL DEFAULT 500,
    attack INTEGER NOT NULL DEFAULT 85,
    defense INTEGER NOT NULL DEFAULT 50,
    speed INTEGER NOT NULL DEFAULT 60,
    bond INTEGER NOT NULL DEFAULT 10,
    created_at TIMESTAMP NOT NULL DEFAULT NOW(),
    last_trained_at TIMESTAMP NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_player_creatures_guest_id ON player_creatures (guest_id);
CREATE INDEX IF NOT EXISTS ix_player_creatures_species_id ON player_creatures (species_id);

CREATE TABLE IF NOT EXISTS battle_records (
    id VARCHAR(36) PRIMARY KEY,
    guest_id VARCHAR(64) NOT NULL,
    opponent_name VARCHAR(100) NOT NULL,
    battle_type VARCHAR(30) NOT NULL DEFAULT 'pve_wild',
    is_victory BOOLEAN NOT NULL DEFAULT TRUE,
    coins_reward INTEGER NOT NULL DEFAULT 0,
    xp_reward INTEGER NOT NULL DEFAULT 0,
    combat_log JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at TIMESTAMP NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_battle_records_guest_id ON battle_records (guest_id);

CREATE TABLE IF NOT EXISTS battle_pvp_ratings (
    guest_id VARCHAR(64) PRIMARY KEY,
    rating INTEGER NOT NULL DEFAULT 1000,
    wins INTEGER NOT NULL DEFAULT 0,
    losses INTEGER NOT NULL DEFAULT 0,
    streak INTEGER NOT NULL DEFAULT 0,
    updated_at TIMESTAMP NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS battle_pvp_matches (
    id VARCHAR(50) PRIMARY KEY,
    room_id VARCHAR(100) NOT NULL,
    player_a_guest_id VARCHAR(64) NOT NULL,
    player_b_guest_id VARCHAR(64) NOT NULL,
    winner_guest_id VARCHAR(64),
    status VARCHAR(20) NOT NULL DEFAULT 'FINISHED',
    turns_total INTEGER NOT NULL DEFAULT 0,
    rating_changes JSONB NOT NULL DEFAULT '[]'::jsonb,
    combat_log JSONB NOT NULL DEFAULT '[]'::jsonb,
    settled_at TIMESTAMP NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_battle_pvp_matches_room_id ON battle_pvp_matches (room_id);

CREATE TABLE IF NOT EXISTS social_player_profiles (
    guest_id VARCHAR(64) PRIMARY KEY,
    display_name VARCHAR(100) NOT NULL DEFAULT 'Creature Tamer',
    avatar_species_id VARCHAR(50) NOT NULL DEFAULT 'ember_wolf',
    coins INTEGER NOT NULL DEFAULT 200,
    arena_score INTEGER NOT NULL DEFAULT 1000,
    habitat_theme VARCHAR(50) NOT NULL DEFAULT 'volcanic_den',
    defense_power INTEGER NOT NULL DEFAULT 150,
    last_active_at TIMESTAMP NOT NULL DEFAULT NOW()
);