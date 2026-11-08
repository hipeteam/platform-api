"""back up current database, reset it, and restore only B2R versions"""

import hashlib
import json
import os
import tempfile
from datetime import date, datetime
from decimal import Decimal
from pathlib import Path

from alembic import op
import sqlalchemy as sa
from sqlalchemy import inspect

revision = "20261109120000"
down_revision = "20261109110000"
branch_labels = None
depends_on = None

VERSION_TABLES = ("versions", "version_changelog_items")
RESET_MARKER = "20261109120000"


def _json_value(value):
    if isinstance(value, (datetime, date)):
        return value.isoformat()
    if isinstance(value, Decimal):
        return {"__type__": "decimal", "value": str(value)}
    if isinstance(value, bytes):
        import base64
        return {"__type__": "bytes", "value": base64.b64encode(value).decode("ascii")}
    return value


def _restore_json_value(value):
    if isinstance(value, dict) and value.get("__type__") == "decimal":
        return Decimal(value["value"])
    if isinstance(value, dict) and value.get("__type__") == "bytes":
        import base64
        return base64.b64decode(value["value"])
    if isinstance(value, list):
        return [_restore_json_value(item) for item in value]
    if isinstance(value, dict):
        return {key: _restore_json_value(item) for key, item in value.items()}
    return value


def _backup_path() -> Path:
    try:
        from app.config.settings import settings
        default_path = settings.database_reset_backup_dir
    except Exception:
        default_path = "./var/database-reset-backups"
    configured = os.environ.get("DATABASE_RESET_BACKUP_DIR", default_path)
    root = Path(configured).expanduser().resolve()
    return root / f"database-reset-{RESET_MARKER}.json"


