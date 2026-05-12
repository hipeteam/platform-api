import os
import sys
from sqlalchemy import create_engine, text
from app.config.settings import settings

def run_migration():
    print(f"Connecting to database: {settings.database_url[:50]}...")
    engine = create_engine(settings.database_url)
    
    with engine.begin() as conn:
        print("Creating version_changelog_items table...")
        conn.execute(text("""
            CREATE TABLE IF NOT EXISTS version_changelog_items (
                id SERIAL PRIMARY KEY,
                version_id INTEGER NOT NULL REFERENCES versions(id) ON DELETE CASCADE,
                type VARCHAR(50),
                text TEXT NOT NULL,
                level INTEGER DEFAULT 0,
                order_index INTEGER DEFAULT 0,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            );
        """))
        
        print("Checking if data migration is needed...")
        result = conn.execute(text("SELECT count(*) FROM version_changelog_items")).scalar()
        if result == 0:
            print("Migrating data from versions.changelog...")
            conn.execute(text("""
                INSERT INTO version_changelog_items (version_id, type, text, level, order_index)
                SELECT 
                    v.id,
                    elem->>'type',
                    elem->>'text',
                    COALESCE((elem->>'level')::INTEGER, 0),
                    idx - 1
                FROM versions v
                CROSS JOIN jsonb_array_elements(v.changelog) WITH ORDINALITY AS arr(elem, idx)
                WHERE v.changelog IS NOT NULL;
            """))
            print("Data migration completed.")
        else:
            print("Table already contains data, skipping data migration.")
            
    print("Migration finished successfully.")

if __name__ == "__main__":
    run_migration()
