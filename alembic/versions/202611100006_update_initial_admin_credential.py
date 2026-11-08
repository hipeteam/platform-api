"""align the initial admin password with the current first-login credential

Revision ID: 202611100006
Revises: 202611100005
Create Date: 2026-11-08
"""

import json

from alembic import op
import sqlalchemy as sa

from app.services.system_user_passwords import hash_password


revision = "202611100006"
down_revision = "202611100005"
branch_labels = None
depends_on = None

ADMIN_FIRST_LOGIN_PASSWORD = "123456@Qwerty"


def upgrade() -> None:
    bind = op.get_bind()
    password_hash = hash_password(ADMIN_FIRST_LOGIN_PASSWORD)
    admin_id = bind.execute(
        sa.text("SELECT id FROM users WHERE username = 'admin' LIMIT 1")
    ).scalar_one_or_none()

    if admin_id is None:
        bind.execute(
            sa.text(
                "INSERT INTO users "
                "(id, username, email, display_name, password_hash, role, permissions_json, is_active, starter_claimed) "
                "VALUES ('usr_admin_root_1', 'admin', 'admin@devnexus.local', 'Administrator', "
                ":password_hash, 'admin', :permissions_json, true, false)"
            ),
            {"password_hash": password_hash, "permissions_json": json.dumps(["*"])},
        )
    else:
        bind.execute(
            sa.text("UPDATE users SET password_hash = :password_hash WHERE id = :admin_id"),
            {"password_hash": password_hash, "admin_id": admin_id},
        )


def downgrade() -> None:
    # A prior password hash is intentionally not retained, so credential reset is forward-only.
    pass
