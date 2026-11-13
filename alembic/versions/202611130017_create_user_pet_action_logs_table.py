"""create user pet action logs table

Revision ID: 202611130017
Revises: 202611130016
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130017"
down_revision = '202611130016'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'user_pet_action_logs',
        sa.Column('id', sa.Integer(), primary_key=True, autoincrement=True),
        sa.Column('pet_id', sa.String(36), sa.ForeignKey('user_pets.id', ondelete='CASCADE'), nullable=False),
        sa.Column('action_type', sa.Enum('feed', 'play', 'bathe', 'sleep', 'heal', 'level_up', 'evolve', name='petactiontype'), nullable=False),
        sa.Column('stat_deltas', sa.JSON(), nullable=False, server_default='{}'),
        sa.Column('item_consumed_id', sa.String(50), nullable=True),
        sa.Column('created_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_user_pet_action_logs_pet_id', 'user_pet_action_logs', ['pet_id'])
    op.create_index('ix_user_pet_action_logs_created_at', 'user_pet_action_logs', ['created_at'])


def downgrade() -> None:
    op.drop_index('ix_user_pet_action_logs_created_at', table_name='user_pet_action_logs')
    op.drop_index('ix_user_pet_action_logs_pet_id', table_name='user_pet_action_logs')
    op.drop_table('user_pet_action_logs')
    bind = op.get_bind()
    if bind.dialect.name == "postgresql":
        op.execute(sa.text("DROP TYPE IF EXISTS petactiontype"))
