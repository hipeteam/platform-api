"""create user pet inventories table

Revision ID: 202611130016
Revises: 202611130015
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130016"
down_revision = '202611130015'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'user_pet_inventories',
        sa.Column('id', sa.String(36), primary_key=True),
        sa.Column('user_id', sa.String(100), nullable=False),
        sa.Column('item_id', sa.String(50), nullable=False),
        sa.Column('category', sa.String(50), nullable=False, server_default='food'),
        sa.Column('quantity', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('updated_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_user_pet_inventories_user_id', 'user_pet_inventories', ['user_id'])


def downgrade() -> None:
    op.drop_index('ix_user_pet_inventories_user_id', table_name='user_pet_inventories')
    op.drop_table('user_pet_inventories')
