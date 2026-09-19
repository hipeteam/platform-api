"""normalize changelog items and enforce a single latest version

Revision ID: 20260704090000
Revises: 20260428153500_seed_versions
"""
import json

import sqlalchemy as sa
from alembic import op
from sqlalchemy import inspect

revision = "20260704090000"
down_revision = "20260428153000_create_versions_table"
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    created_changelog_table = not inspect(bind).has_table("version_changelog_items")

    if created_changelog_table:
        op.create_table(
            "version_changelog_items",
            sa.Column("id", sa.Integer(), primary_key=True),
            sa.Column("version_id", sa.Integer(), nullable=False),
            sa.Column("type", sa.String(length=50), nullable=True),
            sa.Column("text", sa.Text(), nullable=False),
            sa.Column("level", sa.Integer(), nullable=False, server_default="0"),
            sa.Column("order_index", sa.Integer(), nullable=False, server_default="0"),
            sa.ForeignKeyConstraint(["version_id"], ["versions.id"], ondelete="CASCADE"),
        )
        op.create_index(
            "ix_version_changelog_items_version_id",
            "version_changelog_items",
            ["version_id"],
        )

        items_table = sa.table(
            "version_changelog_items",
            sa.column("version_id", sa.Integer()),
            sa.column("type", sa.String()),
            sa.column("text", sa.Text()),
            sa.column("level", sa.Integer()),
            sa.column("order_index", sa.Integer()),
        )
        rows = bind.execute(sa.text("SELECT id, changelog FROM versions WHERE changelog IS NOT NULL")).mappings()
        migrated_items = []
        for row in rows:
            raw_items = row["changelog"]
            if isinstance(raw_items, str):
                try:
                    raw_items = json.loads(raw_items)
                except json.JSONDecodeError:
                    raw_items = [raw_items]
            if not isinstance(raw_items, list):
                continue
            for index, raw_item in enumerate(raw_items):
                if isinstance(raw_item, dict):
                    text = str(raw_item.get("text", "")).strip()
                    item_type = raw_item.get("type")
                    level = int(raw_item.get("level", 0))
                else:
                    text = str(raw_item).strip()
                    item_type = None
                    level = 0
                if text:
                    migrated_items.append({
                        "version_id": row["id"],
                        "type": item_type,
                        "text": text,
                        "level": level,
                        "order_index": index,
                    })
        if migrated_items:
            op.bulk_insert(items_table, migrated_items)

    latest_ids = list(bind.execute(sa.text(
        "SELECT id FROM versions WHERE is_latest = true "
        "ORDER BY release_date DESC, created_at DESC, id DESC"
    )).scalars())
    if len(latest_ids) > 1:
        bind.execute(
            sa.text("UPDATE versions SET is_latest = false WHERE is_latest = true AND id != :keep_id"),
            {"keep_id": latest_ids[0]},
        )

    if "uq_versions_single_latest" not in {index["name"] for index in inspect(bind).get_indexes("versions")}:
        op.create_index(
            "uq_versions_single_latest",
            "versions",
            ["is_latest"],
            unique=True,
            postgresql_where=sa.text("is_latest = true"),
            sqlite_where=sa.text("is_latest = 1"),
        )


def downgrade() -> None:
    bind = op.get_bind()
    if "uq_versions_single_latest" in {index["name"] for index in inspect(bind).get_indexes("versions")}: op.drop_index("uq_versions_single_latest", table_name="versions")
    if inspect(bind).has_table("version_changelog_items"):
        if "ix_version_changelog_items_version_id" in {index["name"] for index in inspect(bind).get_indexes("version_changelog_items")}: op.drop_index("ix_version_changelog_items_version_id", table_name="version_changelog_items")
        op.drop_table("version_changelog_items")
