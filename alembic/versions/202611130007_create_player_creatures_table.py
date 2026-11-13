"""create player creatures table

Revision ID: 202611130007
Revises: 202611130006
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130007"
down_revision = '202611130006'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'player_creatures',
        sa.Column('id', sa.String(36), primary_key=True),
        sa.Column('guest_id', sa.String(64), nullable=False),
        sa.Column('species_id', sa.String(50), sa.ForeignKey('battle_species_catalog.id'), nullable=False),
        sa.Column('nickname', sa.String(100), nullable=False),
        sa.Column('level', sa.Integer(), nullable=False, server_default='1'),
        sa.Column('xp', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('evolution_tier', sa.Integer(), nullable=False, server_default='1'),
        sa.Column('is_in_team', sa.Boolean(), nullable=False, server_default=sa.true()),
        sa.Column('team_position', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('current_hp', sa.Integer(), nullable=False, server_default='500'),
        sa.Column('max_hp', sa.Integer(), nullable=False, server_default='500'),
        sa.Column('attack', sa.Integer(), nullable=False, server_default='85'),
        sa.Column('defense', sa.Integer(), nullable=False, server_default='50'),
        sa.Column('speed', sa.Integer(), nullable=False, server_default='60'),
        sa.Column('bond', sa.Integer(), nullable=False, server_default='10'),
        sa.Column('created_at', sa.DateTime(), nullable=False),
        sa.Column('last_trained_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_player_creatures_guest_id', 'player_creatures', ['guest_id'])
    op.create_index('ix_player_creatures_species_id', 'player_creatures', ['species_id'])


def downgrade() -> None:
    op.drop_index('ix_player_creatures_species_id', table_name='player_creatures')
    op.drop_index('ix_player_creatures_guest_id', table_name='player_creatures')
    op.drop_table('player_creatures')
