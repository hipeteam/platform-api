"""restore current feature schemas after the B2R-only reset"""

from alembic import op
from sqlalchemy import inspect

from app.database.session import Base
from app.models import ai_hub, anima_account, battle_pet, capital_flow_persistence, love_pet, slither_arena, version  # noqa: F401

revision = "20261109130000"
down_revision = "20261109120000"
branch_labels = None
depends_on = None

B2R_TABLES = {"versions", "version_changelog_items"}
LATER_MIGRATION_TABLES = {"system_users"}


def upgrade() -> None:
    bind = op.get_bind()
    existing = set(inspect(bind).get_table_names())
    if not B2R_TABLES.issubset(existing):
        raise RuntimeError("B2R version tables are missing; refusing to initialize feature schemas")
    for table in Base.metadata.sorted_tables:
        if table.name not in B2R_TABLES | LATER_MIGRATION_TABLES and table.name != "alembic_version":
            table.create(bind=bind, checkfirst=True)


def downgrade() -> None:
    bind = op.get_bind()
    for table in reversed(Base.metadata.sorted_tables):
        if table.name not in B2R_TABLES | LATER_MIGRATION_TABLES and table.name != "alembic_version":
            table.drop(bind=bind, checkfirst=True)
