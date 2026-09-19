"""persist deterministic calculation results"""
from alembic import op
import sqlalchemy as sa
from sqlalchemy import inspect
revision = "20260919110000"; down_revision = "20260919100000"; branch_labels = None; depends_on = None
def upgrade():
    bind = op.get_bind()
    if not inspect(bind).has_table("calculation_results"):
        op.create_table("calculation_results", sa.Column("id", sa.Integer(), primary_key=True), sa.Column("method_code", sa.String(100), nullable=False), sa.Column("method_version", sa.String(30), nullable=False), sa.Column("output_concept", sa.String(120), nullable=False), sa.Column("output_unit", sa.String(80), nullable=False), sa.Column("output_value", sa.Numeric(30,10), nullable=False), sa.Column("period_start", sa.DateTime(timezone=True), nullable=False), sa.Column("period_end", sa.DateTime(timezone=True), nullable=False), sa.Column("input_observation_version_ids", sa.JSON(), nullable=False), sa.Column("input_artifact_ids", sa.JSON(), nullable=False), sa.Column("calculated_at", sa.DateTime(timezone=True), nullable=False), sa.Column("calculation_run_id", sa.String(80), nullable=False), sa.Column("status", sa.String(30), nullable=False), sa.Column("warning", sa.Text()), sa.Column("fingerprint", sa.String(64), nullable=False, unique=True), sa.Column("supersedes_id", sa.Integer(), sa.ForeignKey("calculation_results.id", ondelete="RESTRICT")))
    indexes = {index["name"] for index in inspect(bind).get_indexes("calculation_results")}
    if "ix_calculation_results_method_code" not in indexes: op.create_index("ix_calculation_results_method_code", "calculation_results", ["method_code"])
    if "ix_calculation_results_fingerprint" not in indexes: op.create_index("ix_calculation_results_fingerprint", "calculation_results", ["fingerprint"], unique=True)
def downgrade():
    bind = op.get_bind()
    if inspect(bind).has_table("calculation_results"):
        indexes = {index["name"] for index in inspect(bind).get_indexes("calculation_results")}
        if "ix_calculation_results_fingerprint" in indexes: op.drop_index("ix_calculation_results_fingerprint", table_name="calculation_results")
        if "ix_calculation_results_method_code" in indexes: op.drop_index("ix_calculation_results_method_code", table_name="calculation_results")
        op.drop_table("calculation_results")
