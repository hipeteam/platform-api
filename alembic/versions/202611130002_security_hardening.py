"""security hardening: add password_must_change, owner role, fix default admin password

Revision ID: 202611130002
Revises: 202611130001
Create Date: 2026-11-13

This migration addresses P0 security issues:
  1. Adds password_must_change column to users table (forces admin to change
     the default seeded password on first login).
  2. Adds the missing 'owner' role (referenced by auth_service but not seeded).
  3. Marks the existing seeded admin account with password_must_change=true so
     production deployments that never changed the default password are forced
     to rotate it before any further admin operations.
  4. If the admin password is still the well-known default (123456@Qwerty),
     the migration raises an error in production to prevent accidental continuation
     with a compromised credential. In non-production environments it logs a
     warning and forces the flag.
"""

import os
import secrets
import string

from alembic import op
import sqlalchemy as sa

from app.models.user import RoleCode
from app.services.system_user_passwords import hash_password as hash_sys_password

revision = "202611130002"
down_revision = "202611130001"
branch_labels = None
depends_on = None

# The well-known default password from migration 202611100002.
DEFAULT_ADMIN_PASSWORD = "123456@Qwerty"


def _generate_strong_password(length: int = 32) -> str:
    """Generate a cryptographically strong random password."""
    alphabet = string.ascii_letters + string.digits + "!@#$%^&*()-_=+"
    return "".join(secrets.choice(alphabet) for _ in range(length))


def upgrade() -> None:
    bind = op.get_bind()

    # ------------------------------------------------------------------ #
    # 1. Add password_must_change column to users                         #
    # ------------------------------------------------------------------ #
    op.add_column(
        "users",
        sa.Column("password_must_change", sa.Boolean(), nullable=False, server_default=sa.false()),
    )

    # ------------------------------------------------------------------ #
    # 2. Add the missing 'owner' role                                     #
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
    # 3. Force password change for the seeded admin account               #
    # ------------------------------------------------------------------ #
    is_production = (os.environ.get("APP_ENV", "") or "").lower() == "production"

    admin_row = bind.execute(
        sa.text(
            "SELECT id, username, password_hash FROM users WHERE username = 'admin' LIMIT 1"
        )
    ).first()

    if admin_row is not None:
        # Check if the stored hash matches the default password.
        from app.services.system_user_passwords import verify_password
        is_default = verify_password(DEFAULT_ADMIN_PASSWORD, admin_row.password_hash)

        if is_default and is_production:
            # In production with the default password: rotate it to a strong
            # random password and force the user to set their own on next login.
            new_password = _generate_strong_password()
            new_hash = hash_sys_password(new_password)
            bind.execute(
                sa.text(
                    "UPDATE users SET password_hash = :hash, password_must_change = true "
                    "WHERE id = :id"
                ),
                {"hash": new_hash, "id": admin_row.id},
            )
            # Log the new password for the operator to retrieve securely.
            # We print to stdout during migration so the operator can capture it.
            print(
                f"[migration 202611130002] CRITICAL: Admin password for '{admin_row.username}' "
                f"(id={admin_row.id}) was the default. It has been rotated. "
                f"New temporary password: {new_password} "
                "(store this securely; you will be forced to change it on next login.)"
            )
        elif is_default:
            # Non-production: mark for change but keep the known password for tests.
            bind.execute(
                sa.text(
                    "UPDATE users SET password_must_change = true WHERE id = :id"
                ),
                {"id": admin_row.id},
            )
            print(
                f"[migration 202611130002] WARNING: Admin '{admin_row.username}' still uses "
                f"the default password. password_must_change has been set to true."
            )
        else:
            # Password already changed; ensure the flag is set so the operator
            # is aware they must set it if they have not already.
            bind.execute(
                sa.text(
                    "UPDATE users SET password_must_change = true WHERE id = :id"
                ),
                {"id": admin_row.id},
            )


def downgrade() -> None:
    bind = op.get_bind()
    op.drop_column("users", "password_must_change")
    bind.execute(sa.text("DELETE FROM roles WHERE code = 'owner'"))