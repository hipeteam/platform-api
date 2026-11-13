"""seed initial data

Revision ID: 202611130038
Revises: 202611130037
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130038"
down_revision = '202611130037'
branch_labels = None
depends_on = None


import json

from app.config.settings import settings
from app.services.system_user_passwords import hash_password, validate_admin_password


def _resolve_admin_password() -> tuple[str, bool]:
    secret = settings.admin_seed_password
    configured = secret.get_secret_value() if secret is not None and secret.get_secret_value().strip() else None
    if configured:
        validated = validate_admin_password(configured)
        if validated != configured:
            raise RuntimeError("ADMIN_SEED_PASSWORD must not have surrounding whitespace")
        return validated, False

    if settings.app_env.lower() == "production":
        raise RuntimeError("ADMIN_SEED_PASSWORD must be set before creating the production admin account.")

    import secrets
    import string
    alphabet = string.ascii_letters + string.digits + "!@#$%^&*()-_=+"
    generated = "".join(secrets.choice(alphabet) for _ in range(32))
    print("[migration 202611130038] Generated a random non-production admin password; it was not written to logs. Set ADMIN_SEED_PASSWORD to choose a known password.")
    return generated, False


def upgrade() -> None:
    bind = op.get_bind()

    roles_data = [
        {"id": 1, "code": "admin", "name": "Quản trị viên toàn hệ thống", "description": "Toàn quyền quản trị hệ thống, người dùng, quota và dữ liệu game", "permissions_json": json.dumps(["*"]), "is_system": True},
        {"id": 2, "code": "owner", "name": "Chủ sở hữu hệ thống", "description": "Toàn quyền tối cao: quản trị, phát triển, và phân quyền vai trò", "permissions_json": json.dumps(["*"]), "is_system": True},
        {"id": 3, "code": "developer", "name": "Nhà phát triển / Vận hành", "description": "Quyền cấu hình hệ thống, AI Hub và dữ liệu game", "permissions_json": json.dumps(["read:*", "write:game", "write:ai_hub"]), "is_system": True},
        {"id": 4, "code": "member", "name": "Thành viên / Game thủ", "description": "Người chơi tiêu chuẩn, trải nghiệm game và dịch vụ", "permissions_json": json.dumps(["read:game", "play:game"]), "is_system": True},
    ]
    for r in roles_data:
        existing = bind.execute(sa.text("SELECT id FROM roles WHERE code = :code"), {"code": r["code"]}).first()
        if not existing:
            bind.execute(sa.text("INSERT INTO roles (id, code, name, description, permissions_json, is_system) VALUES (:id, :code, :name, :description, :permissions_json, :is_system)"), r)

    existing_admin = bind.execute(sa.text("SELECT id FROM users WHERE username = 'admin'")).first()
    if not existing_admin:
        password, must_change = _resolve_admin_password()
        bind.execute(
            sa.text("INSERT INTO users (id, username, email, display_name, password_hash, role, permissions_json, is_active, starter_claimed, password_must_change) VALUES ('usr_admin_root_1', 'admin', 'admin@devnexus.local', 'Administrator', :password_hash, 'admin', :permissions_json, true, false, :password_must_change)"),
            {"password_hash": hash_password(password), "permissions_json": json.dumps(["*"]), "password_must_change": must_change},
        )

    nested = bind.begin_nested()
    try:
        from scripts.seed_battle_species import INITIAL_BATTLE_SPECIES
        for sp in INITIAL_BATTLE_SPECIES:
            existing = bind.execute(sa.text("SELECT id FROM battle_species_catalog WHERE id = :id"), {"id": sp.id}).first()
            if existing:
                continue
            bind.execute(
                sa.text("INSERT INTO battle_species_catalog (id, name, title, description, element, role, is_starter, base_hp, base_atk, base_def, base_spd, base_crit_rate, skills, evolution_line, asset_bundle_id) VALUES (:id, :name, :title, :description, :element, :role, :is_starter, :base_hp, :base_atk, :base_def, :base_spd, :base_crit_rate, :skills, :evolution_line, :asset_bundle_id)"),
                {"id": sp.id, "name": sp.name, "title": sp.title, "description": sp.description, "element": getattr(sp.element, "value", sp.element), "role": getattr(sp.role, "value", sp.role), "is_starter": bool(sp.is_starter), "base_hp": sp.base_hp, "base_atk": sp.base_atk, "base_def": sp.base_def, "base_spd": sp.base_spd, "base_crit_rate": sp.base_crit_rate, "skills": json.dumps(sp.skills), "evolution_line": json.dumps(sp.evolution_line), "asset_bundle_id": sp.asset_bundle_id},
            )
        nested.commit()
    except Exception as exc:
        nested.rollback()
        print(f"[migration 202611130038] battle_species_catalog seed skipped (optional): {exc}")

    nested = bind.begin_nested()
    try:
        quota_configs = [
            ("codex", "Codex (OpenAI)", "Asia/Ho_Chi_Minh", "Codex reset schedule"),
            ("antigravity", "Google Antigravity", "Asia/Ho_Chi_Minh", "Antigravity reset schedule"),
            ("cursor", "Cursor AI", "Asia/Ho_Chi_Minh", "Cursor reset schedule"),
        ]
        for key, name, tz_val, note_val in quota_configs:
            existing = bind.execute(sa.text("SELECT id FROM ai_hub_platform_quota_resets WHERE platform_key = :key"), {"key": key}).first()
            if not existing:
                bind.execute(sa.text("INSERT INTO ai_hub_platform_quota_resets (platform_key, platform_name, timezone, note, source) VALUES (:key, :name, :tz_val, :note_val, 'SYSTEM_DEFAULT')"), {"key": key, "name": name, "tz_val": tz_val, "note_val": note_val})
        nested.commit()
    except Exception as exc:
        nested.rollback()
        print(f"[migration 202611130038] platform_quota_resets seed skipped (optional): {exc}")


def downgrade() -> None:
    bind = op.get_bind()
    bind.execute(sa.text("DELETE FROM ai_hub_platform_quota_resets WHERE source = 'SYSTEM_DEFAULT'"))
    bind.execute(sa.text("DELETE FROM battle_species_catalog"))
    bind.execute(sa.text("DELETE FROM users WHERE id = 'usr_admin_root_1'"))
    bind.execute(sa.text("DELETE FROM roles WHERE is_system = true"))
