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
from app.config.settings import settings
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
        # Optional/environment-dependent: backup snapshot may be absent.       #
        # ------------------------------------------------------------------ #
        nested = bind.begin_nested()
        try:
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
            nested.commit()
        except Exception as exc:
            nested.rollback()
            print(f"[migration 202611100002] b2r backup seed skipped (optional): {exc}")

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
        # NOTE: The admin password is NOT hardcoded. It is read from the       #
        # ADMIN_SEED_PASSWORD setting. Production requires it to be configured.#
        # ------------------------------------------------------------------ #
        import secrets
        import string

        initial_admin_password = (
            settings.admin_seed_password.get_secret_value()
            if settings.admin_seed_password is not None
            and settings.admin_seed_password.get_secret_value().strip()
            else None
        )
        if initial_admin_password:
            print("[migration 202611100002] Admin password provided via ADMIN_SEED_PASSWORD env var.")
        else:
            if settings.app_env.lower() == "production":
                raise RuntimeError(
                    "ADMIN_SEED_PASSWORD must be set before creating the production admin account."
                )
            alphabet = string.ascii_letters + string.digits + "!@#$%^&*()-_=+"
            initial_admin_password = "".join(secrets.choice(alphabet) for _ in range(32))
            print(
                "[migration 202611100002] Generated a random non-production admin password; "
                "it was not written to logs. Set ADMIN_SEED_PASSWORD to choose a known password."
            )

        admin_pass_hash = hash_sys_password(initial_admin_password)

        existing_admin = bind.execute(
            sa.text("SELECT id FROM users WHERE username = 'admin'")
        ).first()
        if not existing_admin:
            # Check if password_must_change column exists (added by 202611130002).
            # If not, omit it from the INSERT to remain compatible with older schemas.
            inspector_cols = {
                row["name"]
                for row in bind.dialect.get_columns(bind, "users")
            }
            has_pmchange = "password_must_change" in inspector_cols

            columns = [
                "id", "username", "email", "display_name", "password_hash", "role",
                "permissions_json", "is_active", "starter_claimed",
            ]
            values = [
                "'usr_admin_root_1'", "'admin'", "'admin@devnexus.local'",
                "'Administrator'", ":password_hash", "'admin'",
                ":permissions_json", "true", "false",
            ]
            if has_pmchange:
                columns.append("password_must_change")
                values.append("true")

            bind.execute(
                sa.text(
                    f"INSERT INTO users ({', '.join(columns)}) "
                    f"VALUES ({', '.join(values)})"
                ),
                {"password_hash": admin_pass_hash, "permissions_json": json.dumps(["*"])},
            )

        # ------------------------------------------------------------------ #
        # 4. Battle Species Catalog                                           #
        # Optional/default game seed. Isolated in savepoint so failure must   #
        # not roll back outer DDL/required seeds.                             #
        # ------------------------------------------------------------------ #
        nested = bind.begin_nested()
        try:
            from scripts.seed_battle_species import INITIAL_BATTLE_SPECIES

            for sp in INITIAL_BATTLE_SPECIES:
                existing = bind.execute(
                    sa.text("SELECT id FROM battle_species_catalog WHERE id = :id"),
                    {"id": sp.id},
                ).first()
                if existing:
                    continue
                bind.execute(
                    sa.text(
                        "INSERT INTO battle_species_catalog "
                        "(id, name, title, description, element, role, is_starter, "
                        " base_hp, base_atk, base_def, base_spd, base_crit_rate, "
                        " skills, evolution_line, asset_bundle_id) "
                        "VALUES "
                        "(:id, :name, :title, :description, :element, :role, :is_starter, "
                        " :base_hp, :base_atk, :base_def, :base_spd, :base_crit_rate, "
                        " :skills, :evolution_line, :asset_bundle_id)"
                    ),
                    {
                        "id": sp.id,
                        "name": sp.name,
                        "title": sp.title,
                        "description": sp.description,
                        "element": getattr(sp.element, "value", sp.element),
                        "role": getattr(sp.role, "value", sp.role),
                        "is_starter": bool(sp.is_starter),
                        "base_hp": sp.base_hp,
                        "base_atk": sp.base_atk,
                        "base_def": sp.base_def,
                        "base_spd": sp.base_spd,
                        "base_crit_rate": sp.base_crit_rate,
                        "skills": json.dumps(sp.skills),
                        "evolution_line": json.dumps(sp.evolution_line),
                        "asset_bundle_id": sp.asset_bundle_id,
                    },
                )
            nested.commit()
        except Exception as exc:
            nested.rollback()
            print(f"[migration 202611100002] battle_species_catalog seed skipped (optional): {exc}")

        # ------------------------------------------------------------------ #
        # 5. Default Platform Quota Resets                                    #
        # Optional/default seed.                                              #
        # ------------------------------------------------------------------ #
        nested = bind.begin_nested()
        try:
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
            nested.commit()
        except Exception as exc:
            nested.rollback()
            print(f"[migration 202611100002] platform_quota_resets seed skipped (optional): {exc}")

    finally:
        session.close()


def downgrade() -> None:
    bind = op.get_bind()
    bind.execute(sa.text("DELETE FROM ai_hub_platform_quota_resets WHERE source = 'SYSTEM_DEFAULT'"))
    bind.execute(sa.text("DELETE FROM users WHERE id = 'usr_admin_root_1'"))
    bind.execute(sa.text("DELETE FROM roles WHERE is_system = true"))
