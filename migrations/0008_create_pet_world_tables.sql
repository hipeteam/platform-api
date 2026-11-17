-- Virtual Pet World tables (mirrors app/models/love_pet.py).
-- Idempotent: safe to re-run.
-- Note: user_pets.user_id is intentionally NOT a FK to users.id — the pet world
-- uses guest/caretaker ids (e.g. "default_caretaker", "guest_xxx") that do not
-- exist in the users table.

CREATE TABLE IF NOT EXISTS pet_species_catalog (
    id VARCHAR(50) PRIMARY KEY,
    display_name VARCHAR(100) NOT NULL,
    description TEXT NOT NULL,
    base_stats JSONB NOT NULL DEFAULT '{}'::jsonb,
    growth_requirements JSONB NOT NULL DEFAULT '{}'::jsonb,
    asset_bundle_id VARCHAR(100) NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE IF NOT EXISTS user_pets (
    id VARCHAR(36) PRIMARY KEY,
    user_id VARCHAR(36) NOT NULL,
    species_id VARCHAR(50) NOT NULL REFERENCES pet_species_catalog(id),
    name VARCHAR(100) NOT NULL DEFAULT 'Buddy',
    stage VARCHAR(16) NOT NULL DEFAULT 'baby',
    level INTEGER NOT NULL DEFAULT 1,
    xp INTEGER NOT NULL DEFAULT 0,
    hunger DOUBLE PRECISION NOT NULL DEFAULT 80.0,
    happiness DOUBLE PRECISION NOT NULL DEFAULT 80.0,
    energy DOUBLE PRECISION NOT NULL DEFAULT 90.0,
    cleanliness DOUBLE PRECISION NOT NULL DEFAULT 85.0,
    health DOUBLE PRECISION NOT NULL DEFAULT 95.0,
    affection DOUBLE PRECISION NOT NULL DEFAULT 20.0,
    mood VARCHAR(16) NOT NULL DEFAULT 'happy',
    is_sleeping BOOLEAN NOT NULL DEFAULT FALSE,
    sleep_started_at TIMESTAMP,
    version INTEGER NOT NULL DEFAULT 1,
    last_evaluated_at TIMESTAMP NOT NULL DEFAULT NOW(),
    adopted_at TIMESTAMP NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_user_pets_user_id ON user_pets (user_id);
CREATE INDEX IF NOT EXISTS ix_user_pets_species_id ON user_pets (species_id);
CREATE INDEX IF NOT EXISTS ix_user_pets_last_evaluated_at ON user_pets (last_evaluated_at);

CREATE TABLE IF NOT EXISTS user_pet_action_logs (
    id SERIAL PRIMARY KEY,
    pet_id VARCHAR(36) NOT NULL REFERENCES user_pets(id) ON DELETE CASCADE,
    action_type VARCHAR(20) NOT NULL,
    stat_deltas JSONB NOT NULL DEFAULT '{}'::jsonb,
    item_consumed_id VARCHAR(50),
    created_at TIMESTAMP NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_user_pet_action_logs_pet_id ON user_pet_action_logs (pet_id);
CREATE INDEX IF NOT EXISTS ix_user_pet_action_logs_created_at ON user_pet_action_logs (created_at);

CREATE TABLE IF NOT EXISTS user_pet_inventories (
    id VARCHAR(36) PRIMARY KEY,
    user_id VARCHAR(100) NOT NULL,
    item_id VARCHAR(50) NOT NULL,
    category VARCHAR(50) NOT NULL DEFAULT 'food',
    quantity INTEGER NOT NULL DEFAULT 0,
    updated_at TIMESTAMP NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS ix_user_pet_inventories_user_id ON user_pet_inventories (user_id);