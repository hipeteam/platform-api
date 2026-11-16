"""create roles table

Revision ID: 202611130001
Revises: 
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa
import json

revision = "202611130001"
down_revision = None
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'roles',
        sa.Column('id', sa.Integer(), primary_key=True),
        sa.Column('code', sa.String(40), nullable=False, unique=True),
        sa.Column('name', sa.String(100), nullable=False),
        sa.Column('description', sa.String(255), nullable=True),
        sa.Column('permissions_json', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('is_system', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('created_at', sa.DateTime(timezone=True), nullable=False, server_default=sa.func.now()),
    )
    op.create_index('ix_roles_code', 'roles', ['code'])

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


def downgrade() -> None:
    op.drop_index('ix_roles_code', table_name='roles')
    op.drop_table('roles')
