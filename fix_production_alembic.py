#!/usr/bin/env python
"""
Production alembic version fix script.

Run this in the production environment (Render shell, Docker, etc.) to fix
the invalid alembic version that prevents migrations from running.

Usage:
    python fix_production_alembic.py
"""
import os
import sys

# Get DATABASE_URL from environment or settings
database_url = os.environ.get("DATABASE_URL")
if not database_url:
    # Fallback to settings (for local testing)
    from app.config.settings import settings
    database_url = settings.database_url

if not database_url:
    print("ERROR: DATABASE_URL not found in environment or settings")
    sys.exit(1)

if database_url.startswith("postgres://"):
    database_url = database_url.replace("postgres://", "postgresql://", 1)
if database_url.startswith("postgresql://") and not database_url.startswith("postgresql+"):
    database_url = database_url.replace("postgresql://", "postgresql+psycopg://", 1)

from sqlalchemy import create_engine, text

engine = create_engine(database_url, pool_pre_ping=True)

EXPECTED_HEAD = "202611120001"
INVALID_VERSION = "20261029090000"

print(f"Connecting to database...")
print(f"Expected alembic head: {EXPECTED_HEAD}")

try:
    with engine.connect() as conn:
        # Check current alembic version
        result = conn.execute(text("SELECT version_num FROM alembic_version LIMIT 1"))
        current_version = result.scalar_one_or_none()
        print(f"Current alembic version: {current_version}")

        if current_version == INVALID_VERSION:
            print(f"Found invalid version {INVALID_VERSION}, updating to {EXPECTED_HEAD}...")
            conn.execute(text(f"UPDATE alembic_version SET version_num = '{EXPECTED_HEAD}'"))
            conn.commit()
            print("Alembic version updated successfully")
        elif current_version == EXPECTED_HEAD:
            print("Alembic version is already correct")
        else:
            print(f"WARNING: Unexpected alembic version: {current_version}")
            print("Consider manual intervention")

        # Check if password_reset_tokens table exists
        if database_url.startswith("sqlite"):
            result = conn.execute(text("SELECT name FROM sqlite_master WHERE type='table' AND name='password_reset_tokens'"))
        else:
            result = conn.execute(text("""
                SELECT EXISTS (
                    SELECT 1 FROM information_schema.tables
                    WHERE table_name = 'password_reset_tokens'
                )
            """))
        has_table = result.scalar() is not None
        print(f"password_reset_tokens table exists: {has_table}")

except Exception as e:
    print(f"ERROR: {e}")
    sys.exit(1)

print("\nFix complete. Now run: python -m alembic upgrade head")