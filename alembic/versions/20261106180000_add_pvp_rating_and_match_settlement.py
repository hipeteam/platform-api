"""Persist PvP ratings and settled match history."""

from alembic import op
import sqlalchemy as sa


revision = "20261106180000"
down_revision = "20261106173000"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "battle_pvp_ratings",
        sa.Column("guest_id", sa.String(length=64), nullable=False),
        sa.Column("rating", sa.Integer(), nullable=False, server_default="1000"),
        sa.Column("wins", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("losses", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("streak", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("updated_at", sa.DateTime(), nullable=False),
        sa.PrimaryKeyConstraint("guest_id"),
    )
    op.create_table(
        "battle_pvp_matches",
        sa.Column("id", sa.String(length=50), nullable=False),
        sa.Column("room_id", sa.String(length=100), nullable=False),
        sa.Column("player_a_guest_id", sa.String(length=64), nullable=False),
        sa.Column("player_b_guest_id", sa.String(length=64), nullable=False),
        sa.Column("winner_guest_id", sa.String(length=64), nullable=True),
        sa.Column("status", sa.String(length=20), nullable=False, server_default="FINISHED"),
        sa.Column("turns_total", sa.Integer(), nullable=False, server_default="0"),
        sa.Column("rating_changes", sa.JSON(), nullable=False),
        sa.Column("combat_log", sa.JSON(), nullable=False),
        sa.Column("settled_at", sa.DateTime(), nullable=False),
        sa.PrimaryKeyConstraint("id"),
    )
    op.create_index("ix_battle_pvp_matches_room_id", "battle_pvp_matches", ["room_id"])
    op.create_index("ix_battle_pvp_matches_player_a_guest_id", "battle_pvp_matches", ["player_a_guest_id"])
    op.create_index("ix_battle_pvp_matches_player_b_guest_id", "battle_pvp_matches", ["player_b_guest_id"])
    op.create_index("ix_battle_pvp_matches_winner_guest_id", "battle_pvp_matches", ["winner_guest_id"])


def downgrade() -> None:
    op.drop_index("ix_battle_pvp_matches_winner_guest_id", table_name="battle_pvp_matches")
    op.drop_index("ix_battle_pvp_matches_player_b_guest_id", table_name="battle_pvp_matches")
    op.drop_index("ix_battle_pvp_matches_player_a_guest_id", table_name="battle_pvp_matches")
    op.drop_index("ix_battle_pvp_matches_room_id", table_name="battle_pvp_matches")
    op.drop_table("battle_pvp_matches")
    op.drop_table("battle_pvp_ratings")
