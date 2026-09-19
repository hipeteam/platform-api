"""link artifacts and revisions to ingestion runs and retain safe errors"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy import inspect
revision = "20260919100000"
down_revision = "20260919090000"
branch_labels = None
depends_on = None

def upgrade():
    bind = op.get_bind(); inspector = inspect(bind); tables = inspector.get_table_names()
    if "ingestion_run_id" not in [c["name"] for c in inspector.get_columns("raw_artifacts")]:
        if bind.dialect.name == "sqlite":
            with op.batch_alter_table("raw_artifacts") as batch:
                batch.add_column(sa.Column("ingestion_run_id", sa.Integer(), sa.ForeignKey("ingestion_runs.id", name="fk_raw_artifact_ingestion_run", ondelete="RESTRICT"), nullable=True))
        else:
            op.add_column("raw_artifacts", sa.Column("ingestion_run_id", sa.Integer(), nullable=True))
            op.create_foreign_key("fk_raw_artifact_ingestion_run", "raw_artifacts", "ingestion_runs", ["ingestion_run_id"], ["id"], ondelete="RESTRICT")
        op.create_index("ix_raw_artifacts_ingestion_run_id", "raw_artifacts", ["ingestion_run_id"])
    if "raw_artifact_id" not in [c["name"] for c in inspector.get_columns("observation_versions")]:
        if bind.dialect.name == "sqlite":
            with op.batch_alter_table("observation_versions") as batch:
                batch.add_column(sa.Column("raw_artifact_id", sa.Integer(), sa.ForeignKey("raw_artifacts.id", name="fk_observation_version_raw_artifact", ondelete="RESTRICT"), nullable=True))
        else:
            op.add_column("observation_versions", sa.Column("raw_artifact_id", sa.Integer(), nullable=True))
            op.create_foreign_key("fk_observation_version_raw_artifact", "observation_versions", "raw_artifacts", ["raw_artifact_id"], ["id"], ondelete="RESTRICT")
        op.create_index("ix_observation_versions_raw_artifact_id", "observation_versions", ["raw_artifact_id"])
    if "ingestion_errors" not in tables:
        op.create_table("ingestion_errors", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("ingestion_run_id", sa.Integer(), sa.ForeignKey("ingestion_runs.id", ondelete="CASCADE"), nullable=False), sa.Column("category", sa.String(80), nullable=False), sa.Column("message", sa.Text(), nullable=False), sa.Column("source_reference", sa.String(1000)), sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now(), nullable=False))
        op.create_index("ix_ingestion_errors_ingestion_run_id", "ingestion_errors", ["ingestion_run_id"])

def downgrade():
    bind = op.get_bind(); tables = inspect(bind).get_table_names()
    if "ingestion_errors" in tables: op.drop_table("ingestion_errors")
    if "observation_versions" in tables:
        op.drop_index("ix_observation_versions_raw_artifact_id", table_name="observation_versions")
        with op.batch_alter_table("observation_versions") as batch:
            if bind.dialect.name != "sqlite": batch.drop_constraint("fk_observation_version_raw_artifact", type_="foreignkey")
            batch.drop_column("raw_artifact_id")
    if "raw_artifacts" in tables:
        op.drop_index("ix_raw_artifacts_ingestion_run_id", table_name="raw_artifacts")
        with op.batch_alter_table("raw_artifacts") as batch:
            if bind.dialect.name != "sqlite": batch.drop_constraint("fk_raw_artifact_ingestion_run", type_="foreignkey")
            batch.drop_column("ingestion_run_id")
