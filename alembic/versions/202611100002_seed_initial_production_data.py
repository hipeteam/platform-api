"""seed initial production data: b2r versions, rbac roles, initial admin, battle species, quota resets

Revision ID: 202611100002
Revises: 202611100001
Create Date: 2026-11-08

This migration seeds all static reference and bootstrap data required for a
fresh production install.  It is idempotent — every INSERT checks existence
first and skips if the row is already present.

Seed contents:
  1. Backlog2Redmine versions + changelog items (from JSON backup snapshot)
  2. RBAC roles (admin, developer, member)
  3. Initial admin account  — username: admin / password: 123456@Qwerty
     Change this password immediately after first login.
  4. Battle Species Catalog (GoPet Online starter creatures)
  5. AI Hub Platform Quota Resets (codex, antigravity, cursor)
"""

import json
from pathlib import Path
from alembic import op
import sqlalchemy as sa
from sqlalchemy.orm import Session

from app.services.system_user_passwords import hash_password as hash_sys_password

revision = "202611100002"
down_revision = "202611100001"
branch_labels = None
depends_on = None


def upgrade() -> None:
    bind = op.get_bind()
    session = Session(bind=bind)

    try:
        # ------------------------------------------------------------------ #
        # 1. Backlog2Redmine versions & changelog items                       #
        # ------------------------------------------------------------------ #
        backup_candidates = [
            Path(__file__).parents[2] / "var" / "database-reset-backups" / "database-reset-20261109110000.json",
            Path("var/database-reset-backups/database-reset-20261109110000.json"),
            Path("dev-backend/var/database-reset-backups/database-reset-20261109110000.json"),
        ]
        backup_path = next((p for p in backup_candidates if p.exists()), None)
        if backup_path:
            with open(backup_path, "r", encoding="utf-8") as f:
                backup_data = json.load(f)
            tables = backup_data.get("payload", {}).get("tables", {})
            versions = tables.get("versions", [])
            changelogs = tables.get("version_changelog_items", [])

            for v in versions:
                existing = bind.execute(
                    sa.text("SELECT id FROM versions WHERE id = :id"), {"id": v["id"]}
                ).first()
                if not existing:
                    bind.execute(
                        sa.text(
                            "INSERT INTO versions "
                            "(id, product_slug, name, description, version_number, "
                            " is_latest, release_date, download_url, created_at, updated_at) "
                            "VALUES "
                            "(:id, :product_slug, :name, :description, :version_number, "
                            " :is_latest, :release_date, :download_url, :created_at, :updated_at)"
                        ),
                        v,
                    )

            for c in changelogs:
                existing = bind.execute(
                    sa.text("SELECT id FROM version_changelog_items WHERE id = :id"),
                    {"id": c["id"]},
                ).first()
                if not existing:
                    bind.execute(
                        sa.text(
                            "INSERT INTO version_changelog_items "
                            "(id, version_id, type, text, level, order_index) "
                            "VALUES (:id, :version_id, :type, :text, :level, :order_index)"
                        ),
                        c,
                    )

        # ------------------------------------------------------------------ #
        # 2. RBAC Roles                                                       #
        # ------------------------------------------------------------------ #
        roles_data = [
            {
                "id": 1,
                "code": "admin",
                "name": "Quản trị viên toàn hệ thống",
                "description": "Toàn quyền quản trị hệ thống, người dùng, quota và dữ liệu game",
                "permissions_json": json.dumps(["*"]),
                "is_system": True,
            },
            {
                "id": 2,
                "code": "developer",
                "name": "Nhà phát triển / Vận hành",
                "description": "Quyền cấu hình hệ thống, AI Hub và dữ liệu game",
                "permissions_json": json.dumps(["read:*", "write:game", "write:ai_hub"]),
                "is_system": True,
            },
            {
                "id": 3,
                "code": "member",
                "name": "Thành viên / Game thủ",
                "description": "Người chơi tiêu chuẩn, trải nghiệm game và dịch vụ",
                "permissions_json": json.dumps(["read:game", "play:game"]),
                "is_system": True,
            },
        ]
        for r in roles_data:
            existing = bind.execute(
                sa.text("SELECT id FROM roles WHERE code = :code"), {"code": r["code"]}
            ).first()
            if not existing:
                bind.execute(
                    sa.text(
                        "INSERT INTO roles (id, code, name, description, permissions_json, is_system) "
                        "VALUES (:id, :code, :name, :description, :permissions_json, :is_system)"
                    ),
                    r,
                )

        # ------------------------------------------------------------------ #
        # 3. Initial Admin Account                                            #
        # NOTE: Change this password immediately after first login.           #
        # ------------------------------------------------------------------ #
        initial_admin_password = "123456@Qwerty"
        admin_pass_hash = hash_sys_password(initial_admin_password)

        existing_admin = bind.execute(
            sa.text("SELECT id FROM users WHERE username = 'admin'")
        ).first()
        if not existing_admin:
            bind.execute(
                sa.text(
                    "INSERT INTO users "
                    "(id, username, email, display_name, password_hash, role, "
                    " permissions_json, is_active, starter_claimed) "
                    "VALUES "
                    "('usr_admin_root_1', 'admin', 'admin@devnexus.local', "
                    " 'Administrator', :password_hash, 'admin', "
                    " :permissions_json, true, false)"
                ),
                {"password_hash": admin_pass_hash, "permissions_json": json.dumps(["*"])},
            )

        # ------------------------------------------------------------------ #
        # 4. Battle Species Catalog                                           #
        # ------------------------------------------------------------------ #
        try:
            from scripts.seed_battle_species import INITIAL_BATTLE_SPECIES

            for sp in INITIAL_BATTLE_SPECIES:
                existing = bind.execute(
                    sa.text("SELECT id FROM battle_species_catalog WHERE id = :id"),
                    {"id": sp.id},
                ).first()
                if not existing:
                    session.merge(sp)
            session.commit()
        except Exception:
            session.rollback()

        # ------------------------------------------------------------------ #
        # 5. Default Platform Quota Resets                                    #
        # ------------------------------------------------------------------ #
        quota_configs = [
            ("codex", "Codex (OpenAI)", "Asia/Ho_Chi_Minh", "Codex reset schedule"),
            ("antigravity", "Google Antigravity", "Asia/Ho_Chi_Minh", "Antigravity reset schedule"),
            ("cursor", "Cursor AI", "Asia/Ho_Chi_Minh", "Cursor reset schedule"),
        ]
        for key, name, tz_val, note_val in quota_configs:
            existing = bind.execute(
                sa.text(
                    "SELECT id FROM ai_hub_platform_quota_resets WHERE platform_key = :key"
                ),
                {"key": key},
            ).first()
            if not existing:
                bind.execute(
                    sa.text(
                        "INSERT INTO ai_hub_platform_quota_resets "
                        "(platform_key, platform_name, timezone, note, source) "
                        "VALUES (:key, :name, :tz_val, :note_val, 'SYSTEM_DEFAULT')"
                    ),
                    {"key": key, "name": name, "tz_val": tz_val, "note_val": note_val},
                )

        session.commit()
    finally:
        session.close()


def downgrade() -> None:
    bind = op.get_bind()
    bind.execute(sa.text("DELETE FROM ai_hub_platform_quota_resets WHERE source = 'SYSTEM_DEFAULT'"))
    bind.execute(sa.text("DELETE FROM users WHERE id = 'usr_admin_root_1'"))
    bind.execute(sa.text("DELETE FROM roles WHERE is_system = true"))
