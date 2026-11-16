"""create users table

Revision ID: 202611130002
Revises: 202611130001
Create Date: 2026-11-13
"""

import json

from alembic import op
import sqlalchemy as sa

from app.config.settings import settings
from app.services.system_user_passwords import hash_password, validate_admin_password

revision = "202611130002"
down_revision = '202611130001'
branch_labels = None
depends_on = None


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
    print("[migration 202611130002] Generated a random non-production admin password; it was not written to logs. Set ADMIN_SEED_PASSWORD to choose a known password.")
    return generated, False


def upgrade() -> None:
    op.create_table(
        'users',
        sa.Column('id', sa.String(36), primary_key=True),
        sa.Column('username', sa.String(50), nullable=False),
        sa.Column('email', sa.String(120), nullable=False),
        sa.Column('display_name', sa.String(100), nullable=False),
        sa.Column('password_hash', sa.String(255), nullable=False),
        sa.Column('role', sa.String(32), nullable=False, server_default='member'),
        sa.Column('permissions_json', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('is_active', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('starter_claimed', sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column('password_must_change', sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column('last_login_at', sa.DateTime(timezone=True), nullable=True),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
        sa.Column('updated_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now(), onupdate=sa.func.now()),
        sa.UniqueConstraint('username', name='uq_users_username'),
        sa.UniqueConstraint('email', name='uq_users_email'),
    )
    op.create_index('ix_users_username', 'users', ['username'])
    op.create_index('ix_users_email', 'users', ['email'])

    bind = op.get_bind()
    existing_admin = bind.execute(sa.text("SELECT id FROM users WHERE username = 'admin'")).first()
    if not existing_admin:
        password, must_change = _resolve_admin_password()
        bind.execute(
            sa.text("INSERT INTO users (id, username, email, display_name, password_hash, role, permissions_json, is_active, starter_claimed, password_must_change) VALUES ('usr_admin_root_1', 'admin', 'admin@devnexus.local', 'Administrator', :password_hash, 'admin', :permissions_json, true, false, :password_must_change)"),
            {"password_hash": hash_password(password), "permissions_json": json.dumps(["*"]), "password_must_change": must_change},
        )


def downgrade() -> None:
    op.drop_index('ix_users_email', table_name='users')
    op.drop_index('ix_users_username', table_name='users')
    op.drop_table('users')
