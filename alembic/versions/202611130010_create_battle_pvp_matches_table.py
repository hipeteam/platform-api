"""create battle pvp matches table

Revision ID: 202611130010
Revises: 202611130009
Create Date: 2026-11-13
"""

from alembic import op
import sqlalchemy as sa

revision = "202611130010"
down_revision = '202611130009'
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        'battle_pvp_matches',
        sa.Column('id', sa.String(50), primary_key=True),
        sa.Column('room_id', sa.String(100), nullable=False),
        sa.Column('player_a_guest_id', sa.String(64), nullable=False),
        sa.Column('player_b_guest_id', sa.String(64), nullable=False),
        sa.Column('winner_guest_id', sa.String(64), nullable=True),
        sa.Column('status', sa.String(20), nullable=False, server_default='FINISHED'),
        sa.Column('turns_total', sa.Integer(), nullable=False, server_default='0'),
        sa.Column('rating_changes', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('combat_log', sa.JSON(), nullable=False, server_default='[]'),
        sa.Column('settled_at', sa.DateTime(), nullable=False),
    )
    op.create_index('ix_battle_pvp_matches_room_id', 'battle_pvp_matches', ['room_id'])
    op.create_index('ix_battle_pvp_matches_player_a_guest_id', 'battle_pvp_matches', ['player_a_guest_id'])
    op.create_index('ix_battle_pvp_matches_player_b_guest_id', 'battle_pvp_matches', ['player_b_guest_id'])
    op.create_index('ix_battle_pvp_matches_winner_guest_id', 'battle_pvp_matches', ['winner_guest_id'])


def downgrade() -> None:
    op.drop_index('ix_battle_pvp_matches_winner_guest_id', table_name='battle_pvp_matches')
    op.drop_index('ix_battle_pvp_matches_player_b_guest_id', table_name='battle_pvp_matches')
    op.drop_index('ix_battle_pvp_matches_player_a_guest_id', table_name='battle_pvp_matches')
    op.drop_index('ix_battle_pvp_matches_room_id', table_name='battle_pvp_matches')
    op.drop_table('battle_pvp_matches')
