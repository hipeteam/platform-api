-- Versions & changelog tables (mirrors app/models/version.py).
-- Idempotent: safe to re-run.
CREATE TABLE IF NOT EXISTS versions (
    id SERIAL PRIMARY KEY,
    product_slug VARCHAR(100) NOT NULL DEFAULT 'backlog2redmine',
    name VARCHAR(100) NOT NULL,
    description TEXT,
    version_number VARCHAR(50) NOT NULL,
    is_latest BOOLEAN NOT NULL DEFAULT FALSE,
    release_date TIMESTAMPTZ,
    download_url VARCHAR(500),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS ix_versions_product_slug ON versions (product_slug);
CREATE INDEX IF NOT EXISTS ix_versions_name ON versions (name);
CREATE INDEX IF NOT EXISTS ix_versions_version_number ON versions (version_number);
CREATE INDEX IF NOT EXISTS ix_versions_is_latest ON versions (is_latest);

-- Single "latest" row per product (partial unique index).
CREATE UNIQUE INDEX IF NOT EXISTS uq_versions_product_single_latest
    ON versions (product_slug) WHERE is_latest = TRUE;
CREATE UNIQUE INDEX IF NOT EXISTS uq_versions_product_version_number
    ON versions (product_slug, version_number);

CREATE TABLE IF NOT EXISTS version_changelog_items (
    id SERIAL PRIMARY KEY,
    version_id INTEGER NOT NULL REFERENCES versions(id) ON DELETE CASCADE,
    "type" VARCHAR(50),
    text TEXT NOT NULL,
    level INTEGER NOT NULL DEFAULT 0,
    order_index INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS ix_version_changelog_items_version_id
    ON version_changelog_items (version_id);