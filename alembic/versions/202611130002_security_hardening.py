"""security hardening: add password_must_change, owner role, fix default admin password

Revision ID: 202611130002
Revises: 202611130001
Create Date: 2026-11-13

This migration addresses security issues:
  1. Adds the missing 'owner' role (referenced by auth_service but not seeded).
  2. Marks the existing seeded admin account with password_must_change=true so
     production deployments that never changed the default password are forced
     to rotate it before any further admin operations.
  3. Applies ADMIN_SEED_PASSWORD when configured, without writing the secret
     to logs. Production upgrades reject a known default password unless the
     operator supplies ADMIN_SEED_PASSWORD.
"""

from alembic import op
import sqlalchemy as sa

from app.config.settings import settings
from app.models.user import RoleCode
from app.services.system_user_passwords import (
    hash_password as hash_sys_password,
    validate_admin_password,
)

revision = "202611130002"
down_revision = "202611130001"
branch_labels = None
depends_on = None

# The legacy default used by migration 202611100002.
DEFAULT_ADMIN_PASSWORD = "123456@Qwerty"


def upgrade() -> None:
    bind = op.get_bind()

    # ------------------------------------------------------------------ #
    # 1. Add the missing 'owner' role                                     #
    # ------------------------------------------------------------------ #
    import json
    existing_owner = bind.execute(
        sa.text("SELECT id FROM roles WHERE code = :code"),
        {"code": RoleCode.OWNER.value},
    ).first()
    if not existing_owner:
        bind.execute(
            sa.text(
                "INSERT INTO roles (id, code, name, description, permissions_json, is_system) "
                "VALUES (4, :code, 'Chủ sở hữu hệ thống', "
                "'Toàn quyền tối cao: quản trị, phát triển, và phân quyền vai trò', "
                ":permissions_json, true)"
            ),
            {
                "code": RoleCode.OWNER.value,
                "permissions_json": json.dumps(["*"]),
            },
        )

    # ------------------------------------------------------------------ #
    # 2. Force password change for the seeded admin account               #
    # ------------------------------------------------------------------ #
    is_production = settings.app_env.lower() == "production"
    configured_password = (
        settings.admin_seed_password.get_secret_value()
        if settings.admin_seed_password is not None
        and settings.admin_seed_password.get_secret_value().strip()
        else None
    )

    admin_row = bind.execute(
        sa.text(
            "SELECT id, username, password_hash FROM users WHERE username = 'admin' LIMIT 1"
        )
    ).first()

    if admin_row is not None:
        if configured_password is not None:
            validated_password = validate_admin_password(configured_password)
            if validated_password != configured_password:
                raise RuntimeError("ADMIN_SEED_PASSWORD must not have surrounding whitespace")
            bind.execute(
                sa.text(
                    "UPDATE users SET password_hash = :hash, password_must_change = false "
                    "WHERE id = :id"
                ),
                {"hash": hash_sys_password(validated_password), "id": admin_row.id},
            )
            return

        # Check if the stored hash matches the default password.
        from app.services.system_user_passwords import verify_password
        is_default = verify_password(DEFAULT_ADMIN_PASSWORD, admin_row.password_hash)

        if is_default and is_production:
            raise RuntimeError(
                "The seeded admin password is still the default. "
                "Set ADMIN_SEED_PASSWORD before applying this migration."
            )
        elif is_default:
            bind.execute(
                sa.text(
                    "UPDATE users SET password_must_change = true WHERE id = :id"
                ),
                {"id": admin_row.id},
            )
            print(
                f"[migration 202611130002] WARNING: Admin '{admin_row.username}' still uses "
                "the default password; set ADMIN_SEED_PASSWORD to rotate it."
            )
        else:
            bind.execute(
                sa.text(
                    "UPDATE users SET password_must_change = true WHERE id = :id"
                ),
                {"id": admin_row.id},
            )


def downgrade() -> None:
    bind = op.get_bind()
    bind.execute(sa.text("DELETE FROM roles WHERE code = 'owner'"))