def _write_verified_backup(bind, tables: list[str]) -> dict:
    output = _backup_path()
    output.parent.mkdir(parents=True, exist_ok=True)
    table_data = {}
    inspector = inspect(bind)
    for table in tables:
        if table not in inspector.get_table_names():
            continue
        rows = bind.execute(sa.text(f'SELECT * FROM "{table}"')).mappings().all()
        table_data[table] = [{key: _json_value(value) for key, value in row.items()} for row in rows]
    payload = {
        "format": 1,
        "migration": RESET_MARKER,
        "database": bind.engine.url.render_as_string(hide_password=True),
        "tables": table_data,
    }
    encoded = json.dumps(payload, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    digest = hashlib.sha256(encoded.encode("utf-8")).hexdigest()
    envelope = {"sha256": digest, "payload": payload}
    fd, temporary = tempfile.mkstemp(prefix=".database-reset-", suffix=".tmp", dir=output.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as stream:
            json.dump(envelope, stream, ensure_ascii=False, indent=2)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, output)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)

    saved = json.loads(output.read_text(encoding="utf-8"))
    saved_payload = saved["payload"]
    saved_digest = hashlib.sha256(
        json.dumps(saved_payload, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")
    ).hexdigest()
    if saved.get("sha256") != saved_digest:
        raise RuntimeError(f"Database reset backup verification failed: {output}")
    return saved_payload


def _drop_table(bind, table: str) -> None:
    inspector = inspect(bind)
    if not inspector.has_table(table):
        return
    if bind.dialect.name == "sqlite":
        for index in inspector.get_indexes(table):
            op.drop_index(index["name"], table_name=table)
        bind.exec_driver_sql(f'DROP TABLE "{table}"')
    else:
        bind.exec_driver_sql(f'DROP TABLE "{table}" CASCADE')


def _drop_all_non_version_tables(bind, tables: set[str]) -> None:
    remaining = set(tables) - {"alembic_version", *VERSION_TABLES}
    sqlite = bind.dialect.name == "sqlite"
    if sqlite:
        bind.exec_driver_sql("PRAGMA foreign_keys=OFF")
    try:
        while remaining:
            inspector = inspect(bind)
            parent_tables = {
                table for table in remaining
                if any(foreign_key.get("referred_table") in remaining for foreign_key in inspector.get_foreign_keys(table))
            }
            leaves = remaining - parent_tables
            if not leaves:
                leaves = remaining
            for table in sorted(leaves):
                _drop_table(bind, table)
                remaining.remove(table)
    finally:
        if sqlite:
            bind.exec_driver_sql("PRAGMA foreign_keys=ON")


def _create_versions() -> None:
    op.create_table(
        "versions",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("product_slug", sa.String(100), server_default="backlog2redmine", nullable=False),
        sa.Column("name", sa.String(100), nullable=False),
        sa.Column("description", sa.Text()),
        sa.Column("version_number", sa.String(50), nullable=False),
        sa.Column("is_latest", sa.Boolean(), server_default=sa.false(), nullable=False),
        sa.Column("release_date", sa.DateTime(timezone=True)),
        sa.Column("download_url", sa.String(500)),
        sa.Column("created_at", sa.DateTime(timezone=True), server_default=sa.func.now()),
        sa.Column("updated_at", sa.DateTime(timezone=True)),
    )
    op.create_index("ix_versions_id", "versions", ["id"])
    op.create_index("ix_versions_product_slug", "versions", ["product_slug"])
    op.create_index("ix_versions_name", "versions", ["name"])
    op.create_index("ix_versions_version_number", "versions", ["version_number"])
    op.create_index("ix_versions_is_latest", "versions", ["is_latest"])
    op.create_index("ix_versions_release_date", "versions", ["release_date"])
    op.create_index(
        "uq_versions_product_single_latest", "versions", ["product_slug", "is_latest"], unique=True,
        postgresql_where=sa.text("is_latest = true"), sqlite_where=sa.text("is_latest = 1"),
    )
    op.create_index("uq_versions_product_version_number", "versions", ["product_slug", "version_number"], unique=True)
    op.create_table(
        "version_changelog_items",
        sa.Column("id", sa.Integer(), primary_key=True),
        sa.Column("version_id", sa.Integer(), sa.ForeignKey("versions.id", ondelete="CASCADE"), nullable=False),
        sa.Column("type", sa.String(50)),
        sa.Column("text", sa.Text(), nullable=False),
        sa.Column("level", sa.Integer(), server_default="0"),
        sa.Column("order_index", sa.Integer(), server_default="0"),
    )
    op.create_index("ix_version_changelog_items_id", "version_changelog_items", ["id"])
    op.create_index("ix_version_changelog_items_version_id", "version_changelog_items", ["version_id"])


def _restore_versions(bind, payload: dict) -> None:
    tables = payload.get("tables", {})
    versions = tables.get("versions", [])
    changelog = tables.get("version_changelog_items", [])
    version_columns = {column["name"] for column in inspect(bind).get_columns("versions")}
    changelog_columns = {column["name"] for column in inspect(bind).get_columns("version_changelog_items")}
    for row in versions:
        values = {key: _restore_json_value(value) for key, value in row.items() if key in version_columns}
        if "product_slug" not in values:
            values["product_slug"] = "backlog2redmine"
        for key in ("release_date", "created_at", "updated_at"):
            if values.get(key) and isinstance(values[key], str):
                values[key] = datetime.fromisoformat(values[key])
        bind.execute(sa.text(
            "INSERT INTO versions (" + ", ".join(f'"{key}"' for key in values) + ") VALUES (" +
            ", ".join(f":{key}" for key in values) + ")"
        ), values)
    for row in changelog:
        values = {key: _restore_json_value(value) for key, value in row.items() if key in changelog_columns}
        if values:
            bind.execute(sa.text(
                "INSERT INTO version_changelog_items (" + ", ".join(f'"{key}"' for key in values) + ") VALUES (" +
                ", ".join(f":{key}" for key in values) + ")"
            ), values)


def upgrade() -> None:
    bind = op.get_bind()
    if bind.dialect.name == "sqlite":
        bind.connection.driver_connection.execute("PRAGMA foreign_keys=OFF")
    inspector = inspect(bind)
    existing_tables = set(inspector.get_table_names())
    if "alembic_version" not in existing_tables:
        raise RuntimeError("Cannot reset database without Alembic version metadata")

    needs_reset = not existing_tables.issubset({"alembic_version", *VERSION_TABLES}) or not set(VERSION_TABLES).issubset(existing_tables)
    if not needs_reset:
        if bind.dialect.name == "sqlite":
            bind.connection.driver_connection.execute("PRAGMA foreign_keys=ON")
        return
    payload = _write_verified_backup(bind, sorted(existing_tables - {"alembic_version"}))
    _drop_all_non_version_tables(bind, existing_tables)
    for table in VERSION_TABLES:
        _drop_table(bind, table)
    _create_versions()
    _restore_versions(bind, payload)
    if bind.dialect.name == "sqlite":
        bind.connection.driver_connection.execute("PRAGMA foreign_keys=ON")


def downgrade() -> None:
    raise RuntimeError("This destructive database reset cannot be downgraded; restore from its verified backup instead")
