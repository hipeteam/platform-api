"""
Migration script to update versions table for GitHub releases.
Removes google_drive_file_id and is_active columns.
Adds github_release_tag column.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))

from sqlalchemy import text
from app.database.session import engine

def migrate():
    print("[INFO] Starting database migration for GitHub releases...")
    
    with engine.connect() as conn:
        try:
            # Drop google_drive_file_id if exists
            print("[INFO] Checking if google_drive_file_id column exists...")
            result = conn.execute(text("""
                SELECT column_name 
                FROM information_schema.columns 
                WHERE table_name = 'versions' 
                AND column_name = 'google_drive_file_id'
            """))
            has_google_drive = result.fetchone() is not None
            
            if has_google_drive:
                print("[INFO] Dropping google_drive_file_id column...")
                conn.execute(text("ALTER TABLE versions DROP COLUMN google_drive_file_id"))
                print("[OK] Dropped google_drive_file_id column")
            else:
                print("[INFO] google_drive_file_id column does not exist, skipping...")
            
            # Drop is_active if exists (since we decided it's not needed)
            print("[INFO] Checking if is_active column exists...")
            result = conn.execute(text("""
                SELECT column_name 
                FROM information_schema.columns 
                WHERE table_name = 'versions' 
                AND column_name = 'is_active'
            """))
            has_is_active = result.fetchone() is not None
            
            if has_is_active:
                print("[INFO] Dropping is_active column...")
                conn.execute(text("ALTER TABLE versions DROP COLUMN is_active"))
                print("[OK] Dropped is_active column")
            else:
                print("[INFO] is_active column does not exist, skipping...")
            
            # Add github_release_tag if not exists
            print("[INFO] Checking if github_release_tag column exists...")
            result = conn.execute(text("""
                SELECT column_name 
                FROM information_schema.columns 
                WHERE table_name = 'versions' 
                AND column_name = 'github_release_tag'
            """))
            has_github_tag = result.fetchone() is not None
            
            if not has_github_tag:
                print("[INFO] Adding github_release_tag column...")
                conn.execute(text("""
                    ALTER TABLE versions 
                    ADD COLUMN github_release_tag VARCHAR(100) NULL
                """))
                print("[OK] Added github_release_tag column")
            else:
                print("[INFO] github_release_tag column already exists, skipping...")
            
            conn.commit()
            print("[OK] Migration completed successfully!")
        except Exception as e:
            conn.rollback()
            print(f"[ERROR] Migration failed: {e}")
            raise

if __name__ == "__main__":
    migrate()
