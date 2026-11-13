"""initial schema baseline — placeholder for corrupted production alembic version

Revision ID: 20261029090000
Revises: 
Create Date: 2026-10-29

This migration exists solely to satisfy the alembic version chain for production
databases that somehow have version_num = '20261029090000' in alembic_version
table but no corresponding migration file. It performs no operations.
"""

from alembic import op

revision = "20261029090000"
down_revision = None
branch_labels = None
depends_on = None


def upgrade() -> None:
    # No-op: the actual initial schema is created by 202611100001
    # This migration only exists to bridge the version chain.
    pass


def downgrade() -> None:
    # No-op
    pass