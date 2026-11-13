"""Set the seeded admin password from ADMIN_SEED_PASSWORD.

Revision ID: 202611130004
Revises: 202611130003
"""

from alembic import op
import sqlalchemy as sa

from app.config.settings import settings
from app.services.system_user_passwords import hash_password, validate_admin_password

revision = "202611130004"
down_revision = "202611130003"
branch_labels = None
depends_on = None


def upgrade() -> None:
    secret = settings.admin_seed_password
    if secret is None or not secret.get_secret_value().strip():
        if settings.app_env.lower() == "production":
            raise RuntimeError(
                "ADMIN_SEED_PASSWORD must be set before applying the admin password migration."
            )
        return

    password = secret.get_secret_value()
    validated_password = validate_admin_password(password)
    if validated_password != password:
        raise RuntimeError("ADMIN_SEED_PASSWORD must not have surrounding whitespace")

    bind = op.get_bind()
    admin = bind.execute(
        sa.text("SELECT id FROM users WHERE username = :username"),
        {"username": "admin"},
    ).first()
    if admin is None:
        raise RuntimeError(
            "Cannot apply ADMIN_SEED_PASSWORD: the seeded admin account was not found."
        )

    bind.execute(
        sa.text(
            "UPDATE users SET password_hash = :password_hash, password_must_change = false "
            "WHERE id = :id"
        ),
        {"password_hash": hash_password(validated_password), "id": admin.id},
    )


def downgrade() -> None:
    # Password changes are irreversible; retain the rotated password hash.
    pass
