-- Love Lab Studio tables (mirrors app/models/love_pet.py LoveExperience / LoveExperienceAsset).
-- Idempotent. Timestamps are naive UTC (TIMESTAMP WITHOUT TIME ZONE) to match the
-- Python SQLAlchemy `DateTime` columns.

CREATE TABLE IF NOT EXISTS love_experiences (
    id VARCHAR(36) PRIMARY KEY,
    owner_id VARCHAR(36),
    type VARCHAR(30) NOT NULL DEFAULT 'confession',
    title VARCHAR(255) NOT NULL DEFAULT 'Our Little Secret',
    slug VARCHAR(64) NOT NULL,
    recipient_name VARCHAR(100) NOT NULL DEFAULT 'My Love',
    status VARCHAR(30) NOT NULL DEFAULT 'draft',
    theme_config JSONB NOT NULL DEFAULT '{}'::jsonb,
    content_config JSONB NOT NULL DEFAULT '{}'::jsonb,
    recipient_passcode_hash VARCHAR(255),
    view_count INTEGER NOT NULL DEFAULT 0,
    accepted_at TIMESTAMP,
    created_at TIMESTAMP NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMP NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_love_experiences_slug UNIQUE (slug)
);
CREATE INDEX IF NOT EXISTS ix_love_experiences_slug ON love_experiences (slug);

CREATE TABLE IF NOT EXISTS love_experience_assets (
    id VARCHAR(36) PRIMARY KEY,
    experience_id VARCHAR(36) NOT NULL REFERENCES love_experiences(id) ON DELETE CASCADE,
    file_path VARCHAR(500) NOT NULL,
    media_type VARCHAR(50) NOT NULL DEFAULT 'image',
    file_size_bytes INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMP NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS ix_love_experience_assets_experience_id ON love_experience_assets (experience_id);