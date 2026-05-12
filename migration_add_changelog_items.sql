-- Migration: Add VersionChangelogItem table and migrate existing changelog data
-- Run this script on your PostgreSQL database

-- 1. Create new table
CREATE TABLE IF NOT EXISTS version_changelog_items (
    id SERIAL PRIMARY KEY,
    version_id INTEGER NOT NULL,
    type VARCHAR(50),
    text TEXT NOT NULL,
    level INTEGER DEFAULT 0,
    order_index INTEGER DEFAULT 0,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- 2. Create index on version_id for faster lookups
CREATE INDEX IF NOT EXISTS idx_version_changelog_items_version_id ON version_changelog_items(version_id);

-- 3. Create foreign key constraint
ALTER TABLE version_changelog_items ADD CONSTRAINT fk_version FOREIGN KEY (version_id) REFERENCES versions(id) ON DELETE CASCADE;

-- 4. Migrate existing changelog data (using PostgreSQL function to unnest JSON array)
--    This inserts each item from the JSON array as a separate row
INSERT INTO version_changelog_items (version_id, type, text, level, order_index)
SELECT 
    v.id,
    item->>'type',
    item->>'text',
    COALESCE((item->>'level')::INTEGER, 0),
    idx - 1
FROM versions v,
     jsonb_array_elements_text(COALESCE(v.changelog, '[]'::jsonb)) as item_text,
     jsonb_array_indices(v.changelog) as idx,
     jsonb_array_elements(v.changelog) as item
WHERE v.changelog IS NOT NULL AND jsonb_array_length(v.changelog) > 0
ON CONFLICT DO NOTHING;