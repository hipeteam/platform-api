"""create social player profiles table

Revision ID: 202611130011
Revises: 202611130010
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130011"
down_revision = '202611130010'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'social_player_profiles',
        sa.Column('guest_id', sa.String(64), primary_key=True),
        sa.Column('display_name', sa.String(100), nullable=False, server_default='Creature Tamer'),
        sa.Column('avatar_species_id', sa.String(50), nullable=False, server_default='ember_wolf'),
        sa.Column('coins', sa.Integer(), nullable=False, server_default='200'),
        sa.Column('arena_score', sa.Integer(), nullable=False, server_default='1000'),
        sa.Column('habitat_theme', sa.String(50), nullable=False, server_default='volcanic_den'),
        sa.Column('defense_power', sa.Integer(), nullable=False, server_default='150'),
        sa.Column('last_active_at', sa.DateTime(), nullable=False),
    )


def downgrade() -> None:
    op.drop_table('social_player_profiles')
