"""add Capital Flow Radar provenance and research persistence tables"""
from alembic import op
from sqlalchemy import inspect

from app.database.base import Base
from app.models import capital_flow_persistence  # noqa: F401

revision = "20260919090000"
down_revision = "20260704090000"
branch_labels = None
depends_on = None

TABLES = [
    "ingestion_errors",
    "research_citations", "research_claims", "research_runs", "claim_evidence", "claims",
    "evidence_documents", "relationships", "entities", "release_calendars", "ingestion_runs",
    "observation_versions", "observations", "raw_artifacts", "series", "datasets", "data_sources",
]


def upgrade() -> None:
    bind = op.get_bind()
    existing = set(inspect(bind).get_table_names())
    Base.metadata.create_all(bind=bind, tables=[Base.metadata.tables[name] for name in TABLES if name not in existing])


def downgrade() -> None:
    bind = op.get_bind()
    existing = set(inspect(bind).get_table_names())
    for name in TABLES:
        if name in existing:
            Base.metadata.tables[name].drop(bind=bind, checkfirst=True)
