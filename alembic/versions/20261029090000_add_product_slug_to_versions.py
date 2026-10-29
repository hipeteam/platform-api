"""add product_slug to versions and scope uniqueness per product

Revision ID: 20261029090000
Revises: 20260921140000
"""

from alembic import op
import sqlalchemy as sa
from sqlalchemy import inspect

revision = "20261029090000"
down_revision = "20260921140000"
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    inspector = inspect(bind)

    if not inspector.has_table("versions"):
        return

    columns = [col["name"] for col in inspector.get_columns("versions")]
    existing_indexes = {index["name"] for index in inspector.get_indexes("versions")}

    # 1. Add product_slug if missing
    if "product_slug" not in columns:
        if bind.dialect.name == "sqlite":
            with op.batch_alter_table("versions") as batch_op:
                batch_op.add_column(
                    sa.Column("product_slug", sa.String(length=100), nullable=False, server_default="backlog2redmine")
                )
        else:
            op.add_column(
                "versions",
                sa.Column("product_slug", sa.String(length=100), nullable=False, server_default="backlog2redmine"),
            )

    # 2. Re-inspect after column add
    inspector = inspect(bind)
    existing_indexes = {index["name"] for index in inspector.get_indexes("versions")}

    if "ix_versions_product_slug" not in existing_indexes:
        op.create_index("ix_versions_product_slug", "versions", ["product_slug"])

    # 3. Drop old single latest index
    if "uq_versions_single_latest" in existing_indexes:
        op.drop_index("uq_versions_single_latest", table_name="versions")

    # 4. Create new scoped single latest index per product
    if "uq_versions_product_single_latest" not in existing_indexes:
        op.create_index(
            "uq_versions_product_single_latest",
            "versions",
            ["product_slug", "is_latest"],
            unique=True,
            postgresql_where=sa.text("is_latest = true"),
            sqlite_where=sa.text("is_latest = 1"),
        )

    # 5. Drop old version_number uniqueness and create (product_slug, version_number) unique index
    if bind.dialect.name == "sqlite":
        with op.batch_alter_table("versions") as batch_op:
            batch_op.create_index("uq_versions_product_version_number", ["product_slug", "version_number"], unique=True)
    else:
        # Check and drop unique constraint if exists on version_number
        unique_constraints = [c["name"] for c in inspector.get_unique_constraints("versions")]
        for uq in unique_constraints:
            if "version_number" in uq:
                try:
                    op.drop_constraint(uq, "versions", type_="unique")
                except Exception:
                    pass
        if "uq_versions_product_version_number" not in existing_indexes:
            op.create_index(
                "uq_versions_product_version_number",
                "versions",
                ["product_slug", "version_number"],
                unique=True,
            )


def downgrade() -> None:
    bind = op.get_bind()
    inspector = inspect(bind)

    if not inspector.has_table("versions"):
        return

    existing_indexes = {index["name"] for index in inspector.get_indexes("versions")}

    if "uq_versions_product_version_number" in existing_indexes:
        op.drop_index("uq_versions_product_version_number", table_name="versions")

    if "uq_versions_product_single_latest" in existing_indexes:
        op.drop_index("uq_versions_product_single_latest", table_name="versions")

    if "ix_versions_product_slug" in existing_indexes:
        op.drop_index("ix_versions_product_slug", table_name="versions")

    if "uq_versions_single_latest" not in existing_indexes:
        op.create_index(
            "uq_versions_single_latest",
            "versions",
            ["is_latest"],
            unique=True,
            postgresql_where=sa.text("is_latest = true"),
            sqlite_where=sa.text("is_latest = 1"),
        )

    columns = [col["name"] for col in inspector.get_columns("versions")]
    if "product_slug" in columns:
        with op.batch_alter_table("versions") as batch_op:
            batch_op.drop_column("product_slug")
