"""initial production schema with all required tables

Revision ID: 202611100001
Revises: None
Create Date: 2026-11-08
"""

from alembic import op
from app.database.session import Base
import app.models  # noqa: F401

revision = "202611100001"
down_revision = None
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    for table in Base.metadata.sorted_tables:
        if table.name != "alembic_version":
            table.create(bind=bind, checkfirst=True)


def downgrade() -> None:
    bind = op.get_bind()
    for table in reversed(Base.metadata.sorted_tables):
        if table.name != "alembic_version":
            table.drop(bind=bind, checkfirst=True)
